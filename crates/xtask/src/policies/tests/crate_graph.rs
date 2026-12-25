use super::*;

fn graph(edges: &[(&str, &str)]) -> Graph {
    let mut graph = Graph::new();
    for (from, to) in edges {
        graph
            .entry((*from).to_owned())
            .or_default()
            .insert((*to).to_owned());
    }
    graph
}

#[test]
fn backend_crates_meet_only_in_the_server() {
    let good = graph(&[
        ("nerve-server", "nerve-core"),
        ("nerve-core", "nerve-storage"),
        ("nerve-tools", "nerve-net"),
    ]);
    assert!(violations(&good).is_empty());
    let bad = graph(&[
        ("nerve-core", "nerve-pi"),
        ("nerve-app", "nerve-core"),
        ("nerve-new", "nerve-compat"),
    ]);
    assert_eq!(violations(&bad).len(), 3);
}
