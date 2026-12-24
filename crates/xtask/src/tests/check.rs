use super::*;

#[test]
fn reports_backend_crates_in_the_browser_tree() {
    let tree = "nerve-web v1.0.0 (/repo)\nnerve-client v1.0.0\nrusqlite v0.44.0\n\
                nerve-storage v1.0.0\nnerve-storage v1.0.0 (*)\nserde v1.0.0\n";
    assert_eq!(backend_crates(tree), ["nerve-storage", "rusqlite"]);
}
