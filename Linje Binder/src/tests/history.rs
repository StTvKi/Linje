use super::*;
use crate::history::{Kind, State, Store, Transaction};
#[test]
fn history_saved_project_and_file_share_action_and_undo_is_reversible() {
    let d = Folder::new("history combined");
    let path = d.put("Notat.md", "# First");
    let mut project = project::Project::open(&d.0).unwrap();
    project.save().unwrap();
    let old = fs::read(&project.path).unwrap();
    project.values.name = "Revised".into();
    let edit = Changes {
        owner: Some("Owner".into()),
        ..Default::default()
    };
    let mut item = d.first();
    let mut tx = Transaction::update(std::slice::from_ref(&item), &edit, Some(&project)).unwrap();
    project.save_in(Some(&mut tx)).unwrap();
    item.project = Some(std::sync::Arc::new(project.clone()));
    update::apply_in(&item, &edit, &mut tx, 1).unwrap();
    tx.finish().unwrap();
    let store = Store::for_file(&path).unwrap();
    store.expire().unwrap();
    let job = store.list().unwrap().remove(0);
    assert_eq!(job.completed, 2);
    assert_eq!(job.original(0).unwrap().as_bytes(), old);
    let updated = fs::read(&path).unwrap();
    let receipt = update::Receipt::reopen(&job, 1).unwrap();
    receipt.restore().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "# First");
    let undo = store.list().unwrap().remove(0);
    update::Receipt::reopen(&undo, 0)
        .unwrap()
        .restore()
        .unwrap();
    assert_eq!(fs::read(path).unwrap(), updated);
    assert_ne!(fs::read(&project.path).unwrap(), old);
}

#[test]
fn history_restart_100_cancel_40_conflict_1() {
    let d = Folder::new("history");
    let text = include_str!("../../examples/01 - Document control.md");
    let paths = (0..100)
        .map(|i| d.put(&format!("{i} Årsplan ø.md"), text))
        .collect::<Vec<_>>();
    let store = Store::for_file(&paths[0]).unwrap();
    {
        let mut tx = Transaction::begin(d.0.clone(), Kind::Update, paths.clone(), false).unwrap();
        for (i, p) in paths.iter().take(40).enumerate() {
            tx.save(i, &file_io::revision(p).unwrap(), "# New", || Ok(()))
                .unwrap();
        }
        tx.finish().unwrap();
    }
    fs::write(&paths[3], "outside").unwrap();
    let job = store.list().unwrap().remove(0);
    eprintln!(
        "40 copies, {} source bytes, {} history bytes",
        40 * text.len(),
        job.size
    );
    let _lease = job.hold().unwrap();
    assert_eq!(store.clear(None).unwrap(), 1);
    let indices = (0..100)
        .filter(|&i| job.verify(i).is_ok())
        .collect::<Vec<_>>();
    assert_eq!(indices.len(), 39);
    let mut tx = Transaction::begin(
        d.0.clone(),
        Kind::Restore,
        indices.iter().map(|&i| paths[i].clone()).collect(),
        false,
    )
    .unwrap();
    for (j, i) in indices.into_iter().enumerate() {
        tx.save(
            j,
            &job.verify(i).unwrap(),
            &job.original(i).unwrap(),
            || Ok(()),
        )
        .unwrap();
    }
    tx.finish().unwrap();
    for (i, p) in paths.iter().enumerate() {
        assert_eq!(
            fs::read_to_string(p).unwrap(),
            if i == 3 { "outside" } else { text }
        );
    }
    assert!(
        !d.0.read_dir()
            .unwrap()
            .any(|f| f.unwrap().path().extension().is_some_and(|x| x == "bak"))
    );
}
#[test]
fn history_prepared_and_full_disk_and_tampering() {
    let d = Folder::new("history crash");
    let p = d.put("Å.md", "old");
    let store = Store::for_file(&p).unwrap();
    let start = || Transaction::begin(d.0.clone(), Kind::Update, vec![p.clone()], false);
    let mut tx = start().unwrap();
    assert!(start().is_err());
    let stamp = file_io::revision(&p).unwrap();
    let result = tx.save(0, &stamp, "new", || Err(io::ErrorKind::StorageFull.into()));
    assert!(result.is_err() && tx.stopped);
    assert_eq!(fs::read_to_string(&p).unwrap(), "old");
    drop(tx);
    let mut tx = start().unwrap();
    tx.interrupt = true;
    assert!(tx.save(0, &stamp, "new", || Ok(())).is_err());
    drop(tx);
    let job = store.list().unwrap().remove(0);
    assert!(matches!(job.state(0).unwrap(), State::Prepared));
    assert_eq!(fs::read_to_string(&p).unwrap(), "new");
    assert!(!job.closed);
    assert!(job.verify(0).is_err());
    assert_eq!(job.original(0).unwrap(), "old");
    fs::write(job.backup(0), "changed").unwrap();
    assert!(job.original(0).is_err());
    assert_eq!(store.clear(None).unwrap(), 2);
    file_io::write_atomic(&store.dir.join("limit.json"), b"1").unwrap();
    assert!(start().is_err());
    assert_eq!(fs::read_to_string(p).unwrap(), "new");
}

