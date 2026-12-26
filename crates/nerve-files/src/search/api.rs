//! One project-owned, in-memory lexical index for completions. No provider policy
//! and no persistence. Updates replace whole documents atomically; updates and
//! queries of one index run in order. Lengths and offsets are UTF-16 code units.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nerve_compat::{text, utf16};
use tokio::sync::{Mutex, Semaphore};
use tokio_util::sync::CancellationToken;

use super::document::{
    Document, FieldKey, MAX_DOCUMENT_TEXT, MAX_FIELDS, MAX_RECORDS, QueryResult,
};
use super::index::{Lease, State};
use super::normalize::{compact_field, prepare_query};

const MAX_UNITS: usize = 64 * 1024 * 1024;
const MAX_DOCUMENTS: usize = 200_000;
const MAX_CHANGES: usize = 400_000;
const DEFAULT_LIMIT: u32 = 64;
const MAX_LIMIT: u32 = 256;
/// Waiting requests of one index, not counting the running one.
const MAX_QUEUED: usize = 32;
/// Index updates built at once in this process, and the ones waiting for a turn.
const MAX_BUILDS: usize = 2;
const MAX_WAITING_BUILDS: usize = 16;
const BATCH: usize = 1_024;

static BUILD_SLOTS: Semaphore = Semaphore::const_new(MAX_BUILDS);
static BUILDS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SearchIndexError {
    #[error("Completion index is closed")]
    Closed,
    #[error("Completion index queue is full")]
    QueueFull,
    #[error("Completion build queue is full")]
    BuildQueueFull,
    #[error("{0}")]
    Invalid(String),
}

fn invalid(message: &str) -> SearchIndexError {
    SearchIndexError::Invalid(message.to_string())
}

fn engine(message: &'static str) -> SearchIndexError {
    if message == "Completion index is closed" {
        SearchIndexError::Closed
    } else {
        invalid(message)
    }
}

#[derive(Clone, Debug)]
pub struct SearchField {
    /// `path`, `name`, `title`, `identifier` or `description`.
    pub key: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct SearchDocument {
    /// Owned by the provider; authorization and metadata stay outside the index.
    pub id: String,
    pub kind: String,
    pub fields: Vec<SearchField>,
}

#[derive(Clone, Debug, Default)]
pub struct SearchUpdate {
    pub upsert: Vec<SearchDocument>,
    pub remove: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SearchQuery {
    pub text: String,
    pub kinds: Option<Vec<String>>,
    /// Restricts to at most 256 ids; missing ones are ignored, empty matches none.
    pub document_ids: Option<Vec<String>>,
    /// Candidate pool, not the display cap. Default 64, maximum 256.
    pub limit: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct SearchFieldMatch {
    pub field_index: u32,
    /// Half-open UTF-16 ranges in the field's original text.
    pub ranges: Vec<[u32; 2]>,
    pub score: f64,
}

#[derive(Clone, Debug)]
pub struct SearchItem {
    pub id: String,
    pub lexical_score: f64,
    pub matches: Vec<SearchFieldMatch>,
}

#[derive(Clone, Debug)]
pub struct SearchResult {
    pub revision: u32,
    pub items: Vec<SearchItem>,
}

/// What the queued updates of one index hold.
#[derive(Clone, Copy, Default)]
struct Budget {
    units: usize,
    changes: usize,
    fields: usize,
    records: usize,
}

struct Inner {
    state: Arc<State>,
    closed: CancellationToken,
    /// Tokio's mutex is fair, so it is the FIFO lane.
    lane: Mutex<()>,
    outstanding: AtomicUsize,
    reserved: std::sync::Mutex<Budget>,
}

#[derive(Clone)]
pub struct SearchIndex {
    inner: Arc<Inner>,
}

impl Default for SearchIndex {
    fn default() -> Self {
        Self::new()
    }
}

struct Outstanding<'a>(&'a AtomicUsize);

impl Drop for Outstanding<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Reservation<'a> {
    total: &'a std::sync::Mutex<Budget>,
    held: Budget,
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let mut total = lock(self.total);
        total.units -= self.held.units;
        total.changes -= self.held.changes;
        total.fields -= self.held.fields;
        total.records -= self.held.records;
    }
}

