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
    pub item: CompletionItem,
    pub set_enabled: Option<Toggle>,
}

impl Document {
    /// Retained string units, the measure of the snapshot bounds.
    pub(super) fn units(&self) -> usize {
        let len = nerve_compat::utf16::len;
        len(&self.id)
            + self.kind.as_str().len()
            + len(&self.version)
            + self.fields.iter().map(|f| len(&f.text)).sum::<usize>()
            + nerve_compat::json::stringify(&self.item).map_or(0, |json| len(&json))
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
