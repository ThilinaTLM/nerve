use super::*;
use nerve_client::contracts::UpgradeReportLoss;

fn item(kind: Kind, id: &str, reason: &str) -> UpgradeReportSetAside {
    UpgradeReportSetAside {
        kind,
        id: id.into(),
        title: None,
        reason: reason.into(),
        quarantine_path: format!("/q/{id}"),
    }
}

fn report(set_aside: Vec<UpgradeReportSetAside>, losses: &[(&str, u64)]) -> UpgradeReport {
    UpgradeReport {
        step: "0001-a".parse().unwrap(),
        description: String::new(),
        completed_at: String::new(),
        set_aside,
        losses: losses
            .iter()
            .map(|(reason, count)| UpgradeReportLoss {
                reason: reason.to_string(),
                count: *count,
            })
            .collect(),
    }
}

#[test]
fn the_headline_says_what_did_not_upgrade() {
    let both = report(
        vec![
            item(Kind::Conversation, "a", "bad"),
            item(Kind::Conversation, "b", "bad"),
            item(Kind::Configuration, "c", "bad"),
        ],
        &[],
    );
    assert_eq!(
        headline(&[both]).description,
        "2 conversations and 1 settings file couldn't be upgraded"
    );
    let lossy = [
        report(vec![], &[("x", 2)]),
        report(vec![], &[("x", 1), ("y", 4)]),
    ];
    assert_eq!(headline(&lossy).description, "7 items not fully upgraded");
    assert_eq!(losses(&lossy), [("x".into(), 3), ("y".into(), 4)]);
    let clean = headline(&[report(vec![], &[])]);
    assert_eq!((clean.title, clean.issues), ("Upgrade finished", false));
}

#[test]
fn items_with_the_same_failure_are_one_group() {
    let items = (0..20)
        .map(|i| {
            let id = i.to_string();
            let reason = format!("/home/test/config/{i}.json: Invalid JSON");
            item(Kind::Configuration, &id, &reason)
        })
        .chain([item(
            Kind::Conversation,
            "c",
            r"C:\Nerve\c.db: Invalid JSON",
        )])
        .collect();
    let groups = groups(&[report(items, &[])]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].reason, "Invalid JSON");
    assert_eq!(groups[0].examples, ["/q/0", "/q/1", "/q/2"]);
    assert_eq!(groups[0].label(), "20 settings files couldn't be upgraded");
    assert_eq!(groups[1].reason, "Invalid JSON");
}

#[test]
fn a_reason_keeps_slashes_inside_words() {
    let item = item(Kind::Configuration, "a", "expected read/write in (/a/b)");
    assert_eq!(reason(&item), "expected read/write in (");
}

#[test]
fn paths_are_relative_to_the_home_they_are_in() {
    assert_eq!(in_home("/h/quarantine/a", "/h"), "quarantine/a");
    assert_eq!(in_home("/h/quarantine/a", "/h/"), "quarantine/a");
    assert_eq!(in_home("/home2/a", "/home"), "/home2/a");
    assert_eq!(
        in_home(r"C:\Nerve\quarantine\a", "c:/nerve"),
        r"quarantine\a"
    );
}
