use super::*;

fn draft(id: &str) -> DraftTab {
    DraftTab {
        id: id.into(),
        project_id: "p".into(),
        profile: None,
        has_text: false,
    }
}

fn conv(id: &str) -> TabKey {
    TabKey::Conversation(id.into())
}

fn dr(id: &str) -> TabKey {
    TabKey::Draft(id.into())
}

fn new() -> Tabs {
    let mut tabs = Tabs::default();
    tabs.select_project("p");
    tabs
}

fn draft_in(id: &str, project: &str) -> DraftTab {
    DraftTab {
        project_id: project.into(),
        ..draft(id)
    }
}

fn keys(tabs: &Tabs) -> Vec<TabKey> {
    tabs.items().iter().map(Tab::key).collect()
}

#[test]
fn several_drafts_open_side_by_side() {
    let mut tabs = new();
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c1");
    tabs.open_draft(draft("b"));
    assert_eq!(keys(&tabs), [dr("a"), conv("c1"), dr("b")]);
    assert_eq!(tabs.active(), Some(&dr("b")));
    assert_eq!(tabs.active_draft().map(|d| d.id.as_str()), Some("b"));
    assert_eq!(tabs.active_conversation(), None);
}

#[test]
fn promote_replaces_the_draft_in_place() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c2");
    tabs.activate(&dr("a"));
    tabs.promote("a", "c3");
    assert_eq!(keys(&tabs), [conv("c1"), conv("c3"), conv("c2")]);
    assert_eq!(tabs.active(), Some(&conv("c3")));
}

#[test]
fn promoting_a_background_draft_keeps_the_active_tab() {
    let mut tabs = new();
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c1");
    tabs.promote("a", "c2");
    assert_eq!(keys(&tabs), [conv("c2"), conv("c1")]);
    assert_eq!(tabs.active(), Some(&conv("c1")));
}

#[test]
fn closing_the_active_tab_selects_the_most_recently_used() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c2");
    tabs.activate(&conv("c1"));
    tabs.activate(&conv("c2"));
    tabs.close(&conv("c2"));
    assert_eq!(tabs.active(), Some(&conv("c1")));
    tabs.activate(&dr("a"));
    tabs.close(&dr("a"));
    assert_eq!(tabs.active(), Some(&conv("c1")));
    tabs.close(&conv("c1"));
    assert_eq!(tabs.active(), None);
    assert!(tabs.items().is_empty());
}

#[test]
fn closing_without_history_takes_the_right_neighbour_else_the_left() {
    let mut saved = SavedTabs::new();
    saved.insert(
        "p".into(),
        SavedSession {
            tabs: vec![
                SavedTab::Conversation { id: "c1".into() },
                SavedTab::Conversation { id: "c2".into() },
                SavedTab::Conversation { id: "c3".into() },
            ],
            active: Some(0),
            mru: vec![],
        },
    );
    let mut tabs = new();
    tabs.restore(saved, |_| true, |_, _| true, |_| true);
    assert_eq!(tabs.active(), Some(&conv("c1")));
    tabs.close(&conv("c1"));
    assert_eq!(tabs.active(), Some(&conv("c2")));
}

#[test]
fn closing_a_background_tab_keeps_the_active_one() {
    let mut tabs = new();
    tabs.open_draft(draft("a"));
    tabs.open_draft(draft("b"));
    tabs.close(&dr("a"));
    assert_eq!(tabs.active(), Some(&dr("b")));
}

#[test]
fn drafts_reorder_like_conversations() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c2");
    tabs.move_tab(&dr("a"), 3);
    assert_eq!(keys(&tabs), [conv("c1"), conv("c2"), dr("a")]);
    tabs.move_tab(&dr("a"), 0);
    assert_eq!(keys(&tabs), [dr("a"), conv("c1"), conv("c2")]);
}

#[test]
fn projects_keep_separate_tabs_and_active_tab() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.select_project("q");
    assert!(tabs.items().is_empty());
    assert_eq!(tabs.active(), None);
    tabs.open_conversation("c9");
    assert_eq!(keys(&tabs), [conv("c9")]);
    tabs.select_project("p");
    assert_eq!(keys(&tabs), [conv("c1"), dr("a")]);
    assert_eq!(tabs.active(), Some(&dr("a")));
    assert!(!tabs.activate(&conv("c9")));
    tabs.select_project("q");
    assert_eq!(tabs.active(), Some(&conv("c9")));
}

