use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bddkit-upgrade-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

#[test]
fn releases_are_compared_by_their_numeric_parts() {
    assert!(older("0.3.9", "0.3.10"));
    assert!(older("0.9.0", "1.0.0"));
    assert!(!older("1.0.0", "1.0.0"));
    assert!(!older("1.0.1", "1.0.0"));
    assert!(
        !older("1.0.0-rc.1", "1.0.0"),
        "a pre-release suffix is ignored"
    );
    assert!(
        !older("nightly", "1.0.0"),
        "what does not parse is not older"
    );
}

#[test]
fn a_failed_backup_leaves_the_previous_upgrade_as_it_was() {
    let dir = temp("backup");
    let previous = dir.join("previous");
    std::fs::create_dir_all(&previous).expect("mkdir");
    let exe = dir.join("bddkit");
    std::fs::write(&exe, "new").expect("exe");
    // The record and binary of an earlier upgrade, and one lock backup.
    let lock = dir.join("plugins.yaml");
    std::fs::write(sibling_of_backup(&lock), "old lock").expect("backup");
    std::fs::write(previous.join(BINARY), "old binary").expect("kept");
    write_json(
        &previous.join("pending.json"),
        &Pending {
            from: "1".into(),
            to: "2".into(),
            locks: vec![lock.clone()],
        },
    )
    .expect("record");
    // A directory where the new copy must go makes the copy fail.
    std::fs::create_dir(previous.join(format!("{BINARY}.new"))).expect("blocker");

    let error = backup(&exe, &previous, &[], "3").expect_err("the copy fails");
    assert!(
        format!("{error:#}").contains("failed to back up"),
        "{error:#}"
    );
    assert_eq!(
        std::fs::read_to_string(previous.join(BINARY)).unwrap(),
        "old binary"
    );
    assert_eq!(
        std::fs::read_to_string(sibling_of_backup(&lock)).unwrap(),
        "old lock"
    );
    let record: Pending =
        serde_json::from_str(&std::fs::read_to_string(previous.join("pending.json")).unwrap())
            .unwrap();
    assert_eq!(record.to, "2");
}

#[test]
fn a_lock_backed_up_twice_keeps_the_newer_backup() {
    let dir = temp("backup-twice");
    let previous = dir.join("previous");
    let exe = dir.join("bddkit");
    std::fs::write(&exe, "bin").expect("exe");
    let lock = dir.join("plugins.yaml");

    std::fs::write(&lock, "first").expect("lock");
    backup(&exe, &previous, std::slice::from_ref(&lock), "2").expect("first backup");
    std::fs::write(&lock, "second").expect("lock");
    backup(&exe, &previous, std::slice::from_ref(&lock), "3").expect("second backup");

    assert_eq!(
        std::fs::read_to_string(sibling_of_backup(&lock)).unwrap(),
        "second"
    );
    assert!(!previous.join(format!("{BINARY}.new")).exists());
}
