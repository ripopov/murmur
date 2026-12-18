use super::*;
use crate::{
    fixture::{self, Exchange, Test},
    storage::Store,
};
use serde_json::json;
use std::{fs, path::Path};
use tempfile::tempdir;

fn local(path: &Path, user: &str) -> Library {
    Library {
        owner: user.into(),
        lock: path.join("lock"),
        store: Store::for_test(path.join("index"), &[6; 32]),
    }
}
fn settings(path: &Path) -> Settings {
    Settings {
        folder: path.join("files"),
        limit_mb: 16,
        ask: false,
    }
}
fn write(lib: &Library, mut slot: save::Slot, body: &[u8]) -> Result<(Saved, bool)> {
    let control = Control::default();
    let (size, digest) = disk::write(body, slot.temp.as_file_mut(), None, &control)?;
    if let Reply::Saved(receipt, reused) = lib.publish(slot, size, digest, &control)? {
        Ok((receipt, reused))
    } else {
        Err(FILE)
    }
}
#[test]
fn encrypted_identity_and_digests_survive_reopen() -> Test {
    let root = tempdir()?;
    let lib = local(root.path(), "alpha");
    let other = local(root.path(), "beta");
    let settings = settings(root.path());
    lib.configure(settings.clone())?;
    let slot = lib.reserve("remote", "../report.txt", Some(4), &Destination::Managed)?;
    assert_eq!(slot.path, settings.folder.join("report.txt"));
    let first = write(&lib, slot, b"test")?.0;
    let key = first.key;
    let index = fs::read(root.path().join("index"))?;
    assert!(!index.windows(6).any(|s| s == b"report" || s == b"remote"));
    let lib = local(root.path(), "alpha");
    let ctrl = Control::default();
    assert_eq!(lib.locate(key, &ctrl)?, first.path);
    assert!(other.locate(key, &ctrl).is_err());
    assert_eq!(other.snapshot()?.files.len(), 0);
    assert_eq!(other.snapshot()?.used, 4);
    assert!(other.reuse("remote", 4, None, &ctrl)?.is_none());
    assert!(lib.reuse("other", 4, None, &ctrl)?.is_none());
    assert!(lib.reuse("remote", 7, None, &ctrl)?.is_none());
    let slot = lib.reserve("next", "report.txt", Some(4), &Destination::Managed)?;
    assert_eq!(slot.path, settings.folder.join("report (1).txt"));
    let (alias, reused) = write(&lib, slot, b"test")?;
    assert!(reused && alias.path == first.path);
    assert_eq!(lib.snapshot()?.used, 4);
    assert_eq!(lib.snapshot()?.files.len(), 2);
    assert_eq!(lib.clear(Some(alias.key))?.files.len(), 1);
    fs::write(&first.path, b"edit")?;
    assert!(lib.reuse("remote", 4, None, &ctrl)?.is_none());
    assert!(lib.locate(key, &ctrl).is_err());
    fs::write(&first.path, b"different")?;
    let current = lib.snapshot()?;
    assert_eq!(current.used, 9);
    assert_eq!(current.files[0].state, Availability::Changed);
    fs::remove_file(first.path)?;
    let missing = lib.snapshot()?;
    assert_eq!(missing.used, 0);
    assert_eq!(missing.files[0].state, Availability::Missing);
    assert_eq!(lib.clear(None)?.files.len(), 0);
    Ok(())
}

#[test]
fn concurrent_budget_counts_live_jobs_across_users_and_leaves_exports_alone() -> Test {
    let root = tempdir()?;
    let a = local(root.path(), "a");
    let b = local(root.path(), "b");
    let preferences = settings(root.path());
    a.configure(preferences.clone())?;
    let first = a.reserve("one", "file.txt", Some(16 * MIB), &Destination::Managed)?;
    assert!(
        a.reserve("one", "file.txt", Some(1), &Destination::Managed)
            .is_err()
    );
    assert!(matches!(
        b.reserve("one", "file.txt", Some(1), &Destination::Managed),
        Err(LARGE)
    ));
    assert_eq!(b.snapshot()?.reserved, 16 * MIB);
    let export = b.reserve(
        "copy",
        "file.txt",
        Some(4),
        &Destination::Folder(preferences.folder.clone()),
    )?;
    assert_eq!(export.path, preferences.folder.join("file (1).txt"));
    let file = write(&b, export, b"data")?.0;
    assert!(!file.managed && file.path.is_file());
    assert_eq!(a.snapshot()?.used, 0);
    assert_eq!(
        b.reuse("copy", 4, None, &Control::default())?
            .ok_or(FILE)?
            .path,
        file.path
    );
    drop(first);
    assert_eq!(b.snapshot()?.reserved, 0);
    let following = b.reserve("one", "file.txt", Some(4), &Destination::Managed)?;
    fs::write(&following.path, b"user")?;
    assert!(write(&b, following, b"data").is_err());
    assert_eq!(fs::read(preferences.folder.join("file.txt"))?, b"user");
    assert_eq!(b.snapshot()?.reserved, 0);
    assert_eq!(b.clear(None)?.used, 0);
    assert_eq!(fs::read(file.path)?, b"data");
    Ok(())
}