struct Build;

impl Drop for Build {
    fn drop(&mut self) {
        BUILDS.fetch_sub(1, Ordering::AcqRel);
    }
}

impl SearchIndex {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner {
                state: Arc::new(State::default()),
                closed: CancellationToken::new(),
                lane: Mutex::new(()),
                outstanding: AtomicUsize::new(0),
                reserved: std::sync::Mutex::new(Budget::default()),
            }),
        }
    }

    fn check(&self) -> Result<(), SearchIndexError> {
        if self.inner.closed.is_cancelled() {
            Err(SearchIndexError::Closed)
        } else {
            Ok(())
        }
    }

    fn enter(&self) -> Result<Outstanding<'_>, SearchIndexError> {
        self.check()?;
        let previous = self.inner.outstanding.fetch_add(1, Ordering::AcqRel);
        let guard = Outstanding(&self.inner.outstanding);
        if previous > MAX_QUEUED {
            return Err(SearchIndexError::QueueFull);
        }
        Ok(guard)
    }

    async fn turn(&self) -> Result<tokio::sync::MutexGuard<'_, ()>, SearchIndexError> {
        tokio::select! {
            biased;
            () = self.inner.closed.cancelled() => Err(SearchIndexError::Closed),
            guard = self.inner.lane.lock() => Ok(guard),
        }
    }

    fn reserve(&self, budget: Budget) -> Result<Reservation<'_>, SearchIndexError> {
        let mut total = lock(&self.inner.reserved);
        if total.units + budget.units > MAX_UNITS {
            return Err(invalid(
                "Search queued update source exceeds 64Mi UTF-16 units",
            ));
        }
        if total.changes + budget.changes > MAX_CHANGES {
            return Err(invalid("Search queued update count exceeds 400000"));
        }
        if total.fields + budget.fields > MAX_FIELDS || total.records + budget.records > MAX_RECORDS
        {
            return Err(invalid("Search queued update structural budget exceeded"));
        }
        total.units += budget.units;
        total.changes += budget.changes;
        total.fields += budget.fields;
        total.records += budget.records;
        Ok(Reservation {
            total: &self.inner.reserved,
            held: budget,
        })
    }

    /// Replaces and removes documents in one step and returns the revision. Removing
    /// only missing ids leaves the revision unchanged.
    pub async fn update(&self, update: SearchUpdate) -> Result<u32, SearchIndexError> {
        let _outstanding = self.enter()?;
        let budget = validate(&update)?;
        let _reservation = self.reserve(budget)?;
        let _turn = self.turn().await?;
        let previous = BUILDS.fetch_add(1, Ordering::AcqRel);
        let _build = Build;
        if previous >= MAX_BUILDS + MAX_WAITING_BUILDS {
            return Err(SearchIndexError::BuildQueueFull);
        }
        let permit = tokio::select! {
            biased;
            () = self.inner.closed.cancelled() => return Err(SearchIndexError::Closed),
            permit = BUILD_SLOTS.acquire() => permit.map_err(|_| SearchIndexError::Closed)?,
        };
        self.check()?;
        let lease = self.inner.state.acquire().map_err(engine)?;
        let revision = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            build(&lease, update).inspect_err(|_| {
                // A failed update never publishes; clear what was staged.
                let _ = lease.discard();
            })
        })
        .await
        .map_err(|error| invalid(&error.to_string()))??;
        self.check()?;
        Ok(revision)
    }

    pub async fn query(&self, query: SearchQuery) -> Result<SearchResult, SearchIndexError> {
        let mut results = self.query_many(vec![query]).await?;
        results
            .pop()
            .ok_or_else(|| invalid("Search returned nothing"))
    }

    /// [`SearchIndex::query`] for several queries in one turn and one blocking task, so
    /// a caller with many of them pays for one thread handoff, not one each.
    pub async fn query_many(
        &self,
        queries: Vec<SearchQuery>,
    ) -> Result<Vec<SearchResult>, SearchIndexError> {
        self.check()?;
        let queries = queries
            .into_iter()
            .map(validate_query)
            .collect::<Result<Vec<_>, _>>()?;
        let _outstanding = self.enter()?;
        let _turn = self.turn().await?;
        let lease = self.inner.state.acquire().map_err(engine)?;
        let results = tokio::task::spawn_blocking(move || {
            queries
                .iter()
                .map(|query| {
                    lease
                        .query_documents(
                            &query.prepared,
                            query.kinds.as_deref(),
                            query.ids.as_deref(),
                            query.limit,
                        )
                        .map_err(engine)
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .await
        .map_err(|error| invalid(&error.to_string()))??;
        self.check()?;
        Ok(results.into_iter().map(public).collect())
    }

    /// Rejects waiting requests, stops the running one and frees the documents.
    pub async fn close(&self) {
        self.inner.state.close();
        self.inner.closed.cancel();
        let _turn = self.inner.lane.lock().await;
        let state = Arc::clone(&self.inner.state);
        let _ = tokio::task::spawn_blocking(move || state.dispose()).await;
    }
}

struct Validated {
    prepared: super::Query,
    kinds: Option<Vec<Vec<u16>>>,
    ids: Option<Vec<Vec<u16>>>,
    limit: usize,
}

fn validate_query(query: SearchQuery) -> Result<Validated, SearchIndexError> {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if limit > MAX_LIMIT {
        return Err(invalid("Search limit must be an integer from 0 to 256"));
    }
    let bad_kind = |kind: &String| kind.is_empty() || utf16::len(kind) > 128;
    if query
        .kinds
        .as_ref()
        .is_some_and(|kinds| kinds.len() > 256 || kinds.iter().any(bad_kind))
    {
        return Err(invalid("Invalid search kinds"));
    }
    if let Some(ids) = &query.document_ids {
        if ids.len() > 256 {
            return Err(invalid("Search documentIds must contain at most 256 IDs"));
        }
        if ids.iter().any(|id| id.is_empty() || utf16::len(id) > 1024) {
            return Err(invalid("Invalid search documentIds entry"));
        }
    }
    if utf16::len(&query.text) > 4096 {
        return Err(invalid("Search query exceeds 4096 UTF-16 units"));
    }
    let prepared = prepare_query(&query.text);
    if prepared.terms.len() > 32 {
        return Err(invalid("Search query exceeds 32 terms"));
    }
    Ok(Validated {
        prepared,
        kinds: query.kinds.map(|kinds| units(&kinds)),
        ids: query.document_ids.map(|ids| units(&ids)),
        limit: limit as usize,
    })
}

fn units(values: &[String]) -> Vec<Vec<u16>> {
    values
        .iter()
        .map(|value| value.encode_utf16().collect())
        .collect()
}

fn public(result: QueryResult) -> SearchResult {
    SearchResult {
        revision: result.revision,
        items: result
            .items
            .into_iter()
            .map(|item| SearchItem {
                id: String::from_utf16_lossy(&item.id),
                lexical_score: item.lexical_score,
                matches: item
                    .matches
                    .into_iter()
                    .map(|found| SearchFieldMatch {
                        field_index: found.field_index,
                        ranges: found.ranges,
                        score: found.score,
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// Counts and checks an update before anything is built from it.
fn validate(update: &SearchUpdate) -> Result<Budget, SearchIndexError> {
    if update.upsert.len() > MAX_DOCUMENTS || update.remove.len() > MAX_DOCUMENTS {
        return Err(invalid(
            "Search update document/removal count exceeds 200000",
        ));
    }
    let mut fields = 0;
    for document in &update.upsert {
        if document.fields.is_empty() || document.fields.len() > 32 {
            return Err(invalid("Invalid search document: requires 1 to 32 fields"));
        }
        fields += document.fields.len();
        if fields > MAX_FIELDS {
            return Err(invalid("Search update field budget exceeds 400000"));
        }
    }
    let mut total_units = 0;
    let mut records = update.upsert.len() + update.remove.len();
    let mut ids = HashSet::new();
    for document in &update.upsert {
        let id_units = utf16::len(&document.id);
        let kind_units = utf16::len(&document.kind);
        if id_units == 0 || id_units > 1024 || kind_units == 0 || kind_units > 128 {
            return Err(invalid("Invalid search document identity/kind"));
        }
        if !ids.insert(document.id.as_str()) {
            return Err(invalid("Duplicate search document id in update"));
        }
        total_units += id_units + kind_units;
        let mut text_units = 0;
        for field in &document.fields {
            let length = utf16::len(&field.text);
            if FieldKey::parse(&field.key).is_err() || length > MAX_DOCUMENT_TEXT {
                return Err(invalid("Invalid search field (maximum 65536 UTF-16 units)"));
            }
            text_units += length;
            if text_units > MAX_DOCUMENT_TEXT {
                return Err(invalid("Search document text exceeds 65536 UTF-16 units"));
            }
            total_units += length;
            records += field_records(field);
            if records > MAX_RECORDS {
                return Err(invalid(
                    "Search update structural record budget exceeds 2000000",
                ));
            }
            if total_units > MAX_UNITS {
                return Err(invalid("Search update source exceeds 64Mi UTF-16 units"));
            }
        }
        if text_units == 0 {
            return Err(invalid("Invalid search document: needs a nonempty field"));
        }
    }
    for id in &update.remove {
        let length = utf16::len(id);
        if length == 0 || length > 1024 {
            return Err(invalid("Invalid search removal id"));
        }
        total_units += length;
        if total_units > MAX_UNITS {
            return Err(invalid("Search update source exceeds 64Mi UTF-16 units"));
        }
    }
    Ok(Budget {
        units: total_units,
        changes: update.upsert.len() + update.remove.len(),
        fields,
        records,
    })
}

/// The structural records one field costs: path segment views and casing spans.
fn field_records(field: &SearchField) -> usize {
    let mut records = 1;
    if field.key == "path" {
        // One original and one lower-case view, and two more per separator.
        let trimmed = field.text.trim_end_matches('/');
        records += 2 + 2 * trimmed.matches('/').count();
    }
    if !field.text.is_ascii() {
        records += field
            .text
            .chars()
            .filter(|c| c.len_utf16() != utf16::len(&text::to_lower_case(&c.to_string())))
            .count();
    }
    records
}

fn build(lease: &Lease, update: SearchUpdate) -> Result<u32, SearchIndexError> {
    let mut documents = update.upsert.into_iter().peekable();
    while documents.peek().is_some() {
        let mut batch = Vec::new();
        for document in documents.by_ref().take(BATCH) {
            lease.check().map_err(engine)?;
            let mut fields = Vec::with_capacity(document.fields.len());
            for field in document.fields {
                fields.push(compact_field(&field.key, &field.text).map_err(engine)?);
            }
            batch.push(Document {
                id: document.id.encode_utf16().collect(),
                kind: document.kind.encode_utf16().collect(),
                fields,
            });
        }
        lease.stage(batch, Vec::new()).map_err(engine)?;
    }
    for chunk in update.remove.chunks(BATCH) {
        lease.stage(Vec::new(), units(chunk)).map_err(engine)?;
    }
    lease.commit().map_err(engine)
}

#[cfg(test)]
#[path = "tests/api.rs"]
mod tests;
