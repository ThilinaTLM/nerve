//! The reference's production admission cases that are the policy adapter's own: the risk and
//! explanation of a supervision, a script's operation, and the operations a script was found to
//! call.

use super::*;
use std::path::Path;

use nerve_config::ports::PolicyRoots;
use nerve_tools::compat_js::CompatBundle;

fn engine() -> ToolsPolicy {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nerve-tools/assets");
    let catalog = Catalog::new().unwrap();
    catalog
        .register(nerve_extensions::host::quick_script_definition().unwrap())
        .unwrap();
    ToolsPolicy {
        catalog: Arc::new(catalog),
        host: PolicyHost::start(CompatBundle::load(&assets).unwrap()).unwrap(),
    }
}

fn decide(
    tool_name: &str,
    args: Value,
    nested_operation: bool,
    script: Option<&ScriptScan>,
) -> Value {
    let engine = engine();
    let rule_sets = engine.built_in_rule_sets();
    let selected = rule_sets.iter().find(|set| set.id == "supervised").unwrap();
    let composed = engine
        .compose(PolicyLayers {
            selected,
            user: None,
            project: None,
            conversation: None,
        })
        .unwrap();
    let roots = PolicyRoots {
        project: "/p".into(),
        nerve_home: "/home/.nerve".into(),
        nerve_data: "/home/.nerve/data".into(),
        plans: "/home/.nerve/plans".into(),
    };
    let supervision = composed
        .decide(PolicyCall {
            tool_name,
            args: &args,
            nested_operation,
            roots: &roots,
            cwd: "/p",
            project_id: "p",
            conversation_id: "c",
            project_dir: Path::new("/p"),
            script,
        })
        .unwrap();
    serde_json::to_value(supervision).unwrap()
}

#[test]
fn supervision_keeps_the_argument_sensitive_risk_and_the_explanation() {
    for (command, risk) in [("pwd", "read"), ("rm -rf ./build", "destructive")] {
        let supervision = decide("bash", json!({ "command": command }), false, None);
        assert_eq!(supervision["effectiveRisk"], risk, "{command}");
        assert!(supervision["reason"].is_string(), "{command}");
        assert!(supervision["matchedRule"].is_object(), "{command}");
    }
}

#[test]
fn a_nested_operation_is_judged_by_its_own_risk() {
    let args = json!({
        "operation": "jira.issues.create",
        "targets": ["jira:project/APP"],
        "risk": "external_write",
    });
    let supervision = decide("quick_script", args, true, None);
    assert_eq!(supervision["effectiveRisk"], "external_write");
    assert_eq!(supervision["decision"], "approval");
}

#[test]
fn the_calls_a_script_was_found_to_make_are_summarized() {
    let call = |targets: Option<Vec<String>>| ScriptCall {
        operation: "jira.issues.create".into(),
        risk: json!("external_write"),
        targets,
        extension_id: Some("jira".into()),
    };
    let scan = ScriptScan {
        risk: ToolRisk::ExternalWrite,
        admissible: false,
        operations: vec!["jira.issues.create ×2".into()],
        calls: vec![call(Some(vec!["jira:project/APP".into()])), call(None)],
    };
    let supervision = decide("quick_script", json!({ "code": "" }), false, Some(&scan));
    assert_eq!(supervision["effectiveRisk"], "external_write");
    assert_eq!(
        supervision["operations"],
        json!([{
            "operation": "jira.issues.create",
            "targets": ["jira:project/APP"],
            "targetsKnown": false,
            "count": 2,
        }])
    );
}
