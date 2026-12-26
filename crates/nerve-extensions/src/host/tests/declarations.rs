use super::*;
use crate::host::builtins;

#[test]
fn every_declared_tool_reads_as_a_definition() {
    assert_eq!(quick_script_definition().unwrap().name, "quick_script");
    let all = builtins().unwrap();
    let names: Vec<String> = all
        .iter()
        .flat_map(|e| e.tools.iter().map(|t| tool_definition(e, t).unwrap().name))
        .collect();
    assert_eq!(names, ["web_search", "explain_image"]);
}