#[test]
fn interrupted_writes_only_remove_journaled_temporary_files() -> Test {
    let root = tempdir()?;
    let a = local(root.path(), "a");
    let folder = a.configure(settings(root.path()))?.settings.folder;
    let unrelated = folder.join(".murmur-unknown.part");
    fs::write(&unrelated, b"local")?;
    let slot = a.reserve("one", "preview.pdf", Some(9), &Destination::Managed)?;
    let (handle, path) = slot.temp.keep()?;
    assert_eq!(a.snapshot()?.reserved, 9);
    assert!(path.exists());
    drop(handle);
    let b = local(root.path(), "b");
    assert_eq!(b.snapshot()?.reserved, 0);
    assert!(!path.exists());
    assert_eq!(fs::read(unrelated)?, b"local");
    let slot = a.reserve("two", "preview.pdf", Some(20), &Destination::Managed)?;
    let (handle, path) = slot.temp.keep()?;
    drop(handle);
    fs::rename(&path, folder.join("moved"))?;
    fs::write(&path, b"external")?;
    assert_eq!(b.snapshot()?.reserved, 0);
    assert_eq!(fs::read(path)?, b"external");
    Ok(())
}

#[test]
fn retry_revalidates_current_permissions_and_never_adopts_another_file() -> Test {
    let dir = tempdir()?;
    let lib = local(dir.path(), "alpha");
    lib.configure(settings(dir.path()))?;
    let info = || {
        Exchange::new(
            "GET",
            "files/doc/info",
            json!({"id":"doc","name":"../report.txt","size":4}),
        )
    };
    fixture::run(
        vec![
            info(),
            Exchange::new("GET", "files/doc", json!(1234)),
            info().status(403),
            info(),
            info(),
            Exchange::new("GET", "files/doc", json!(1234)),
            info(),
            Exchange::new("GET", "files/doc", json!(123)),
            info(),
            Exchange::new("GET", "files/doc", json!(null)).status(403),
            Exchange::new(
                "GET",
                "files/doc/info",
                json!({"id":"doc","name":"hidden","size":4,"redacted":true}),
            ),
            Exchange::new(
                "GET",
                "files/doc/info",
                json!({"id":"another","name":"different","size":4}),
            ),
            Exchange::new(
                "GET",
                "files/doc/info",
                json!({"id":"doc","name":"report.txt"}),
            ),
        ],
        |s| {
            let run = || {
                s.save_document(
                    Some(&lib),
                    "doc",
                    "untrusted",
                    &Destination::Managed,
                    &Control::default(),
                )
            };
            let Reply::Saved(first, false) = run()? else {
                return Err(FILE.into());
            };
            assert_eq!(first.name, "report.txt");
            assert_eq!(fs::read(&first.path)?, b"1234");
            assert!(run().is_err());
            assert!(matches!(run()?,Reply::Saved(row,true) if row.key==first.key));
            fs::write(&first.path, b"abcd")?;
            let Reply::Saved(second, false) = run()? else {
                return Err(FILE.into());
            };
            assert_eq!(fs::read(&first.path)?, b"abcd");
            assert_eq!(fs::read(&second.path)?, b"1234");
            fs::remove_file(second.path)?;
            for _ in 0..5 {
                assert!(run().is_err());
            }
            Ok(())
        },
    )
}

#[test]
fn settings_limits_cancellation_and_truncated_streams() -> Test {
    for value in [0, 15, 102_401] {
        assert!(
            Settings {
                limit_mb: value,
                ..Settings::default()
            }
            .validate()
            .is_err()
        );
    }
    assert!(
        Settings {
            folder: "relative".into(),
            ..Settings::default()
        }
        .validate()
        .is_err()
    );
    let mut file = tempfile::tempfile()?;
    let control = Control::default();
    for size in [2, 4] {
        assert_eq!(
            disk::write(&b"abc"[..], &mut file, Some(size), &control),
            Err(FILE)
        );
    }
    assert!(control.cancel());
    assert_eq!(
        disk::write(&b"abc"[..], &mut file, None, &control),
        Err(crate::transfer::CANCELLED)
    );
    Ok(())
}

