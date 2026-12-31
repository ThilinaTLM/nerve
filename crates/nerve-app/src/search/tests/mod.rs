use std::sync::Arc;

use gpui::TestAppContext;
use serde_json::json;

use super::results::{FileHits, NameResults, Results};
use super::*;

fn model(cx: &mut TestAppContext) -> Entity<SearchModel> {
    let index = cx.new(|cx| ProjectIndex::new(cx));
    let model = cx.new(|cx| SearchModel::new(&index, Client::offline(), cx));
    model.update(cx, |model, _| {
        model.project = Some("p".into());
        model.visible = true;
    });
    model
}

fn found(path: &str) -> Result<Found, ClientError> {
    let file = FileHits {
        path: path.into(),
        hits: Vec::new(),
    };
    Ok(Found::Text(Arc::new(Results::new(vec![file], false, 1))))
}

/// Types without the pause, so the test decides when a search starts.
fn type_text(model: &mut SearchModel, text: &str, cx: &mut Context<SearchModel>) {
    model.edit(|query| query.text = text.into(), cx);
    model.debounce = None;
}

fn shown(model: &SearchModel) -> Option<&str> {
    match model.results()? {
        Found::Text(results) => Some(&*results.files[0].path),
        Found::Names(_) => Some("names"),
    }
}

#[gpui::test]
fn a_newer_query_waits_and_the_older_answer_is_dropped(cx: &mut TestAppContext) {
    model(cx).update(cx, |model, cx| {
        type_text(model, "a", cx);
        assert_eq!(model.begin().expect("sent").query.text, "a");
        for text in ["ab", "abc"] {
            type_text(model, text, cx);
            assert_eq!(model.begin(), None);
        }
        assert!(model.finish(found("old")));
        assert_eq!((shown(model), model.status()), (None, &Status::Searching));
        assert_eq!(model.begin().expect("the newest").query.text, "abc");
        assert!(!model.finish(found("new")));
        assert_eq!((shown(model), model.status()), (Some("new"), &Status::Idle));
    });
}

#[gpui::test]
fn an_answer_for_another_project_or_a_cleared_query_is_dropped(cx: &mut TestAppContext) {
    model(cx).update(cx, |model, cx| {
        type_text(model, "a", cx);
        model.begin().expect("sent");
        model.visible = false;
        model.follow(Some("other".into()), cx);
        assert!(!model.finish(found("p's file")));
        assert_eq!((shown(model), model.running.is_none()), (None, true));
        // The hidden panel searches the new project when it is shown.
        assert!(model.stale);

        model.begin().expect("sent");
        type_text(model, "", cx);
        assert!(!model.finish(found("late")));
        assert_eq!((shown(model), model.status()), (None, &Status::Idle));
        assert_eq!(model.begin(), None);
    });
}

#[gpui::test]
fn another_scope_searches_again_without_the_old_results(cx: &mut TestAppContext) {
    model(cx).update(cx, |model, cx| {
        type_text(model, "a", cx);
        model.begin().expect("sent");
        model.finish(found("a.rs"));
        model.edit(|query| query.scope = Scope::Names, cx);
        assert_eq!((shown(model), model.status()), (None, &Status::Searching));
        assert_eq!(model.begin().expect("sent").query.scope, Scope::Names);
        let names = Found::Names(Arc::new(NameResults::default()));
        assert!(!model.finish(Ok(names)));
        assert_eq!(shown(model), Some("names"));
    });
}

#[gpui::test]
fn an_invalid_pattern_clears_the_results_and_names_the_column(cx: &mut TestAppContext) {
    let rejected = |details: serde_json::Value| ClientError::Protocol {
        code: "DomainValidationFailed".into(),
        message: "Unclosed group".into(),
        details: details.as_object().cloned().unwrap_or_default(),
    };
    model(cx).update(cx, |model, cx| {
        type_text(model, "a", cx);
        model.begin().expect("sent");
        model.finish(found("a.rs"));
        type_text(model, "a(", cx);
        model.begin().expect("sent");
        model.finish(Err(rejected(
            json!({"code": "INVALID_SEARCH_PATTERN", "column": 2}),
        )));
        let status = Status::InvalidPattern("Unclosed group (column 2)".into());
        assert_eq!((shown(model), model.status()), (None, &status));
    });
    assert_eq!(
        failure(&rejected(json!({}))),
        Status::Failed("Unclosed group".into())
    );
}
