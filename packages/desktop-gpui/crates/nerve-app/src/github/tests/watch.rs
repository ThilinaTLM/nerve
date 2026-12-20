use super::*;

fn interest(repo: &str, visible: bool) -> Interest {
    Interest {
        repo: repo.into(),
        visible,
        ..Default::default()
    }
}

#[test]
fn merged_demand_unions_prs_and_follows_the_visible_surface() {
    let panel = Interest {
        list: true,
        ..interest(".", true)
    };
    let tab = Interest {
        prs: vec![9, 3],
        active_pr: Some(3),
        ..interest(".", true)
    };
    let hidden = Interest {
        branch: Some("old".into()),
        active_pr: Some(1),
        ..interest(".", false)
    };
    let merged = merge_interests(&[&panel, &tab, &hidden], true).unwrap();
    assert!(merged.visible && merged.list);
    assert_eq!(merged.prs, [3, 9]);
    assert_eq!(merged.active_pr, Some(3));
    // A hidden surface's branch still counts when nothing visible names one.
    assert_eq!(merged.branch.as_deref(), Some("old"));
    assert!(!merge_interests(&[&panel], false).unwrap().visible);
    assert!(merge_interests(&[], true).is_none());
}

#[test]
fn a_plan_syncs_changes_and_clears_dropped_repositories() {
    let a = interest("a", true);
    let b = interest("b", true);
    let sent = BTreeMap::from([("a".to_string(), a.clone()), ("b".to_string(), b.clone())]);
    let mut changed = a.clone();
    changed.list = true;
    let wanted = BTreeMap::from([
        ("a".to_string(), changed.clone()),
        ("c".to_string(), interest("c", true)),
    ]);
    let plan = plan(&wanted, &sent);
    assert_eq!(plan.clear, ["b"]);
    assert_eq!(plan.sync, [changed, interest("c", true)]);
    let none = super::plan(&sent, &sent);
    assert_eq!(none, Plan::default());
}

#[test]
fn an_older_snapshot_does_not_replace_a_newer_one() {
    assert!(accepts(None, 0));
    assert!(accepts(Some(3), 3));
    assert!(accepts(Some(3), 4));
    assert!(!accepts(Some(5), 4));
}