#[test]
fn closing_stays_within_the_project() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.select_project("q");
    tabs.open_conversation("c2");
    tabs.close(&conv("c2"));
    assert_eq!(tabs.active(), None);
    assert!(tabs.close(&conv("c1")).is_none());
    tabs.select_project("p");
    assert_eq!(tabs.active(), Some(&conv("c1")));
}

#[test]
fn a_draft_opens_and_promotes_in_its_own_project() {
    let mut tabs = new();
    tabs.open_draft(draft_in("a", "q"));
    assert!(tabs.items().is_empty());
    assert!(tabs.draft("a").is_some());
    tabs.promote("a", "c1");
    assert!(tabs.items().is_empty());
    tabs.select_project("q");
    assert_eq!(keys(&tabs), [conv("c1")]);
    assert_eq!(tabs.active(), Some(&conv("c1")));
}

#[test]
fn snapshot_round_trips_and_drops_stale_tabs() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_conversation("gone");
    tabs.open_draft(draft("a"));
    tabs.activate(&conv("c1"));
    tabs.select_project("q");
    tabs.open_conversation("c2");
    tabs.select_project("lost");
    tabs.open_conversation("c3");
    let saved = tabs.snapshot();

    let mut restored = Tabs::default();
    restored.restore(saved, |p| p != "lost", |_, id| id != "gone", |id| id == "a");
    restored.select_project("p");
    assert_eq!(keys(&restored), [conv("c1"), dr("a")]);
    assert_eq!(restored.active(), Some(&conv("c1")));
    // Back to the previous active tab on close.
    restored.close(&conv("c1"));
    assert_eq!(restored.active(), Some(&dr("a")));
    restored.select_project("q");
    assert_eq!(keys(&restored), [conv("c2")]);
    restored.select_project("lost");
    assert!(restored.items().is_empty());
}

#[test]
fn a_diagram_opens_once_and_survives_a_restore() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    let diagram = DiagramTab::new("Flowchart".into(), "flowchart TD\n  A --> B".into());
    tabs.open_diagram(diagram.clone());
    tabs.activate(&conv("c1"));
    // The same source activates the open tab.
    tabs.open_diagram(DiagramTab::new("Flowchart".into(), diagram.source.clone()));
    assert_eq!(
        keys(&tabs),
        [conv("c1"), TabKey::Diagram(diagram.id.clone())]
    );
    assert_eq!(tabs.active_diagram(), Some(&diagram));

    let mut restored = Tabs::default();
    restored.restore(tabs.snapshot(), |_| true, |_, _| true, |_| true);
    restored.select_project("p");
    assert_eq!(restored.active_diagram(), Some(&diagram));
}

fn launch(id: &str) -> TabKey {
    TabKey::LaunchOutput(id.into())
}

#[test]
fn a_launch_entry_opens_one_tab_and_switches_runs() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_launch_output("e1", Some("launch_1".into()));
    tabs.open_conversation("c2");
    tabs.open_launch_output("e1", Some("launch_2".into()));
    assert_eq!(keys(&tabs), [conv("c1"), launch("e1"), conv("c2")]);
    assert_eq!(tabs.active(), Some(&launch("e1")));
    assert_eq!(
        tabs.active_launch_output()
            .and_then(|l| l.run_id.as_deref()),
        Some("launch_2")
    );
    // Opening without a run follows the newest one.
    tabs.open_launch_output("e1", None);
    assert_eq!(
        tabs.launch_output("e1").and_then(|l| l.run_id.as_deref()),
        None
    );
    tabs.show_launch_run("e1", Some("launch_3"));
    assert_eq!(
        tabs.launch_output("e1").and_then(|l| l.run_id.as_deref()),
        Some("launch_3")
    );
    tabs.show_launch_run("e1", None);
    assert_eq!(tabs.launch_output("e1").unwrap().run_id, None);
}

#[test]
fn launch_tabs_close_and_persist_without_their_run() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_launch_output("e1", Some("launch_1".into()));
    let saved = tabs.snapshot();
    let json = serde_json::to_string(&saved).unwrap();
    let saved: SavedTabs = serde_json::from_str(&json).unwrap();

    let mut restored = Tabs::default();
    restored.restore(saved, |_| true, |_, _| true, |_| true);
    restored.select_project("p");
    assert_eq!(keys(&restored), [conv("c1"), launch("e1")]);
    assert_eq!(restored.active(), Some(&launch("e1")));
    assert_eq!(restored.launch_output("e1").unwrap().run_id, None);

    assert!(restored.close(&launch("e1")).is_some());
    assert_eq!(restored.active(), Some(&conv("c1")));
}

