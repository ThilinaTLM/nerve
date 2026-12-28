use super::*;

#[test]
fn commands_leave_memory_for_nerve_and_the_desktop() {
    let left = |gib: u64| gib * GIB - command_memory_bytes(gib * GIB);
    assert_eq!(left(2), GIB);
    assert_eq!(left(8), 2 * GIB);
    assert!(left(40) > 5 * GIB && left(40) <= 6 * GIB);
}
