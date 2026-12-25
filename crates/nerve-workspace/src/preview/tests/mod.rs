use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::fake_projects::FakeProjects;

const ORIGIN: &str = "http://localhost:43967";

struct Fixture {
    root: tempfile::TempDir,
    projects: Arc<FakeProjects>,
    previews: HtmlPreviews,
}

fn fixture() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("pages")).unwrap();
    std::fs::write(root.path().join("pages/demo.htm"), "saved").unwrap();
    std::fs::write(root.path().join("shared.css"), "body { color: red }").unwrap();
    let projects = FakeProjects::new(&[("p", root.path())]);
    let previews = HtmlPreviews::new(projects.clone());
    Fixture {
        root,
        projects,
        previews,
    }
}

fn input(change: Value) -> Value {
    let mut input = json!({ "projectId": "p", "path": "pages/demo.htm", "text": "<h1>Draft</h1>" });
    for (key, value) in change.as_object().unwrap() {
        input[key] = value.clone();
    }
    input
}

fn create(previews: &HtmlPreviews, change: Value) -> Result<String, ServiceError> {
    let created = previews.create(&input(change), ORIGIN)?;
    let created = serde_json::to_value(created).unwrap();
    Ok(created["id"].as_str().unwrap().to_owned())
}

fn header<'a>(resource: &'a PreviewResource, name: &str) -> &'a str {
    resource
        .headers
        .iter()
        .find(|(held, _)| *held == name)
        .map_or("", |(_, value)| value)
}

fn directive<'a>(policy: &'a str, name: &str) -> &'a str {
    policy
        .split("; ")
        .find(|part| part.starts_with(name))
        .unwrap_or_default()
}

#[test]
fn documents_are_bootstrapped_stripped_and_sandboxed_by_category() {
    let fixture = fixture();
    let text = r#"<base href="https://evil.test"><meta HTTP-EQUIV="Refresh" content="0;url=https://evil.test"><script>authored()</script><a href="https://evil.test" ping="https://evil.test">link</a><template><base href="https://evil.test"><area href="x"></template>"#;
    let approvals = json!([{ "origin": "https://cdn.test", "category": "style" }]);
    let id = create(
        &fixture.previews,
        json!({ "text": text, "approvals": approvals }),
    )
    .unwrap();
    let response = fixture.previews.resource(&id, None, ORIGIN, false).unwrap();
    let html = String::from_utf8(response.body.clone()).unwrap();
    assert!(html.contains(&format!(
        r#"<head><base href="/html-preview/{id}/assets/pages/">"#
    )));
    assert!(html.find("securitypolicyviolation").unwrap() < html.find("authored()").unwrap());
    assert!(html.contains("nerve:html-preview-resource"));
    for gone in ["evil.test", "http-equiv", "ping="] {
        assert!(!html.contains(gone), "{gone}");
    }
    let policy = header(&response, "content-security-policy");
    assert!(policy.contains("sandbox allow-scripts"));
    assert!(!policy.contains("allow-same-origin") && !policy.contains("frame-ancestors"));
    assert!(policy.contains("connect-src 'none'"));
    assert!(policy.contains("img-src data: blob:"));
    assert!(policy.contains("font-src data: blob:"));
    assert!(directive(policy, "style-src").contains("https://cdn.test"));
    assert!(!directive(policy, "script-src").contains("cdn.test"));
}

