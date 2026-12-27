use std::cell::RefCell;

use gpui::{AppContext as _, TestAppContext};
use nerve_client::contracts::StorageCleanupTarget as Target;
use serde_json::json;

use super::*;
use crate::settings::api::fake;

#[gpui::test]
fn deleting_conversations_takes_a_second_confirmation(cx: &mut TestAppContext) {
    fake::hub(cx);
    let sent = Rc::new(RefCell::new(Vec::new()));
    let record = sent.clone();
    let dialog = cx.new(|cx| {
        CleanupDialog::new(
            Some(Target::Conversations),
            Vec::new(),
            Rc::new(move |request, _| record.borrow_mut().push(request)),
            cx,
        )
    });
    dialog.update(cx, |dialog, cx| {
        assert!(!dialog.review(cx));
        assert!(dialog.confirming);
        assert_eq!(
            dialog.deletions(),
            ["Old conversations not updated in 30 days, with their messages"]
        );
    });
    assert!(sent.borrow().is_empty());
    dialog.update(cx, |dialog, cx| assert!(dialog.review(cx)));
    assert_eq!(
        *sent.borrow(),
        [json!({ "conversationsOlderThanDays": 30 })]
    );
}
