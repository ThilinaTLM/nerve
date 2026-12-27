use std::rc::Rc;

use gpui::{AppContext as _, TestAppContext};
use serde_json::json;

use super::SignIn;
use crate::settings::api::Method;
use crate::settings::api::fake::FakeApi;

#[gpui::test]
fn a_flow_starts_with_its_own_call_and_try_again_repeats_it(cx: &mut TestAppContext) {
    let api = Rc::new(FakeApi::default());
    let flow = cx.update(|cx| cx.new(|cx| SignIn::provider(api.clone(), "openai-codex", cx)));
    cx.run_until_parked();
    flow.read_with(cx, |flow, _| {
        assert!(flow.error().is_some(), "the refused start is shown");
        assert!(!flow.busy());
    });
    flow.update(cx, |flow, cx| flow.start(cx));
    cx.run_until_parked();
    let started = json!({ "provider": "openai-codex" });
    assert_eq!(api.sent(Method::ProviderSignIn), [started.clone(), started]);
    assert!(api.sent(Method::AccountsSignIn).is_empty());
}
