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

#[test]
fn built_in_descriptions_and_paths_keep_their_shape() {
    let root = assets();
    let skills = load_builtin_skills(&root).unwrap();
    for skill in &skills {
        assert!(skill.description.starts_with("Use when "), "{}", skill.name);
    }
    let docs = skills
        .iter()
        .find(|s| s.name == "engineering-docs")
        .unwrap();
    assert!(docs.description.len() < 200);
    for file in [
        "reference/agent-files.md",
        "reference/architecture.md",
        "reference/proposals.md",
        "scripts/doccheck.mjs",
    ] {
        assert!(root.join("engineering-docs").join(file).exists(), "{file}");
    }
    for name in [
        "unknown",
        "planning",
        "team-lead",
        "../configure-nerve",
        "/tmp/configure-nerve",
        "jira",
        "confluence",
    ] {
        let text = format!("{{{{skill:{name}}}}}");
        assert_eq!(resolve_skill_placeholders(&root, &text), text);
    }
}

#[test]
fn the_extension_reference_states_the_limits_and_runtime_api() {
    let dir = assets().join("configure-nerve/reference/extensions");
    let manifest = std::fs::read_to_string(dir.join("manifest.md")).unwrap();
    // `agentTextLimits` of the extension contracts.
    for limit in ["200", "300", "160", "24,000", "800", "600"] {
        assert!(manifest.contains(limit), "manifest.md lacks {limit}");
    }
    let guide = std::fs::read_to_string(dir.join("build.md")).unwrap();
    assert!(guide.contains("extensions.reload("));
    assert!(guide.contains("extensions.status("));
}

/// `` `../<skill>/<file>` `` links of one text.
fn sibling_links(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.split("`../").skip(1).filter_map(|rest| {
        let (link, _) = rest.split_once('`')?;
        let plain = |c: char| c.is_ascii_alphanumeric() || "_./-".contains(c);
        link.chars().all(plain).then_some(link)?.split_once('/')
    })
}

fn markdown_files(dir: &std::path::Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            markdown_files(&path, found);
        } else if path.extension().is_some_and(|e| e == "md") {
            found.push(path);
        }
    }
}

#[test]
fn built_in_skills_link_only_to_files_of_other_built_in_skills() {
    let root = assets();
    let mut checked = 0;
    for skill in BUILTIN_SKILL_NAMES {
        let mut files = Vec::new();
        markdown_files(&root.join(skill), &mut files);
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for (target, path) in sibling_links(&text) {
                assert!(BUILTIN_SKILL_NAMES.contains(&target), "{file:?}: {target}");
                assert_ne!(target, skill, "{file:?} links to its own skill");
                assert!(
                    root.join(target).join(path).exists(),
                    "{file:?}: ../{target}/{path}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked >= 5, "only {checked} links found");
}
