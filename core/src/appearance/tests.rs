use super::*;
use serde_json::json;

#[test]
fn separate_choices_survive_mode_and_system_changes() -> crate::Result<()> {
    let mut settings = Settings::default();
    assert_eq!(settings.resolve(false).0, DARK);
    assert_eq!(settings.choices(true)[0].0, DARK);
    assert_eq!(settings.choices(false)[0].0, LIGHT);
    assert_eq!(settings.choices(false).len(), 5);
    assert_eq!(settings.choices(true).len(), 5);
    settings.select("forest")?;
    settings.select("lavender")?;
    assert!(settings.select("unavailable").is_err());
    assert_eq!(settings.resolve(false).0, "forest");
    settings.mode = Mode::Light;
    assert_eq!(settings.resolve(true).0, "lavender");
    settings.mode = Mode::System;
    for dark in [true, false, true] {
        assert_eq!(
            settings.resolve(dark).0,
            if dark { "forest" } else { "lavender" }
        );
    }
    let previous = settings.clone();
    let mut palette = BUILTINS["lavender"].clone();
    palette.dark = true;
    settings.edit("lavender", palette)?;
    assert_eq!(settings.resolve(false).0, LIGHT);
    assert_eq!(settings.choices(true).len(), 6);
    assert_eq!(previous.choices(true).len(), 5);
    settings.remove("lavender");
    assert_eq!(settings, previous);
    Ok(())
}

#[test]
fn catalog_round_trip_overrides_and_draft_deletion() -> crate::Result<()> {
    let mut settings = Settings::default();
    let mut custom = BUILTINS["nordic"].clone();
    custom.name = "  Midnight  ".to_owned();
    custom.chat.pattern_opacity = 0.125;
    custom.colors.avatar = "#AabbCC".to_owned().try_into()?;
    settings.edit("custom-night-3", custom.clone())?;
    settings.edit("nordic", custom)?;
    assert!(settings.customized("nordic"));
    let encoded = settings.export();
    assert!(encoded.contains("\"patternOpacity\":0.125"));
    assert!(encoded.contains("\"avatar\":\"#aabbcc\""));
    assert!(!encoded.contains("murmur-dark"));
    let mut restored = Settings::default();
    assert_eq!(restored.import(&encoded)?, 2);
    assert_eq!(settings, restored);
    restored.select("custom-night-3")?;
    assert_eq!(restored.resolve(true).1.name, "Midnight");
    let stored = serde_json::to_value(&restored).map_err(|_| "serialize")?;
    assert_eq!(
        serde_json::from_value::<Settings>(stored).ok(),
        Some(restored.clone())
    );
    restored.remove("custom-night-3");
    assert_eq!(restored.resolve(true).0, DARK);
    assert_eq!(restored.choices(true).len(), 5);
    assert!(settings.customized("custom-night-3"));
    Ok(())
}

#[test]
fn invalid_or_oversized_import_never_replaces_valid_settings() -> crate::Result<()> {
    let mut settings = Settings::default();
    settings.select("lagoon")?;
    settings.edit("custom-1", BUILTINS["twilight"].clone())?;
    let original = settings.clone();
    for invalid in [
        "",
        "custom-",
        "custom-abc/def",
        "UNKNOWN",
        "murmur-dark",
        &format!("custom-{}", "x".repeat(65)),
    ] {
        assert!(settings.edit(invalid, BUILTINS["dark"].clone()).is_err());
    }
    for bad in [
        "{",
        "[]",
        r#"{"version":2,"schemes":{}}"#,
        r#"{"version":1,"schemes":{}}"#,
        &" ".repeat(MAX_DATA + 1),
    ] {
        assert!(settings.import(bad).is_err());
    }
    for invalid in [
        "e12a33",
        "#+00a33",
        "#F12",
        "#abcdef00",
        "#1234é",
        "#ddZcdd",
        "",
    ] {
        assert!(Rgb::try_from(invalid.to_owned()).is_err());
    }
    let mut entry = BUILTINS["dark"].clone();
    for name in [" ", "Hello\nB", &"a".repeat(101)] {
        name.clone_into(&mut entry.name);
        assert!(settings.edit("custom-test", entry.clone()).is_err());
    }
    entry.name = "Night".to_owned();
    entry.chat.pattern_opacity = 1.01;
    let input = json!({"version":1,"schemes":{"custom-1":BUILTINS["light"],"custom-2":entry}});
    assert!(settings.import(&input.to_string()).is_err());
    assert_eq!(settings, original);
    for n in 2..=MAX_CUSTOM {
        settings.edit(&format!("custom-{n}"), BUILTINS["light"].clone())?;
    }
    assert!(
        settings
            .edit("custom-another", BUILTINS["dark"].clone())
            .is_err()
    );
    settings.edit("custom-1", BUILTINS["light"].clone())?;
    Ok(())
}

