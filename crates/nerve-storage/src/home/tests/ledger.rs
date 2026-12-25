use serde_json::json;

use super::*;

fn manifest(entries: &[(&str, &str)]) -> Manifest {
    let migrations: Vec<_> = entries
        .iter()
        .map(|(id, checksum)| json!({"id": id, "checksum": checksum, "appliedAt": "2026-01-01T00:00:00.000Z"}))
        .collect();
    Manifest::parse(&json!({"format": "nerve-home", "version": 2, "homeClass": "standard", "migrations": migrations}))
        .unwrap()
}

fn pending(manifest: &Manifest) -> Result<Vec<&'static str>, String> {
    plan(manifest, released_steps())
        .map(|steps| steps.iter().map(|step| step.step.id.as_str()).collect())
        .map_err(|error| error.to_string())
}

#[test]
fn the_bundle_holds_the_eight_released_steps() {
    let ids: Vec<&str> = released_steps().iter().map(|s| &s.step.id[..4]).collect();
    assert_eq!(
        ids,
        [
            "0001", "0002", "0003", "0004", "0005", "0006", "0007", "0008"
        ]
    );
}

#[test]
fn old_checksums_are_known_and_the_rest_is_pending() {
    let first = &released_steps()[0];
    let old = manifest(&[(&first.step.id, &first.previous_checksums[0])]);
    assert_eq!(pending(&old).unwrap().len(), 7);
    let all: Vec<(&str, &str)> = released_steps()
        .iter()
        .map(|s| (s.step.id.as_str(), s.checksum.as_str()))
        .collect();
    assert!(pending(&manifest(&all)).unwrap().is_empty());
}

#[test]
fn unknown_steps_and_changed_released_steps_refuse_the_home() {
    let zero = "0".repeat(64);
    let first = released_steps()[0].step.id.as_str();
    assert_eq!(
        pending(&manifest(&[("0009-later", &zero)])).unwrap_err(),
        "[NERVE_HOME_ADMISSION:ledger_unexpected] Unknown or out-of-order migration ledger ID: 0009-later"
    );
    assert_eq!(
        pending(&manifest(&[(first, &zero)])).unwrap_err(),
        format!(
            "[NERVE_HOME_ADMISSION:ledger_unexpected] Released migration checksum mismatch: {first}"
        )
    );
}

#[test]
fn an_entry_beyond_the_known_steps_refuses_the_home() {
    let zero = "0".repeat(64);
    let error = plan(&manifest(&[("unknown", &zero)]), &[]).unwrap_err();
    assert!(error.to_string().contains("ledger_unexpected"), "{error}");
}

/// Drafts exist only between releases; the planner still follows their rules.
#[test]
fn only_drafts_that_opt_in_run_again_when_they_changed() {
    let step = |rerun: bool| -> ReleasedStep {
        serde_json::from_value(json!({
            "step": {"id": "0001-draft"},
            "checksum": "a".repeat(64),
            "stage": "draft",
            "rerunOnChange": rerun,
        }))
        .unwrap()
    };
    let changed = manifest(&[("0001-draft", &"f".repeat(64))]);
    assert!(plan(&changed, &[step(false)]).unwrap().is_empty());
    assert_eq!(plan(&changed, &[step(true)]).unwrap().len(), 1);
    let same = manifest(&[("0001-draft", &"a".repeat(64))]);
    assert!(plan(&same, &[step(true)]).unwrap().is_empty());
}
