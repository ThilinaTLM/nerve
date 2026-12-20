use super::*;

fn file(name: &str) -> &'static str {
    resolve(&name.to_lowercase(), false, false)
}

#[test]
fn exact_names_beat_extensions_case_insensitively() {
    assert_eq!(file("PACKAGE.JSON"), "file-icons/nodejs.svg");
    assert_ne!(file("package.json"), file("other.json"));
}

#[test]
fn longest_extension_wins() {
    assert_eq!(file("types.D.TS"), lookup(FILE_EXTENSIONS, "d.ts").unwrap());
    assert_ne!(file("types.d.ts"), file("types.ts"));
    assert_eq!(file("main.ts"), "file-icons/typescript.svg");
}

#[test]
fn folders_use_names_then_fallbacks() {
    assert_eq!(resolve("src", true, false), "file-icons/folder-src.svg");
    assert_eq!(resolve("src", true, true), "file-icons/folder-src-open.svg");
    assert_eq!(resolve("zzz-unknown", true, false), FOLDER);
    assert_eq!(resolve("zzz-unknown", true, true), FOLDER_EXPANDED);
    assert_eq!(resolve("zzz-unknown", false, false), FILE);
}

#[test]
fn every_mapped_path_is_bundled() {
    for table in [
        FILE_NAMES,
        FILE_EXTENSIONS,
        FOLDER_NAMES,
        FOLDER_NAMES_EXPANDED,
    ] {
        for (_, path) in table {
            assert!(asset(path).is_some(), "{path} is not bundled");
        }
    }
    assert!(asset(FILE).is_some() && asset(FOLDER).is_some() && asset(FOLDER_EXPANDED).is_some());
}