#[test]
fn assets_have_their_type_and_stay_inside_their_bounds() {
    let fixture = fixture();
    let id = create(&fixture.previews, json!({})).unwrap();
    let asset = |path: &str, head| fixture.previews.resource(&id, Some(path), ORIGIN, head);
    let css = asset("pages/../shared.css", false).unwrap();
    assert_eq!(css.body, b"body { color: red }");
    assert_eq!(header(&css, "content-type"), "text/css");
    assert_eq!(header(&css, "access-control-allow-origin"), "*");
    assert_eq!(header(&css, "cache-control"), "no-store");
    assert_eq!(header(&css, "x-content-type-options"), "nosniff");
    assert!(asset("shared.css", true).unwrap().body.is_empty());
    for path in [
        "../shared.css",
        "%2e%2e/shared.css",
        "%2fetc/passwd.css",
        "C:/secret.css",
        "C:secret.css",
        "%00.css",
        "%ZZ.css",
        "pages/demo.htm",
        "secret.json",
        "dir",
        "a%5cb.css",
    ] {
        assert!(asset(path, false).is_err(), "{path}");
    }
    let root = fixture.root.path();
    std::fs::write(
        root.join("image.svg"),
        "<svg><script>alert(1)</script></svg>",
    )
    .unwrap();
    let svg = asset("image.svg", false).unwrap();
    assert_eq!(header(&svg, "content-type"), "image/svg+xml");
    assert!(header(&svg, "content-security-policy").starts_with("default-src 'none'; sandbox"));
    let large = std::fs::File::create(root.join("large.js")).unwrap();
    large.set_len(10 * 1024 * 1024 + 1).unwrap();
    assert!(asset("large.js", false).is_err());
    std::fs::create_dir(root.join("directory.css")).unwrap();
    assert!(asset("directory.css", false).is_err());
}

#[cfg(unix)]
#[test]
fn links_out_and_wrong_inputs_are_refused() {
    use std::os::unix::fs::symlink;
    let fixture = fixture();
    let root = fixture.root.path();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.css"), "secret").unwrap();
    std::fs::write(outside.path().join("secret.html"), "secret").unwrap();
    symlink(outside.path(), root.join("escape")).unwrap();
    std::fs::write(root.join(".env"), "SECRET=hidden").unwrap();
    symlink(root.join(".env"), root.join("alias.js")).unwrap();
    symlink(root.join("shared.css"), root.join("style.js")).unwrap();
    let id = create(&fixture.previews, json!({})).unwrap();
    for path in ["escape/secret.css", "alias.js", "style.js"] {
        let found = fixture.previews.resource(&id, Some(path), ORIGIN, false);
        assert!(found.is_err(), "{path}");
    }
    for path in ["escape/secret.html", "/tmp/test.html", "shared.css"] {
        assert!(
            create(&fixture.previews, json!({ "path": path })).is_err(),
            "{path}"
        );
    }
    for origin in [
        ORIGIN,
        "https://cdn.test/path",
        "https://user@cdn.test",
        "data:text/html,x",
    ] {
        let approvals = json!([{ "origin": origin, "category": "script" }]);
        assert!(
            create(&fixture.previews, json!({ "approvals": approvals })).is_err(),
            "{origin}"
        );
    }
    let approvals = json!([{ "origin": "https://cdn.test", "category": "connect" }]);
    assert!(create(&fixture.previews, json!({ "approvals": approvals })).is_err());
    assert!(create(&fixture.previews, json!({ "text": "😀".repeat(300_000) })).is_err());
}

fn idle_for(previews: &HtmlPreviews, id: &str, idle: std::time::Duration) {
    let mut sessions = previews.sessions();
    sessions.get_mut(id).unwrap().accessed = Instant::now().checked_sub(idle).unwrap();
}

#[test]
fn sessions_expire_are_revoked_bounded_and_end_with_their_directory() {
    let fixture = fixture();
    let previews = &fixture.previews;
    let get = |id: &str| previews.resource(id, None, ORIGIN, false);
    let minutes = |minutes: u64| std::time::Duration::from_secs(minutes * 60);
    let id = create(previews, json!({})).unwrap();
    idle_for(previews, &id, minutes(14));
    get(&id).unwrap();
    idle_for(previews, &id, minutes(15));
    assert!(get(&id).is_err());

    let revoked = create(previews, json!({})).unwrap();
    previews.revoke(&revoked);
    assert!(get(&revoked).is_err());

    let held: Vec<String> = (0..MAX_SESSIONS)
        .map(|_| create(previews, json!({})).unwrap())
        .collect();
    assert_eq!(
        create(previews, json!({})).unwrap_err().code,
        "PREVIEW_LIMIT"
    );
    previews.revoke(&held[0]);
    let moved = create(previews, json!({})).unwrap();
    let pages: &Path = &fixture.root.path().join("pages");
    fixture.projects.move_to("p", pages);
    assert!(get(&moved).is_err());
}
