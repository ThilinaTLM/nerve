use super::*;

#[test]
fn ios_needs_the_installed_app_before_anything_else() {
    let env = PushEnvironment {
        ios: true,
        ..Default::default()
    };
    assert_eq!(derive(env), PushStatus::NeedsInstall);
}

#[test]
fn on_needs_the_permission_and_the_daemons_copy() {
    let mut env = PushEnvironment {
        apis: true,
        granted: true,
        ..Default::default()
    };
    assert_eq!(derive(env), PushStatus::Off);
    env.subscribed = true;
    assert_eq!(derive(env), PushStatus::On);
    env.denied = true;
    assert_eq!(derive(env), PushStatus::Blocked);
}
