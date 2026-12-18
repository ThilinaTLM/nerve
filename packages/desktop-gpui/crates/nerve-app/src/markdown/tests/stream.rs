//! Cases from `streaming-markdown.test.ts`.

use super::*;

fn parts(source: &str) -> (&str, &str) {
    source.split_at(split(source))
}

#[test]
fn keeps_the_unresolved_paragraph_in_the_tail() {
    assert_eq!(
        parts("First **done**\n\nPartial *"),
        ("First **done**\n\n", "Partial *")
    );
}

#[test]
fn does_not_split_at_blank_lines_inside_fences() {
    for marker in ["```", "~~~"] {
        let source = format!("Before\n\n{marker}ts\nline\n\nmore");
        let (prefix, tail) = parts(&source);
        assert_eq!(prefix, "Before\n\n");
        assert_eq!(tail, format!("{marker}ts\nline\n\nmore"));
    }
}

#[test]
fn advances_again_after_a_fence_closes_and_a_blank_line_arrives() {
    assert_eq!(
        parts("```ts\nconst x = 1\n```\n\nNext"),
        ("```ts\nconst x = 1\n```\n\n", "Next")
    );
}

#[test]
fn moves_a_completed_fence_into_the_prefix() {
    let diagram = "```mermaid\nflowchart TD\n  A --> B\n```\n\n";
    let source = format!("{diagram}Still streaming");
    assert_eq!(parts(&source), (diagram, "Still streaming"));
}

#[test]
fn a_shorter_or_different_marker_does_not_close_a_fence() {
    let source = "````\n```\n\n~~~\n\nstill inside";
    assert_eq!(split(source), 0);
}

#[test]
fn resuming_from_a_boundary_finds_the_same_boundaries() {
    let source = "a\n\nb\n\n```\nx\n\ny\n```\n\nc";
    let all = boundaries_from(source, 0);
    let first = all[0];
    assert_eq!(boundaries_from(source, first), all[1..].to_vec());
}
