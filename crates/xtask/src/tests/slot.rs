use super::*;

#[cfg(unix)]
fn checkout(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("xtask-slot-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("folder");
    root
}

#[test]
fn a_slot_has_its_own_home_and_ports() {
    let mut args = vec!["--theme".to_owned(), "--slot".to_owned(), "3".to_owned()];
    let slot = Slot::from_args(Path::new("/repo"), &mut args).expect("slot");
    assert_eq!((slot.http, slot.https), (43971, 43972));
    assert_eq!(slot.home, Path::new("/repo/local/slots/3/home"));
    assert_eq!(args, ["--theme"]);
    assert!(Slot::new(Path::new("/repo"), 0).is_err());
    assert!(Slot::new(Path::new("/repo"), 101).is_err());
}

#[cfg(unix)]
#[test]
fn a_linked_home_is_refused() {
    let root = checkout("link");
    fs::create_dir_all(root.join("local/slots/2")).expect("folder");
    let link = |path: &str| {
        std::os::unix::fs::symlink(std::env::temp_dir(), root.join(path)).expect("link");
    };
    link("local/slots/2/home");
    link("local/slots/4");
    assert!(Slot::new(&root, 2).expect("slot").check_paths().is_err());
    assert!(Slot::new(&root, 4).expect("slot").check_paths().is_err());
    assert!(Slot::new(&root, 3).expect("slot").check_paths().is_ok());
    fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn inherited_variables_of_another_instance_go() {
    let slot = Slot::new(Path::new("/repo"), 1).expect("slot");
    let mut command = Command::new("true");
    command
        .env("NERVE_CGROUP_ROOT", "/sys/x")
        .env("NERVE_HOME", "/home/x/.nerve");
    slot.apply(&mut command);
    let value = |name: &str| {
        command
            .get_envs()
            .find(|(key, _)| *key == name)
            .and_then(|(_, value)| value)
    };
    assert_eq!(value("NERVE_CGROUP_ROOT"), None);
    assert_eq!(value("NERVE_HOME"), Some(slot.home.as_os_str()));
}
