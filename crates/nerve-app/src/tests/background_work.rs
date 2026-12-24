use super::*;

#[test]
fn a_command_is_named_by_the_step_that_does_the_work() {
    for (command, summary) in [
        (
            "cd ~/Projects/kinema; sleep 15; gh pr checks 80 --watch",
            "gh pr checks 80 --watch",
        ),
        (
            "cd ~/a || exit 1\ncargo clippy --workspace",
            "cargo clippy --workspace",
        ),
        ("set -e\n# build\npnpm build && pnpm test", "pnpm build"),
        (
            "pnpm build:native > /tmp/r.txt 2>&1; echo ok",
            "pnpm build:native",
        ),
        ("make check 2>/dev/null", "make check"),
        // Separators in quotes, and pipes, belong to the step.
        (
            "rg 'a; b && c' src | head -5",
            "rg 'a; b && c' src | head -5",
        ),
        (r#"echo "a \"; b" c"#, r#"echo "a \"; b" c"#),
        ("test 3 > 2 and more", "test 3 > 2 and more"),
        ("  cd ~/only  ", "cd ~/only"),
        ("python -c '\nimport os\n'", "python -c ' import os '"),
        ("", ""),
    ] {
        assert_eq!(command_summary(command), summary, "{command}");
    }
}
