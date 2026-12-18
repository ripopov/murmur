use super::*;
use crate::{
    Command, Event,
    fixture::{self, Exchange, Test},
    manage::{Reply, Request, Right, Scope},
};
use image::{Rgb, RgbImage};
use serde_json::json;

fn make_icon() -> Result<Prepared> {
    let dir = tempfile::tempdir().map_err(|_| FILE)?;
    let path = dir.path().join("Logo.png");
    let image = RgbImage::from_fn(160, 80, |x, _| {
        if (40..120).contains(&x) {
            Rgb([34, 68, 170])
        } else {
            Rgb([9, 8, 7])
        }
    });
    image.save(&path).map_err(|_| FILE)?;
    let candidate = Prepared::read(&path, MAX)?;
    fs::write(&path, "changed after preview").map_err(|_| FILE)?;
    Ok(candidate)
}

#[test]
fn preview_is_a_bounded_center_crop_of_the_approved_bytes() -> Test {
    let ready = make_icon()?;
    let preview = ready.preview();
    assert_eq!((preview.width, preview.height), (128, 128));
    let image = image::load_from_memory(&preview.bytes)?.to_rgb8();
    assert_eq!(image.dimensions(), (128, 128));
    assert!(image.pixels().all(|p| p.0 == [34, 68, 170]));
    let dir = tempfile::tempdir()?;
    let missing = dir.path().join("file.png");
    assert!(Prepared::read(dir.path(), MAX).is_err());
    assert!(Prepared::read(&missing, MAX).is_err());
    fs::write(&missing, "bad image")?;
    assert!(matches!(Prepared::read(&missing, 1), Err(LIMIT)));
    assert!(Prepared::read(&missing, MAX).is_err());
    let gif = dir.path().join("wrong.gif");
    RgbImage::new(1, 1).save(&gif)?;
    assert!(Prepared::read(&gif, MAX).is_err());
    RgbImage::new(2, 2).save(&missing)?;
    assert!(matches!(
        Prepared::read(&missing, fs::metadata(&missing)?.len()),
        Err(LIMIT)
    ));
    Ok(())
}

#[test]
fn icon_changes_guard_identity_access_and_stale_edits() -> Test {
    let valid = json!({"id":"team","last_team_icon_update":44});
    let stamp = Stamp {
        team: "team".into(),
        updated: 44,
    };
    let versions = versions(
        &json!([valid,{"id":"other","delete_at":1,"last_team_icon_update":3},{"id":"new"},{"id":"../unsafe","last_team_icon_update":21}]),
    );
    assert_eq!(versions, std::slice::from_ref(&stamp));
    let team = |row| Exchange::new("GET", "teams/team", row);
    let load = || team(valid.clone());
    fixture::run(
        vec![
            team(json!({"id":"other"})),
            team(json!({"id":"team","delete_at":10})),
            load(),
            team(json!({"id":"team"})),
            load(),
            load(),
            Exchange::new("DELETE", "teams/team/image", json!({})).status(403),
            load(),
            Exchange::new("DELETE", "teams/team/image", json!({"status":"bad"})),
            Exchange::new("GET", "teams/team/image?_=44", json!({})).status(403),
        ],
        |s| {
            let remove = |version| Request::Icon(version, None);
            let scope = Scope::Team("team".into());
            assert!(
                s.manage(&Scope::Channel("room".into()), &remove(44))
                    .is_err()
            );
            assert!(matches!(s.manage(&scope, &remove(44)), Err(INVALID)));
            assert!(matches!(s.manage(&scope, &remove(44)), Err(INVALID)));
            assert!(matches!(s.manage(&scope, &remove(43)), Err(CONFLICT)));
            assert!(s.manage(&scope, &remove(0)).is_err());
            s.config.max_file_size = 1;
            assert!(matches!(
                s.manage(&scope, &Request::Icon(44, Some(make_icon()?))),
                Err(LIMIT)
            ));
            assert!(s.manage(&scope, &remove(44)).is_err());
            assert!(s.manage(&scope, &remove(44)).is_err());
            assert!(matches!(s.team_icon(&stamp), Err(DENIED)));
            assert!(
                s.team_icon(&Stamp {
                    team: "bad/path".into(),
                    updated: 4
                })
                .is_err()
            );
            Ok(())
        },
    )
}

pub fn exercise(owner: &Session, peer: &Session, team: &str) -> Result<()> {
    let scope = Scope::Team(team.into());
    let Reply::Info(before) = owner.manage(&scope, &Request::Inspect)? else {
        return Err(INVALID);
    };
    assert_eq!(before.icon_version, 0);
    let candidate = make_icon()?;
    let submit = Request::Icon(0, Some(candidate));
    let Reply::Icon(version) = owner.manage(&scope, &submit)? else {
        return Err(INVALID);
    };
    assert!(version > 0);
    assert!(matches!(owner.manage(&scope, &submit), Err(CONFLICT)));
    let Event::Teams(_, _, versions) = owner.execute(Command::Teams(0))? else {
        return Err(INVALID);
    };
    let stamp = versions
        .into_iter()
        .find(|i| i.team == team)
        .ok_or(INVALID)?;
    assert_eq!(stamp.updated, version);
    let Event::TeamIcon(_, Ok(raster)) = peer.execute(Command::TeamIcon(stamp))? else {
        return Err(DENIED);
    };
    assert_eq!((raster.width, raster.height), (128, 128));
    let Reply::Info(member) = peer.manage(&scope, &Request::Inspect)? else {
        return Err(INVALID);
    };
    assert!(!member.allows(Right::Edit));
    assert_eq!(member.icon_version, version);
    let remove = Request::Icon(version, None);
    assert!(peer.manage(&scope, &remove).is_err());
    assert!(matches!(owner.manage(&scope, &remove)?, Reply::Icon(0)));
    Ok(())
}