#[test]
fn history_limits_locks_expiry_and_modified_copy_before_swap() {
    let d = Folder::new("capacity");
    let path = d.put("Report.md", "# old");
    let store = Store::for_file(&path).unwrap();
    let begin = |allow| Transaction::begin(d.0.clone(), Kind::Update, vec![path.clone()], allow);
    let write = |value: &str| {
        let mut t = begin(false).unwrap();
        t.save(0, &file_io::revision(&path).unwrap(), value, || Ok(()))
            .unwrap();
        t.finish().unwrap();
        store.list().unwrap().remove(0)
    };
    let mut first = write("# version two");
    let lease = first.hold().unwrap();
    first.header.time = 1;
    file_io::write_atomic(
        &first.path.join("action.json"),
        &serde_json::to_vec(&first.header).unwrap(),
    )
    .unwrap();
    store.expire().unwrap();
    assert!(first.path.exists());
    drop(lease);
    store.expire().unwrap();
    assert!(!first.path.exists());
    let second = write("# version three");
    let limit = 16384 + 6 * path.as_os_str().len() as u64 + path.metadata().unwrap().len();
    file_io::write_atomic(&store.dir.join("limit.json"), limit.to_string().as_bytes()).unwrap();
    assert_eq!(
        begin(false).err().unwrap().kind(),
        io::ErrorKind::QuotaExceeded
    );
    assert!(second.path.exists());
    let mut t = begin(true).unwrap();
    assert!(!second.path.exists());
    let copy = t.folder.backup(0);
    let original = file_io::revision(&path).unwrap();
    assert!(
        t.save(0, &original, "unsafe", || fs::write(copy, "tampered"))
            .is_err()
    );
    assert!(t.stopped);
    assert_eq!(file_io::revision(&path).unwrap(), original);
    drop(t);
    assert_eq!(store.clear(None).unwrap(), 1);
}

#[test]
fn separate_process_reopens_and_verifies_history() {
    const KEY: &str = "ARK_STUDIO_TEST_RECEIPTS";
    if let Some(p) = std::env::var_os(KEY) {
        let store = Store::for_file(Path::new(&p)).unwrap();
        let job = store.list().unwrap().remove(0);
        assert!(job.closed);
        assert_eq!(job.completed, 40);
        assert_eq!(
            (0..100)
                .filter(|&i| update::Receipt::reopen(&job, i).is_ok())
                .count(),
            39
        );
        assert_eq!(job.original(0).unwrap(), "# First");
        return;
    }
    let d = Folder::new("restart");
    let paths = (0..100)
        .map(|i| d.put(&format!("{i}.md"), "# First"))
        .collect::<Vec<_>>();
    let items = d.scan().entries.into_iter().map(|e| e.source).collect();
    let edits = Changes {
        owner: Some("Team".to_owned()),
        ..Default::default()
    };
    let Output::Report(report) = jobs::run(Work::Update(items, edits), |n| n < 40).unwrap() else {
        panic!()
    };
    assert_eq!(report.backups.len(), 40);
    let changed = report.backups[3].source.path.clone();
    drop(report);
    fs::write(&changed, "external").unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "tests::history::separate_process_reopens_and_verifies_history",
        ])
        .env(KEY, &paths[0])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("1 passed"));
    assert_eq!(
        paths
            .iter()
            .filter(|p| fs::read_to_string(p).unwrap() == "# First")
            .count(),
        60
    );
}

