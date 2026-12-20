use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nerve-import-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Plans with the sources' own names, as for an empty destination.
fn plan_all(sources: &[PathBuf]) -> Result<Vec<Planned>, String> {
    let names = unique_names(sources, &HashSet::new())?;
    plan(sources, &names)
}

fn taken(names: &[&str]) -> HashSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn colliding_names_become_copies_like_in_tree_paste() {
    let root = temp("names");
    fs::create_dir_all(root.join("dir")).unwrap();
    fs::write(root.join("a.txt"), "a").unwrap();
    let sources = [root.join("a.txt"), root.join("dir")];
    let names = unique_names(&sources, &taken(&["a.txt", "a copy.txt", "dir"])).unwrap();
    assert_eq!(names, ["a copy 2.txt", "dir copy"]);
    let planned = plan(&sources, &names).unwrap();
    assert_eq!(planned[0].name, "a copy 2.txt");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn free_names_are_kept_and_sources_do_not_collide_with_each_other() {
    let root = temp("self-names");
    fs::create_dir_all(root.join("x")).unwrap();
    fs::create_dir_all(root.join("y")).unwrap();
    fs::write(root.join("x/a.txt"), "1").unwrap();
    fs::write(root.join("y/a.txt"), "2").unwrap();
    let sources = [root.join("x/a.txt"), root.join("y/a.txt")];
    let names = unique_names(&sources, &taken(&["other.txt"])).unwrap();
    assert_eq!(names, ["a.txt", "a copy.txt"]);
    let planned = plan(&sources, &names).unwrap();
    assert_eq!(planned[1].name, "a copy.txt");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn renamed_folders_keep_their_inner_structure() {
    let root = temp("renamed-dir");
    fs::create_dir_all(root.join("dir/sub")).unwrap();
    fs::write(root.join("dir/sub/b.txt"), "b").unwrap();
    let sources = [root.join("dir")];
    let names = unique_names(&sources, &taken(&["dir"])).unwrap();
    let planned = plan(&sources, &names).unwrap();
    assert_eq!(planned[0].name, "dir copy/sub/b.txt");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn plans_files_and_folders_with_their_structure() {
    let root = temp("plan");
    fs::create_dir_all(root.join("dir/sub")).unwrap();
    fs::create_dir_all(root.join("dir/empty")).unwrap();
    fs::write(root.join("a.txt"), "a").unwrap();
    fs::write(root.join("dir/sub/b.txt"), "b").unwrap();
    fs::write(root.join("dir/c.txt"), "c").unwrap();

    let planned = plan_all(&[root.join("a.txt"), root.join("dir")]).unwrap();
    let names: Vec<&str> = planned.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["a.txt", "dir/c.txt", "dir/sub/b.txt"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn symlinks_in_folders_are_skipped() {
    #[cfg(unix)]
    {
        let root = temp("links");
        fs::create_dir_all(root.join("dir")).unwrap();
        fs::write(root.join("outside.txt"), "x").unwrap();
        fs::write(root.join("dir/in.txt"), "x").unwrap();
        std::os::unix::fs::symlink(root.join("outside.txt"), root.join("dir/link.txt")).unwrap();
        let planned = plan_all(&[root.join("dir")]).unwrap();
        assert_eq!(planned.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}

#[test]
fn rejects_too_many_files() {
    let root = temp("many");
    for i in 0..=PROJECT_UPLOAD_MAX_FILES {
        fs::write(root.join(format!("f{i}.txt")), "x").unwrap();
    }
    let error = plan_all(std::slice::from_ref(&root)).unwrap_err();
    assert!(error.contains("500 files"), "{error}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_an_oversized_file_by_name() {
    let root = temp("big");
    let path = root.join("big.bin");
    let file = fs::File::create(&path).unwrap();
    file.set_len(PROJECT_UPLOAD_MAX_FILE_BYTES + 1).unwrap();
    let error = plan_all(&[path]).unwrap_err();
    assert!(
        error.contains("big.bin") && error.contains("50 MiB"),
        "{error}"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_more_than_the_total_limit() {
    let root = temp("total");
    for i in 0..3 {
        let file = fs::File::create(root.join(format!("f{i}.bin"))).unwrap();
        file.set_len(PROJECT_UPLOAD_MAX_FILE_BYTES).unwrap();
    }
    let error = plan_all(std::slice::from_ref(&root)).unwrap_err();
    assert!(error.contains("128 MiB"), "{error}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn empty_folders_have_nothing_to_upload() {
    let root = temp("empty");
    assert!(plan_all(std::slice::from_ref(&root)).is_err());
    let _ = fs::remove_dir_all(&root);
}
