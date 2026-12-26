use super::*;

#[test]
fn only_a_module_in_the_tests_folder_passes() {
    let good = "#[cfg(test)]\n#[path = \"tests/a.rs\"]\nmod tests;\n";
    assert!(violations("crates/x/src/a.rs", good).is_empty());
    for bad in [
        "#[cfg(test)]\nmod tests {\n}\n",
        "#[cfg(test)]\nmod tests;\n",
    ] {
        assert_eq!(violations("crates/x/src/a.rs", bad).len(), 1, "{bad}");
    }
}
