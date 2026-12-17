use super::*;
use notify::event::{CreateKind, Flag, ModifyKind, RemoveKind, RenameMode};

#[test]
fn read_open_and_read_close_events_do_not_enqueue_filesystem_changes() {
    for access in [
        AccessKind::Read,
        AccessKind::Open(AccessMode::Any),
        AccessKind::Open(AccessMode::Read),
        AccessKind::Open(AccessMode::Execute),
        AccessKind::Close(AccessMode::Read),
        AccessKind::Close(AccessMode::Execute),
    ] {
        let event = Event::new(EventKind::Access(access)).add_path("read-path".into());
        assert!(filesystem_command(Ok(event)).is_none(), "{access:?}");
    }
}

#[test]
fn writes_renames_and_uncertain_events_preserve_paths() {
    for kind in [
        EventKind::Create(CreateKind::File),
        EventKind::Modify(ModifyKind::Any),
        EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
        EventKind::Remove(RemoveKind::File),
        EventKind::Access(AccessKind::Open(AccessMode::Write)),
        EventKind::Access(AccessKind::Close(AccessMode::Write)),
        EventKind::Access(AccessKind::Any),
        EventKind::Access(AccessKind::Other),
        EventKind::Access(AccessKind::Open(AccessMode::Other)),
        EventKind::Access(AccessKind::Close(AccessMode::Any)),
        EventKind::Access(AccessKind::Close(AccessMode::Other)),
        EventKind::Any,
        EventKind::Other,
    ] {
        let paths = vec![PathBuf::from("before"), PathBuf::from("after")];
        let event = Event::new(kind)
            .add_path(paths[0].clone())
            .add_path(paths[1].clone());
        assert!(
            matches!(filesystem_command(Ok(event)), Some(Command::Filesystem(actual)) if actual == paths),
            "{kind:?}"
        );
    }
}

#[test]
fn errors_and_rescan_flags_remain_overflow_even_on_read_events() {
    assert!(
        matches!(filesystem_command(Err(notify::Error::generic("synthetic error"))), Some(Command::Overflow(message)) if message.contains("synthetic error"))
    );
    for kind in [EventKind::Access(AccessKind::Read), EventKind::Any] {
        assert!(matches!(
            filesystem_command(Ok(Event::new(kind).set_flag(Flag::Rescan))),
            Some(Command::Overflow(_))
        ));
    }
}