#[test]
fn readable_foregrounds_preserve_valid_choices_on_light_and_dark_surfaces() {
    for s in BUILTINS.values() {
        for bg in [
            s.colors.window,
            s.colors.surface,
            s.colors.accent,
            s.chat.incoming,
            s.chat.outgoing,
            s.chat.background,
        ] {
            for color in [
                s.colors.muted,
                s.colors.link,
                s.colors.text,
                s.colors.accent,
                bg,
            ] {
                let readable = color.readable_on(bg);
                assert!(
                    readable.contrast(bg) >= 4.5,
                    "{} {readable} on {bg}",
                    s.name
                );
                if color.contrast(bg) >= 4.5 {
                    assert_eq!(color, readable);
                }
            }
        }
    }
}

#[test]
fn single_file_is_bounded_and_distinct_from_the_catalog() -> crate::fixture::Test {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("theme.json");
    let source = &BUILTINS["lagoon"];
    assert!(Scheme::read(dir.path()).is_err());
    assert!(Scheme::read(&path).is_err());
    source.write(&path)?;
    assert!(BUILTINS["nordic"].write(&path).is_err());
    assert_eq!(&Scheme::read(&path)?, source);
    let json = source.json()?;
    assert!(Settings::default().import(&json).is_err());
    assert!(Scheme::parse(&Settings::default().export()).is_err());
    assert!(Scheme::parse(&json.replace("\"version\":1", "\"version\":9")).is_err());
    assert!(Scheme::parse(&json.replace(&source.colors.text.to_string(), "red")).is_err());
    let oversized = " ".repeat(MAX_DATA + 1);
    assert!(Scheme::parse(&oversized).is_err());
    std::fs::write(&path, &oversized)?;
    assert!(Scheme::read(&path).is_err());
    std::fs::write(&path, [0xff, 0x80])?;
    assert!(Scheme::read(&path).is_err());
    Ok(())
}

#[test]
fn save_as_creates_an_independent_palette_and_reset_restores_the_original() -> crate::Result<()> {
    let mut settings = Settings::default();
    let mut edited = BUILTINS["lavender"].clone();
    "Morning".clone_into(&mut edited.name);
    settings.save_palette(Some("lavender"), edited.clone())?;
    assert_eq!(settings.selected(false).1.name, "Morning");
    "Afternoon".clone_into(&mut edited.name);
    settings.save_palette(None, edited.clone())?;
    let custom = settings.selected(false).0.to_owned();
    assert!(custom.starts_with("custom-"));
    assert_eq!(
        settings.get("lavender").map(|p| p.name.as_str()),
        Some("Morning")
    );
    settings.remove("lavender");
    assert_eq!(settings.get("lavender"), Some(&BUILTINS["lavender"]));
    settings.remove(&custom);
    assert!(
        settings
            .save_palette(Some(&custom), edited.clone())
            .is_err()
    );
    settings.save_palette(Some(LIGHT), edited.clone())?;
    assert_eq!(settings.selected(false).1, &edited);
    assert_eq!(settings.get(LIGHT), Some(&BUILTINS[LIGHT]));
    Ok(())
}

#[test]
fn markers_and_tints_keep_distinct_roles_across_the_gray_scale() {
    for step in 0..=255 {
        let surface = Rgb::from_packed(step * 0x0001_0101);
        assert_eq!(surface.packed(), step * 0x0001_0101);
        for ink in [Rgb::BLACK, Rgb::WHITE, surface] {
            let marker = ink.marker_on(surface);
            assert!(marker.contrast(surface) >= 3.);
            assert_eq!(marker.marker_on(surface), marker);
            let tint = ink.tint_on(surface);
            assert!(tint.contrast(surface) >= 1.04);
            assert_eq!(tint.tint_on(surface), tint);
            if ink == surface {
                assert!(tint.contrast(surface) >= 1.22);
            }
            if ink.contrast(surface) >= 3. {
                assert_eq!(marker, ink);
            }
        }
    }
}
