use super::*;

fn labels(path: &str, home: Option<&str>) -> Vec<(String, String)> {
    crumbs(path, home)
        .into_iter()
        .map(|crumb| (crumb.label, crumb.path))
        .collect()
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter()
        .map(|(label, path)| (label.to_string(), path.to_string()))
        .collect()
}

#[test]
fn crumbs_lead_to_every_folder_on_the_way() {
    let home = Some("/home/me");
    let work = [("Home", "/home/me"), ("work", "/home/me/work")];
    assert_eq!(labels("/home/me/work", home), pairs(&work));
    let sibling = [("/", "/"), ("home", "/home"), ("melissa", "/home/melissa")];
    assert_eq!(labels("/home/melissa", home), pairs(&sibling));
    assert_eq!(labels("/", home), pairs(&[("/", "/")]));
    // Known before the home folder is.
    assert_eq!(labels("/srv", None), pairs(&[("/", "/"), ("srv", "/srv")]));
    let drive = [("C:", "C:\\"), ("a", "C:\\a"), ("b", "C:\\a\\b")];
    assert_eq!(labels("C:\\a\\b", None), pairs(&drive));
    let share = [
        ("\\\\nas\\media", "\\\\nas\\media"),
        ("a", "\\\\nas\\media\\a"),
    ];
    assert_eq!(labels("\\\\nas\\media\\a", None), pairs(&share));
}

#[test]
fn parents_end_at_the_root() {
    assert_eq!(parent("/a/b/").as_deref(), Some("/a"));
    assert_eq!(parent("/a").as_deref(), Some("/"));
    assert_eq!(parent("/"), None);
    assert_eq!(parent("C:\\a").as_deref(), Some("C:\\"));
    assert_eq!(parent("C:\\"), None);
}

#[test]
fn typed_text_is_a_path_only_when_it_looks_like_one() {
    let typed = |text| typed_path(text, Some("/home/me"));
    // The server would look for a folder called `~`.
    assert_eq!(typed("~/x").as_deref(), Some("/home/me/x"));
    assert_eq!(typed(" ~ ").as_deref(), Some("/home/me"));
    assert_eq!(typed("/srv").as_deref(), Some("/srv"));
    assert_eq!(typed("C:").as_deref(), Some("C:\\"));
    assert_eq!(typed("~backup"), None);
    assert_eq!(typed("work"), None);
    assert_eq!(typed("a/b"), None);
    assert_eq!(typed(""), None);
}