pub fn exercise(s: &Session, file: &str, root: &Path) -> Result<()> {
    if std::env::var("MURMUR_TEST_KEYRING").as_deref() != Ok("isolated") {
        return Ok(());
    }
    let run = |request| {
        let control = Control::default();
        let key = control.id();
        if let Event::Downloads(id, reply) =
            s.execute(crate::Command::Downloads(request, control))?
            && id == key
        {
            reply.map(|r| *r)
        } else {
            Err("Missing download event")
        }
    };
    let Reply::History(initial) = run(Request::History)? else {
        return Err(INDEX);
    };
    let config = settings(root);
    let Reply::History(current) = run(Request::Configure(config.clone()))? else {
        return Err(INDEX);
    };
    assert_eq!(current.settings, config);
    let get = || {
        run(Request::Save(
            file.to_owned(),
            "unnamed".into(),
            Destination::Managed,
        ))
    };
    let Reply::Saved(first, false) = get()? else {
        return Err(FILE);
    };
    assert_eq!(first.path, config.folder.join("message.txt"));
    assert_eq!(fs::read(&first.path).map_err(|_| FILE)?, b"Test text");
    assert!(matches!(get()?,Reply::Saved(next,true) if next.key==first.key));
    assert!(
        matches!(run(Request::Locate(first.key,Action::Reveal))?,Reply::Located(_,Action::Reveal,p) if p==first.path)
    );
    let Reply::History(before_clear) = run(Request::History)? else {
        return Err(INDEX);
    };
    assert_eq!(before_clear.files.len(), 1);
    let Reply::History(after) = run(Request::Clear(None))? else {
        return Err(INDEX);
    };
    assert_eq!(after.files.len(), 0);
    assert_eq!(after.used, 9);
    assert!(first.path.is_file());
    run(Request::Configure(initial.settings))?;
    Ok(())
}

#[test]
fn recover_rename_before_catalog_commit_and_refuse_changed_identity() -> Test {
    use sha2::{Digest, Sha256};
    let root = tempdir()?;
    let lib = local(root.path(), "gamma");
    lib.configure(settings(root.path()))?;
    let mut slot = lib.reserve("id", "guide.txt", Some(6), &Destination::Managed)?;
    std::io::Write::write_all(&mut slot.temp, b"guide!")?;
    let key = slot.key;
    lib.transaction(true, |idx| {
        let job = &mut idx.pending[0];
        job.entry.digest = Sha256::digest(b"guide!").into();
        job.ready = true;
        Ok(())
    })?;
    slot.temp.persist_noclobber(&slot.path)?;
    let reopen = local(root.path(), "gamma");
    let current = reopen.snapshot()?;
    assert_eq!(current.files.len(), 1);
    assert_eq!(current.reserved, 0);
    assert_eq!(current.used, 6);
    let path = reopen.locate(key, &Control::default())?;
    fs::rename(&path, root.path().join("moved"))?;
    fs::write(&path, b"guide!")?;
    assert!(reopen.locate(key, &Control::default()).is_err());
    assert_eq!(reopen.snapshot()?.files[0].state, Availability::Changed);
    assert_eq!(reopen.snapshot()?.used, 0);
    Ok(())
}

