use std::fs;

use super::*;

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn discovers_skills_and_honours_ignore_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "b/SKILL.md", "---\ndescription: Second\n---\nbody\n");
    write(
        root,
        "b/nested/SKILL.md",
        "---\ndescription: not seen\n---\n",
    );
    write(
        root,
        "A/SKILL.md",
        "---\r\nname: a\r\ndescription: |\r\n  First\r\ndisable-model-invocation: true\r\n---\r\n",
    );
    write(root, "root.md", "---\ndescription: Root file\n---\n");
    write(root, "group/x/SKILL.md", "---\ndescription: ignored\n---\n");
    write(root, "group/y/SKILL.md", "---\nname: y\n---\n");
    write(
        root,
        "node_modules/z/SKILL.md",
        "---\ndescription: z\n---\n",
    );
    write(root, "group/.gitignore", "# comment\nX/\n");
    write(root, "bad/SKILL.md", "---\ndescription: [\n---\n");
    let loaded = load_skills(&[root.to_path_buf(), root.join("missing")]);
    let names: Vec<&str> = loaded.skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["a", "b", root.file_name().unwrap().to_str().unwrap()]
    );
    assert!(loaded.skills[0].disable_model_invocation);
    assert_eq!(loaded.skills[0].description, "First\n");
    assert_eq!(loaded.skills[1].content, "body");
    let errors: Vec<&str> = loaded
        .diagnostics
        .iter()
        .filter(|d| d.level == Level::Error)
        .map(|d| d.code)
        .collect();
    assert_eq!(errors, ["parse-failed", "invalid-metadata"]);
}

#[test]
fn duplicate_frontmatter_keys_are_an_error() {
    assert!(parse_frontmatter("---\nname: a\nname: b\n---\n").is_err());
    assert_eq!(parse_frontmatter("no block").unwrap().1, "no block");
}

#[test]
fn a_skill_that_does_not_load_is_an_error_and_a_broken_rule_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "no-description/SKILL.md",
        "---\nname: no-description\n---\nBody\n",
    );
    write(
        root,
        "renamed/SKILL.md",
        "---\nname: other-name\ndescription: Loads under another name.\n---\nBody\n",
    );
    let loaded = load_skills(&[root.to_path_buf()]);
    let names: Vec<&str> = loaded.skills.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["other-name"]);
    let diagnostics: Vec<(Level, &str, PathBuf)> = loaded
        .diagnostics
        .iter()
        .map(|d| (d.level, d.code, d.path.clone()))
        .collect();
    assert_eq!(
        diagnostics,
        [
            (
                Level::Error,
                "invalid-metadata",
                root.join("no-description/SKILL.md")
            ),
            (
                Level::Warning,
                "invalid-metadata",
                root.join("renamed/SKILL.md")
            ),
        ]
    );
}

#[test]
fn frontmatter_is_read_with_normalized_line_endings() {
    let (frontmatter, body) =
        parse_frontmatter("---\r\nname: example\r\n---\r\n\r\nPrompt body\r\n").unwrap();
    assert_eq!(frontmatter.name.as_deref(), Some("example"));
    assert_eq!(body, "Prompt body");
    for (text, normalized) in [
        ("plain\rtext", "plain\ntext"),
        ("---\nname: example\nbody", "---\nname: example\nbody"),
    ] {
        let (frontmatter, body) = parse_frontmatter(text).unwrap();
        assert_eq!(frontmatter, Frontmatter::default());
        assert_eq!(body, normalized);
    }
    assert!(parse_frontmatter("---\nname: [\n---\nbody").is_err());
}
