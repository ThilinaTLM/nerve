use super::*;
use crate::mcp::names::ServerNames;
use nerve_config::ports::{McpNames, ProjectLookup, ProjectRef};
use std::path::Path;
use std::sync::Mutex;

/// Trusts the digests it holds.
#[derive(Default)]
struct Trusted(Mutex<Vec<String>>);

impl TrustStore for Trusted {
    fn state(&self, _: &str, _: Option<&str>, _: &str, digest: &str) -> TrustState {
        if self.0.lock().unwrap().iter().any(|d| d == digest) {
            TrustState::Trusted
        } else {
            TrustState::NeedsReview
        }
    }
}

struct Projects(ProjectRef);

impl ProjectLookup for Projects {
    fn project(&self, id: &str) -> Option<ProjectRef> {
        (id == self.0.id).then(|| self.0.clone())
    }
    fn projects(&self) -> Vec<ProjectRef> {
        vec![self.0.clone()]
    }
    fn generation(&self) -> u64 {
        0
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[tokio::test]
async fn a_project_entry_replaces_the_users_only_once_approved() {
    let root = tempfile::tempdir().unwrap();
    let (home, dir) = (root.path().join("home"), root.path().join("work"));
    write(
        &config::user_path(&home),
        r#"{"mcpServers":{"a":{"command":"u"}}}"#,
    );
    write(
        &config::project_path(&dir),
        r#"{"mcpServers":{"a":{"command":"p"},"b":{"command":"q","enabled":false}}}"#,
    );
    let trust = Arc::new(Trusted::default());
    let catalog = Catalog {
        home,
        trust: trust.clone(),
    };
    let project = Project {
        id: "p1".into(),
        directory: dir.clone(),
    };
    let view = catalog.load(Some(&project)).await;
    assert_eq!(view.active[0].scope, Scope::User);
    assert_eq!(view.waiting.len(), 1);
    let none = Enablement::default();
    assert_eq!(block(&view.active[1], &none), Some(Block::Disabled));
    assert_eq!(
        block_message(&view.active[1], Block::Disabled, &none, Audience::Agent),
        r#"Turned off by "enabled": false in the entry. The user turns it on in Settings → MCP servers, project column."#
    );

    let names = ServerNames::new(
        catalog.clone(),
        Arc::new(Projects(ProjectRef {
            id: "p1".into(),
            directory: dir.to_string_lossy().into_owned(),
        })),
    );
    names
        .refresh(&ProjectRef {
            id: "p1".into(),
            directory: dir.to_string_lossy().into_owned(),
        })
        .await
        .unwrap();
    assert_eq!(names.names("p1"), ["a", "b"]);
    assert_eq!(names.generation(), 1);
    let digest = view.waiting[0].digest.clone();
    let grants = names
        .check_decision(Some("p1"), "a", &digest)
        .await
        .unwrap();
    assert_eq!(grants.command.as_deref(), Some("p"));
    assert!(names.check_decision(None, "a", &digest).await.is_err());

    trust.0.lock().unwrap().push(digest);
    let view = catalog.load(Some(&project)).await;
    assert_eq!(view.active[0].scope, Scope::Project);
    assert_eq!(view.shadowed.len(), 1);
}