fn command(id: &str) -> TabKey {
    TabKey::Command(id.into())
}

#[test]
fn a_command_opens_one_tab_and_survives_a_restore() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_command(CommandTab {
        id: "bash_1".into(),
        conversation_id: "c1".into(),
        command: "make build".into(),
    });
    tabs.open_conversation("c2");
    tabs.open_command(CommandTab {
        id: "bash_1".into(),
        conversation_id: "c1".into(),
        command: "make build".into(),
    });
    assert_eq!(keys(&tabs), [conv("c1"), command("bash_1"), conv("c2")]);
    assert_eq!(tabs.active(), Some(&command("bash_1")));
    assert_eq!(
        tabs.active_command().map(|c| c.command.as_str()),
        Some("make build")
    );

    let saved = tabs.snapshot();
    let json = serde_json::to_string(&saved).unwrap();
    let saved: SavedTabs = serde_json::from_str(&json).unwrap();
    let mut restored = Tabs::default();
    restored.restore(saved, |_| true, |_, _| true, |_| true);
    restored.select_project("p");
    assert_eq!(keys(&restored), [conv("c1"), command("bash_1"), conv("c2")]);
    assert_eq!(restored.active(), Some(&command("bash_1")));
    assert_eq!(
        restored
            .command("bash_1")
            .map(|c| c.conversation_id.as_str()),
        Some("c1")
    );
    assert!(restored.close(&command("bash_1")).is_some());
    assert_eq!(restored.active(), Some(&conv("c2")));
}

#[test]
fn a_git_diff_opens_once_per_file_and_area_and_survives_a_restore() {
    let diff = |staged| GitDiffTab {
        repo: ".".into(),
        path: "src/a.rs".into(),
        staged,
    };
    let mut tabs = new();
    tabs.open_git_diff(diff(false));
    tabs.open_git_diff(diff(true));
    tabs.open_git_diff(diff(false));
    assert_eq!(tabs.items().len(), 2);
    assert_eq!(tabs.active_git_diff(), Some(&diff(false)));
    let mut restored = Tabs::default();
    restored.restore(tabs.snapshot(), |_| true, |_, _| true, |_| true);
    restored.select_project("p");
    assert_eq!(keys(&restored), keys(&tabs));
    assert_eq!(restored.active_git_diff(), Some(&diff(false)));
}

#[test]
fn a_comparison_opens_once_and_is_not_restored() {
    let file = FileTab::new("p", "src/a.rs", None);
    let mut tabs = new();
    tabs.open_file(file.clone());
    tabs.open_compare(CompareTab::new(&file));
    tabs.open_compare(CompareTab::new(&file));
    assert_eq!(tabs.items().len(), 2);
    assert_eq!(
        tabs.active(),
        Some(&TabKey::Compare(CompareTab::new(&file).id()))
    );
    let mut restored = Tabs::default();
    restored.restore(tabs.snapshot(), |_| true, |_, _| true, |_| true);
    restored.select_project("p");
    assert_eq!(restored.items().len(), 1);
    assert_eq!(restored.active(), Some(&TabKey::File(file.id())));
}

#[test]
fn a_request_preview_refreshes_in_place_switches_section_and_is_not_restored() {
    let preview = |section| RequestPreviewTab {
        source_id: "conv_1".into(),
        project_id: "p".into(),
        section,
        system_prompt: "prompt".into(),
        tools_text: Some("tools".into()),
        tool_count: Some(2),
    };
    let mut tabs = new();
    tabs.open_request_preview(preview(PreviewSection::SystemPrompt));
    assert_eq!(tabs.items().len(), 1);
    let id = preview(PreviewSection::SystemPrompt).id();
    assert_eq!(
        tabs.active_request_preview().unwrap().section,
        PreviewSection::SystemPrompt
    );
    assert!(tabs.set_request_preview_section(&id, PreviewSection::Tools));
    assert!(!tabs.set_request_preview_section(&id, PreviewSection::Tools));
    assert_eq!(
        tabs.active_request_preview().unwrap().section,
        PreviewSection::Tools
    );

    // A second snapshot for the same source replaces the open one in place.
    let mut refreshed = preview(PreviewSection::Tools);
    refreshed.system_prompt = "new prompt".into();
    tabs.open_request_preview(refreshed);
    assert_eq!(tabs.items().len(), 1);
    assert_eq!(
        tabs.active_request_preview().unwrap().system_prompt,
        "new prompt"
    );

    // Previews need live composer state, so they are not restored.
    let mut restored = Tabs::default();
    restored.restore(tabs.snapshot(), |_| true, |_, _| true, |_| true);
    restored.select_project("p");
    assert!(restored.items().is_empty());
}

