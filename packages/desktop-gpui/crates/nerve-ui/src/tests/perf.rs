use super::*;

#[test]
fn short_type_name_drops_module_paths_inside_generics() {
    assert_eq!(
        short_type_name("nerve_ui::components::picker::Picker<nerve_app::git::BranchDelegate>"),
        "Picker<BranchDelegate>"
    );
    assert_eq!(short_type_name("Workspace"), "Workspace");
}

#[test]
fn short_path_keeps_the_crate() {
    assert_eq!(
        short_path("crates/nerve-app/src/store.rs"),
        "nerve-app/src/store.rs"
    );
    assert_eq!(
        short_path(
            "/home/u/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.3.0/src/window.rs"
        ),
        "gpui-0.3.0/src/window.rs"
    );
}
