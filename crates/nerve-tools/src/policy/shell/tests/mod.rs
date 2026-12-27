use std::path::PathBuf;

use serde_json::Value;

use super::*;
use crate::compat_js::CompatBundle;

#[test]
fn assesses_the_command_corpus_as_the_typescript_code() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let host = PolicyHost::start(CompatBundle::load(&root.join("assets")).unwrap()).unwrap();
    let golden = std::fs::read_to_string(root.join("tests/golden/assessment.json")).unwrap();
    for (command, expected) in serde_json::from_str::<Vec<(String, Value)>>(&golden).unwrap() {
        let actual = serde_json::to_value(assess_shell_command(&host, &command)).unwrap();
        assert_eq!(actual, expected, "{command:?}");
    }
}