#[test]
fn a_pull_request_opens_once_and_survives_a_restore() {
    let pr = |repo: &str, number| PullRequestTab {
        repo: repo.into(),
        number,
    };
    let mut tabs = new();
    tabs.open_pull_request(pr(".", 7));
    tabs.open_pull_request(pr("wt", 7));
    tabs.open_pull_request(pr(".", 7));
    assert_eq!(tabs.items().len(), 2);
    assert_eq!(tabs.active_pull_request(), Some((".".to_string(), 7)));
    assert_eq!(
        tabs.pull_requests(),
        [(".".to_string(), 7), ("wt".to_string(), 7)]
    );
    let mut restored = Tabs::default();
    restored.restore(tabs.snapshot(), |_| true, |_, _| true, |_| true);
    restored.select_project("p");
    assert_eq!(keys(&restored), keys(&tabs));
    assert_eq!(restored.active_pull_request(), Some((".".to_string(), 7)));
}

#[test]
fn an_issue_is_not_the_pull_request_of_its_number_and_survives_a_restore() {
    let mut tabs = new();
    tabs.open_pull_request(PullRequestTab {
        repo: ".".into(),
        number: 7,
    });
    let issue = IssueTab {
        repo: ".".into(),
        number: 7,
    };
    tabs.open_issue(issue.clone());
    tabs.open_issue(issue.clone());
    assert_eq!(tabs.items().len(), 2);
    assert_eq!(tabs.issues(), [(".".to_string(), 7)]);
    let mut restored = Tabs::default();
    restored.restore(tabs.snapshot(), |_| true, |_, _| true, |_| true);
    restored.select_project("p");
    assert_eq!(keys(&restored), keys(&tabs));
    assert_eq!(restored.active(), Some(&TabKey::Issue(issue.id())));
}

#[test]
fn removing_a_project_drops_its_session() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.remove_project("p");
    assert!(tabs.items().is_empty());
    assert_eq!(tabs.active(), None);
    assert!(tabs.snapshot().is_empty());

    tabs.select_project("p");
    tabs.open_conversation("c2");
    tabs.remove_project("other");
    assert_eq!(keys(&tabs), [conv("c2")]);
}

#[test]
fn file_tabs_dedupe_retarget_and_restore() {
    let mut tabs = new();
    tabs.open_file(FileTab::new("p", "src/a.rs", None));
    tabs.open_file(FileTab::new("p", "src/b.rs", Some(3)));
    // Opening an open file at a line retargets its tab instead of adding one.
    tabs.open_file(FileTab::new("p", "src/a.rs", Some(40)));
    assert_eq!(tabs.items().len(), 2);
    assert_eq!(tabs.active_file().map(|f| f.line), Some(Some(40)));

    let saved = tabs.snapshot();
    let mut restored = new();
    restored.restore(saved, |_| true, |_, _| true, |_| true);
    assert_eq!(restored.items().len(), 2);
    // The line is not saved.
    assert_eq!(restored.active_file().map(|f| f.line), Some(None));
    assert_eq!(restored.active_file().unwrap().path, "src/a.rs");
}

#[test]
fn shifting_moves_a_tab_one_slot_and_stops_at_the_edges() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c2");
    assert!(tabs.shift_tab(&dr("a"), -1));
    assert_eq!(keys(&tabs), [dr("a"), conv("c1"), conv("c2")]);
    assert!(!tabs.shift_tab(&dr("a"), -1));
    assert!(tabs.shift_tab(&dr("a"), 1));
    assert!(tabs.shift_tab(&dr("a"), 1));
    assert_eq!(keys(&tabs), [conv("c1"), conv("c2"), dr("a")]);
    assert!(!tabs.shift_tab(&dr("a"), 1));
    assert!(!tabs.shift_tab(&conv("missing"), 1));
}

