use super::*;

#[test]
fn arrow_keys_wrap_between_items() {
    assert_eq!(menu_step("down", None, 3), Some(0));
    assert_eq!(menu_step("up", None, 3), Some(2));
    assert_eq!(menu_step("down", Some(2), 3), Some(0));
    assert_eq!(menu_step("up", Some(0), 3), Some(2));
    assert_eq!(menu_step("end", Some(0), 3), Some(2));
    assert_eq!(menu_step("home", Some(2), 3), Some(0));
    assert_eq!(menu_step("left", Some(1), 3), None);
    assert_eq!(menu_step("down", None, 0), None);
}

#[test]
fn checked_and_radio_items_carry_their_state() {
    let checkbox = MenuEntry::item("Wrap lines", |_, _| {}).checked(true);
    assert!(matches!(
        checkbox,
        MenuEntry::Item {
            check: Some(MenuCheck::Checkbox(true)),
            ..
        }
    ));
    let radio = MenuEntry::item("Normal", |_, _| {}).radio(false);
    assert!(matches!(
        radio,
        MenuEntry::Item {
            check: Some(MenuCheck::Radio(false)),
            ..
        }
    ));
    assert!(!MenuCheck::Radio(false).is_checked());
    assert!(MenuCheck::Radio(true).is_checked());
}