#[test]
fn concurrent_reservations_cannot_exceed_budget() -> Test {
    let dir = tempdir()?;
    let folder = dir.path();
    local(folder, "owner").configure(settings(folder))?;
    let start = std::sync::Barrier::new(4);
    let jobs = std::thread::scope(|scope| {
        let wait = &start;
        (0..4)
            .map(|i| {
                scope.spawn(move || {
                    let client = local(folder, &format!("person-{i}"));
                    wait.wait();
                    client.reserve("id", "same.txt", Some(8 * MIB), &Destination::Managed)
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|task| task.join().ok()?.ok())
            .collect::<Vec<_>>()
    });
    assert_eq!(jobs.len(), 2);
    assert_ne!(jobs[0].path, jobs[1].path);
    assert_eq!(local(folder, "x").snapshot()?.reserved, 16 * MIB);
    drop(jobs);
    assert_eq!(local(folder, "x").snapshot()?.reserved, 0);
    Ok(())
}

#[test]
fn damaged_catalog_allows_only_explicit_untracked_exports() -> Test {
    let dir = tempdir()?;
    let lib = local(dir.path(), "owner");
    let index = dir.path().join("index");
    fs::write(&index, b"damaged")?;
    let path = dir.path().join("report.txt");
    let copy = || Exchange::new("GET", "files/doc", json!(1234));
    fixture::run(
        vec![
            Exchange::new(
                "GET",
                "files/doc/info",
                json!({"id":"doc","name":"report.txt","size":4}),
            ),
            copy(),
            copy(),
        ],
        |s| {
            let save = |library, target: &Destination| {
                s.save_document(library, "doc", "../report.txt", target, &Control::default())
            };
            assert!(matches!(
                save(Some(&lib), &Destination::Managed),
                Err(INDEX)
            ));
            assert!(!path.exists());
            let Reply::Saved(receipt, false) = save(Some(&lib), &Destination::Exact(path.clone()))?
            else {
                return Err(FILE.into());
            };
            assert!(!receipt.indexed);
            assert_eq!(receipt.path, path);
            assert_eq!(fs::read(&path)?, b"1234");
            let Reply::Saved(second, false) = save(None, &Destination::Folder(dir.path().into()))?
            else {
                return Err(FILE.into());
            };
            assert!(!second.indexed);
            assert_eq!(second.path, dir.path().join("report (1).txt"));
            assert_eq!(fs::read(second.path)?, b"1234");
            assert_eq!(fs::read(&index)?, b"damaged");
            Ok(())
        },
    )
}

#[test]
fn refuse_invalid_folders_wrong_lengths_and_exhausted_names() -> Test {
    let dir = tempdir()?;
    let lib = local(dir.path(), "owner");
    lib.configure(settings(dir.path()))?;
    let missing = Destination::Folder(dir.path().join("missing"));
    assert!(matches!(
        lib.reserve("id", "name", None, &missing),
        Err(FILE)
    ));
    let item = lib.reserve("id", "name", Some(3), &Destination::Managed)?;
    let path = item.path.clone();
    assert!(matches!(write(&lib, item, b"wrong"), Err(FILE)));
    assert!(!path.exists());
    assert_eq!(lib.snapshot()?.reserved, 0);
    assert_eq!(disk::unique(dir.path(), "name", |_| true), Err(FILE));
    Ok(())
}

#[test]
fn interrupted_writes_report_cancellation_only_when_requested() -> Test {
    struct Broken<'a>(Option<&'a Control>);
    impl std::io::Read for Broken<'_> {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            if let Some(task) = self.0 {
                let _ = task.cancel();
            }
            Err(std::io::ErrorKind::ConnectionReset.into())
        }
    }

    let mut file = tempfile::tempfile()?;
    let control = Control::default();
    assert_eq!(
        disk::write(Broken(None), &mut file, None, &control),
        Err(FILE)
    );
    assert_eq!(
        disk::write(Broken(Some(&control)), &mut file, None, &control),
        Err(crate::transfer::CANCELLED)
    );
    Ok(())
}

#[test]
fn unsafe_requests_and_unavailable_targets_fail_without_publication() -> Test {
    let dir = tempdir()?;
    assert!(disk::Identity::capture(dir.path()).is_err());
    let lib = local(dir.path(), "owner");
    let missing = dir.path().join("unavailable");
    assert!(matches!(local(&missing, "owner").snapshot(), Err(INDEX)));
    let path = dir.path().join("existing");
    fs::write(&path, "original")?;
    let request = || Exchange::new("GET", "files/doc", json!(42));
    fixture::run(vec![request(), request()], |session| {
        let control = Control::default();
        let target = Destination::Exact(path.clone());
        assert_eq!(session.download("../bad", &path, &control), Err(DENIED));
        assert!(matches!(
            session.downloads(
                Request::Save("../bad".into(), "x".into(), target.clone()),
                &control
            ),
            Err(DENIED)
        ));
        assert!(
            session
                .save_document(Some(&lib), "doc", "copy", &target, &control)
                .is_err()
        );
        assert!(matches!(
            session.save_document(
                None,
                "doc",
                "copy",
                &Destination::Exact(missing.join("new")),
                &control
            ),
            Err(FILE)
        ));
        assert_eq!(fs::read(&path)?, b"original");
        assert!(!missing.exists());
        Ok(())
    })
}
