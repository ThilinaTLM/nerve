use super::*;

#[test]
fn titles_name_the_diagram_kind() {
    assert_eq!(title("flowchart TD\n  A --> B"), "Flowchart");
    assert_eq!(
        title("%% note\nsequenceDiagram\n  A->>B: hi"),
        "Sequence diagram"
    );
    assert_eq!(
        title("---\ntitle: Boot\n---\nstateDiagram-v2\n  [*] --> A"),
        "State diagram"
    );
    assert_eq!(title("something else"), "Diagram");
}