#[test]
fn storage_failure_during_backup_preserves_prior_receipt_and_stops_job() {
    let d = Folder::new("Full disk");
    let files: Vec<_> = (0..3)
        .map(|n| d.put(&format!("{n}.md"), "original"))
        .collect();
    let store = Store::for_file(&files[0]).unwrap();
    let mut tx = Transaction::begin(d.0.clone(), Kind::Update, files.clone(), false).unwrap();
    tx.save(0, &file_io::revision(&files[0]).unwrap(), "changed", || {
        Ok(())
    })
    .unwrap();
    tx.fail_copy = true;
    let failure = tx
        .save(1, &file_io::revision(&files[1]).unwrap(), "changed", || {
            Ok(())
        })
        .unwrap_err();
    assert_eq!(failure.kind(), io::ErrorKind::StorageFull);
    tx.fail_copy = false;
    assert!(
        tx.save(2, &file_io::revision(&files[2]).unwrap(), "changed", || Ok(
            ()
        ))
        .is_err()
    );
    assert!(tx.finish().is_err());
    store.expire().unwrap();
    let job = store.list().unwrap().remove(0);
    assert!(!job.closed);
    assert_eq!(job.completed, 1);
    job.verify(0).unwrap();
    assert_eq!(job.original(0).unwrap(), "original");
    for f in &files[1..] {
        assert_eq!(fs::read_to_string(f).unwrap(), "original");
    }
}

#[test]
fn quality_damaged_history_keeps_space_and_valid_jobs() {
    let d = Folder::new("damage");
    let p = d.put("Å ø.md", "old");
    let store = Store::for_file(&p).unwrap();
    let start = || Transaction::begin(d.0.clone(), Kind::Update, vec![p.clone()], false);
    let mut tx = start().unwrap();
    tx.save(0, &file_io::revision(&p).unwrap(), "new", || Ok(()))
        .unwrap();
    tx.finish().unwrap();
    let bad = store.dir.join("job-bad");
    fs::create_dir(&bad).unwrap();
    fs::write(bad.join("action.json"), "{").unwrap();
    fs::write(bad.join("0.copy"), [0; 50000]).unwrap();
    let jobs = store.list().unwrap();
    let good = jobs.iter().find(|j| j.completed == 1).unwrap();
    assert_eq!(good.original(0).unwrap(), "old");
    assert!(jobs.iter().map(|j| j.size).sum::<u64>() > 50000);
    drop(start().unwrap());
    fs::create_dir(bad.join("unknown")).unwrap();
    assert!(store.list().unwrap().iter().any(|j| j.size_unknown));
    assert!(start().is_err());
    fs::remove_dir(bad.join("unknown")).unwrap();
    fs::write(good.path.join("0.result"), "{").unwrap();
    assert!(good.verify(0).is_err());
    assert_eq!(good.original(0).unwrap(), "old");
    assert!(store.list().unwrap().iter().all(|j| !j.closed));
    file_io::write_atomic(&store.dir.join("limit.json"), b"45000").unwrap();
    assert!(start().is_err());
    store.clear(None).unwrap();
    assert!(bad.join("0.copy").is_file() && good.backup(0).is_file());
    assert_eq!(fs::read_to_string(p).unwrap(), "new");
}
