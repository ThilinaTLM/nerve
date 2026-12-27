use std::path::PathBuf;

use serde_json::Value;

use super::*;
use crate::compat_js::CompatBundle;

fn golden() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/catalog.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn host() -> PolicyHost {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    PolicyHost::start(CompatBundle::load(&assets).unwrap()).unwrap()
}

#[test]
fn describes_the_built_in_tools_as_the_typescript_catalog() {
    let descriptors = Catalog::new().unwrap().descriptors();
    let actual = serde_json::to_value(descriptors).unwrap();
    assert_eq!(actual, golden()["descriptors"]);
}

#[test]
fn explains_invalid_arguments_as_the_typescript_catalog() {
    let (catalog, host) = (Catalog::new().unwrap(), host());
    for case in golden()["errors"].as_array().unwrap() {
        let definition = catalog.require(case[0].as_str().unwrap(), None).unwrap();
        let args = normalize_arguments(&definition, case[1].clone());
        assert_eq!(args, case[2], "{} {}", definition.name, case[1]);
        let errors = argument_errors(&host, &definition, &args).unwrap();
        assert_eq!(
            errors.as_deref(),
            case[3].as_str(),
            "{} {}",
            definition.name,
            case[1]
        );
    }
}

#[test]
fn builds_the_bash_definition_for_the_settings() {
    let bash = Catalog::new().unwrap().require("bash", None).unwrap();
    for case in golden()["bash"].as_array().unwrap() {
        let number = |key: &str| case[key].as_u64().unwrap();
        let built = bash
            .with_bash_settings(
                case["enabled"].as_bool().unwrap(),
                number("afterMs"),
                number("maxTimeoutMs"),
            )
            .unwrap();
        assert_eq!(built.description, case["description"].as_str().unwrap());
        assert_eq!(built.parameters.get(), case["parameters"].as_str().unwrap());
    }
}

#[test]
fn a_projects_extension_tools_shadow_nothing_outside_it() {
    let catalog = Catalog::new().unwrap();
    let mut tool = (*catalog.require("read", None).unwrap()).clone();
    tool.name = "jira_search".to_owned();
    catalog.set_scoped("/work/a/", vec![tool.clone()]);
    assert!(catalog.definition("jira_search", Some("/work/a")).is_some());
    assert!(catalog.definition("jira_search", Some("/work/b")).is_none());
    assert!(catalog.definition("jira_search", None).is_none());
    assert!(catalog.definition("read", Some("/work/a")).is_some());
    catalog.set_scoped("/work/a", Vec::new());
    assert!(catalog.definition("jira_search", Some("/work/a")).is_none());

    tool.name = "read".to_owned();
    assert_eq!(catalog.register(tool.clone()), Ok(()));
    tool.label = "Other".to_owned();
    assert_eq!(
        catalog.register(tool),
        Err(CatalogError::Duplicate("read".to_owned()))
    );
}
