//! What a completion source provides.

use std::sync::Arc;

use async_trait::async_trait;
use futures::future::BoxFuture;
use nerve_contracts::{
    CompletionItem, CompletionKind, CompletionScope, CompletionSourceStateAction,
    CompletionSourceStateStatus,
};
use nerve_files::search::{SearchDocument, SearchField};
use sha2::{Digest, Sha256};

use crate::ServiceError;

/// Writes the enabled preference behind a document.
pub type Toggle = Arc<dyn Fn(bool) -> BoxFuture<'static, Result<(), ServiceError>> + Send + Sync>;

/// Files are not turned into items until they are candidates.
#[derive(Clone, Debug)]
pub enum DocumentItem {
    Item(Box<CompletionItem>),
    Path { path: String, directory: bool },
}

#[derive(Clone)]
pub struct Document {
    pub id: String,
    pub kind: CompletionKind,
    pub project_id: String,
    pub conversation_id: Option<String>,
    pub fields: Vec<SearchField>,
    pub version: String,
    pub state_boost: f64,
    /// `(field index, offset of that field in the label)`.
    pub display_fields: Vec<(u32, u32)>,
    pub detail_fields: Vec<(u32, u32)>,
    pub item: DocumentItem,
    pub set_enabled: Option<Toggle>,
}

impl Document {
    pub fn path(project_id: &str, path: String, directory: bool) -> Self {
        let kind = if directory {
            CompletionKind::Directory
        } else {
            CompletionKind::File
        };
        let id = completion_document_id(kind.as_str(), &path);
        let text = if directory {
            format!("{path}/")
        } else {
            path.clone()
        };
        Self {
            version: id.clone(),
            id,
            kind,
            project_id: project_id.to_owned(),
            conversation_id: None,
            fields: vec![SearchField {
                key: "path".to_owned(),
                text,
            }],
            state_boost: 0.0,
            display_fields: vec![(0, 1)],
            detail_fields: Vec::new(),
            item: DocumentItem::Path { path, directory },
            set_enabled: None,
        }
    }

    pub fn item(&self) -> CompletionItem {
        let (path, directory) = match &self.item {
            DocumentItem::Item(item) => return (**item).clone(),
            DocumentItem::Path { path, directory } => (path, *directory),
        };
        let label = format!("@{path}{}", if directory { "/" } else { "" });
        let parent = path.rfind('/').map_or("project root", |at| &path[..at]);
        let mut item = blank_item(self.kind, label.clone());
        item.display_label = Some(label.clone());
        item.apply = Some(label);
        item.info = Some(path.clone());
        item.detail = Some(format!(
            "{} · {parent}",
            if directory { "folder" } else { "file" }
        ));
        item
    }

    /// Retained string units, the measure of the snapshot bounds.
    pub(super) fn units(&self) -> usize {
        let len = nerve_compat::utf16::len;
        let base = len(&self.id) + self.kind.as_str().len();
        match &self.item {
            DocumentItem::Path { path, .. } => base + len(path) + len(&self.project_id),
            DocumentItem::Item(item) => {
                base + len(&self.version)
                    + self.fields.iter().map(|f| len(&f.text)).sum::<usize>()
                    + nerve_compat::json::stringify(item).map_or(0, |json| len(&json))
            }
        }
    }

    pub(super) fn search_document(&self) -> SearchDocument {
        SearchDocument {
            id: self.id.clone(),
            kind: self.kind.as_str().to_owned(),
            fields: self.fields.clone(),
        }
    }
}

pub(super) fn blank_item(kind: CompletionKind, label: String) -> CompletionItem {
    CompletionItem {
        document_id: None,
        version: None,
        enabled: None,
        available: None,
        can_disable: None,
        unavailable_reason: None,
        status: None,
        score_factors: None,
        label,
        detail: None,
        info: None,
        kind,
        apply: None,
        display_label: None,
        sort_score: None,
        match_ranges: None,
        detail_match_ranges: None,
    }
}

/// The identity of a source entry. Long identities are hashed to bound history and messages.
pub fn completion_document_id(kind: &str, identity: &str) -> String {
    let quote = nerve_compat::json::quote;
    let encoded = format!("[{},{}]", quote(kind), quote(identity));
    if nerve_compat::utf16::len(&encoded) <= 192 {
        return encoded;
    }
    format!(
        "[{},{{\"sha256\":\"{}\"}}]",
        quote(kind),
        hex(&Sha256::digest(identity.as_bytes()))
    )
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// How a remote or partial source judges its own result.
#[derive(Clone, Debug)]
pub struct SnapshotMeta {
    pub status: CompletionSourceStateStatus,
    pub refreshing: bool,
    pub reason: Option<String>,
    pub action: Option<CompletionSourceStateAction>,
    /// Milliseconds since the epoch.
    pub updated_at: Option<f64>,
}

pub struct Snapshot {
    pub documents: Vec<Document>,
    /// `None` is a fresh, complete read.
    pub meta: Option<SnapshotMeta>,
}

impl From<Vec<Document>> for Snapshot {
    fn from(documents: Vec<Document>) -> Self {
        Self {
            documents,
            meta: None,
        }
    }
}

/// Conversation catalogs are small overlays; project corpora are indexed once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderScope {
    Project,
    Conversation,
}

#[async_trait]
pub trait CompletionProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn scope(&self) -> ProviderScope {
        ProviderScope::Project
    }
    /// A search never waits for a remote source.
    fn remote(&self) -> bool {
        false
    }
    /// Cached access and trust metadata is revoked as soon as its owner invalidates it.
    fn access_sensitive(&self) -> bool {
        false
    }
    fn ttl_ms(&self) -> u64;
    async fn load(&self, scope: &CompletionScope) -> Result<Snapshot, ServiceError>;
}
