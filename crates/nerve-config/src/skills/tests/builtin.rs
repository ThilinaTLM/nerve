use std::path::PathBuf;

use super::*;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/skills")
}

#[test]
fn shipped_catalog_is_valid_and_resolves_placeholders() {
    let root = assets();
    let skills = load_builtin_skills(&root).unwrap();
    assert_eq!(skills.len(), BUILTIN_SKILL_NAMES.len());

    let text = resolve_skill_placeholders(
        &root,
        "read {{skill:configure-nerve}}, {{skill:unknown}} and {{skill:../x}}",
    );
    let path = root.join("configure-nerve").join("SKILL.md");
    assert_eq!(
        text,
        format!(
            "read {}, {{{{skill:unknown}}}} and {{{{skill:../x}}}}",
            path.display()
        )
    );
}