#[test]
fn close_groups_slice_the_held_tabs() {
    let mut tabs = new();
    tabs.open_conversation("c1");
    tabs.open_draft(draft("a"));
    tabs.open_conversation("c2");
    assert_eq!(tabs.keys_left_of(&dr("a")), [conv("c1")]);
    assert_eq!(tabs.keys_right_of(&dr("a")), [conv("c2")]);
    assert_eq!(tabs.keys_except(&dr("a")), [conv("c1"), conv("c2")]);
    assert!(tabs.keys_left_of(&conv("c1")).is_empty());
    assert!(tabs.keys_right_of(&conv("c2")).is_empty());
    assert_eq!(tabs.keys_except(&conv("c1")), [dr("a"), conv("c2")]);
    assert!(tabs.keys_except(&conv("missing")).is_empty());
    assert!(tabs.keys_left_of(&conv("missing")).is_empty());
    assert!(tabs.keys_right_of(&conv("missing")).is_empty());
}

#[test]
fn a_new_preview_replaces_the_old_one_in_place_until_kept() {
    let mut tabs = new();
    let preview = |path: &str| FileTab::new("p", path, None).previewing();
    let file_key = |path: &str| TabKey::File(FileTab::new("p", path, None).id());
    tabs.open_file(FileTab::new("p", "kept.rs", None));
    tabs.open_file(preview("a.rs"));
    tabs.open_file(preview("b.rs"));
    let paths = |t: &Tabs| t.files().map(|f| f.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(&tabs), ["kept.rs", "b.rs"]);
    assert_eq!(tabs.active(), Some(&file_key("b.rs")));

    // Opening it for real keeps it, so the next preview adds a tab.
    tabs.open_file(FileTab::new("p", "b.rs", None));
    tabs.open_file(preview("c.rs"));
    assert_eq!(paths(&tabs), ["kept.rs", "b.rs", "c.rs"]);

    // A preview click on a kept tab leaves it kept; keeping is explicit.
    tabs.open_file(preview("kept.rs"));
    tabs.open_file(preview("d.rs"));
    assert_eq!(paths(&tabs), ["kept.rs", "b.rs", "d.rs"]);
    assert!(tabs.keep(&file_key("d.rs")));
    assert!(!tabs.keep(&file_key("d.rs")));
}

#[test]
fn a_tool_call_takes_the_previewed_calls_place_and_is_not_restored() {
    let call = |id: &str| ToolCallTab {
        id: id.into(),
        title: "bash".into(),
        detail: String::new(),
        preview: true,
    };
    let key = |id: &str| TabKey::ToolCall(id.into());
    let mut tabs = Tabs::default();
    tabs.select_project("p");
    tabs.open_file(FileTab::new("p", "a.rs", None).previewing());
    tabs.open_tool_call(call("one"));
    tabs.open_tool_call(call("two"));
    // The file's preview is its own.
    assert_eq!(tabs.items().len(), 2);
    assert_eq!(tabs.active(), Some(&key("two")));
    assert!(tabs.is_preview(&key("two")));

    // A kept call stays, and opening it again does not make it a preview.
    assert!(tabs.keep(&key("two")));
    tabs.open_tool_call(call("three"));
    tabs.open_tool_call(call("two"));
    assert_eq!(tabs.items().len(), 3);
    assert!(!tabs.is_preview(&key("two")));

    let saved = tabs.snapshot();
    assert_eq!(saved["p"].tabs.len(), 1);
}

#[test]
fn history_opens_beside_its_conversation_and_closes_with_it() {
    let mut tabs = Tabs::default();
    tabs.select_project("p");
    tabs.open_conversation("a");
    tabs.open_conversation("b");
    tabs.open_history("a");
    tabs.open_history("a");
    let history = TabKey::History("a".into());
    assert_eq!((tabs.items().len(), tabs.position(&history)), (3, Some(1)));
    assert_eq!(tabs.active(), Some(&history));
    assert_eq!(tabs.snapshot()["p"].tabs.len(), 2);

    tabs.close_conversation_everywhere("a");
    let b = TabKey::Conversation("b".into());
    assert_eq!((tabs.items().len(), tabs.active()), (1, Some(&b)));
}

/// A phone shows a tab once it is opened, and may have restored this one.
#[test]
fn opening_settings_again_counts_as_opening() {
    let mut tabs = Tabs::default();
    tabs.select_project("proj_a");
    tabs.open_settings(None);
    let before = tabs.opened();
    tabs.open_settings(None);
    assert_ne!(tabs.opened(), before);
}
