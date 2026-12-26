//! Known identities that are queried besides the top matches, so that context, usage and
//! live state can lift an entry the lexical top-k would miss.

use std::collections::{HashMap, HashSet};

use nerve_contracts::CompletionKind;
use nerve_files::search::{SearchItem, SearchQuery, SearchResult};

use super::document::{Document, completion_document_id};
use super::ranking::{CompletionContext, group_kinds};
use crate::ServiceError;

pub(super) fn index_error(error: nerve_files::search::SearchIndexError) -> ServiceError {
    ServiceError::internal(error.to_string())
}

const SEED_LIMIT: usize = 256;

#[derive(Clone, Debug)]
pub(super) struct StateSeed {
    pub id: String,
    pub boost: f64,
}

fn state_order(a: &StateSeed, b: &StateSeed) -> std::cmp::Ordering {
    b.boost
        .total_cmp(&a.boost)
        .then_with(|| nerve_compat::order::compare_code_units(&a.id, &b.id))
}

/// Built on provider refresh, never by walking the file corpus per keystroke.
pub(super) fn state_seeds<'a>(documents: impl Iterator<Item = &'a Document>) -> Vec<StateSeed> {
    let mut seeds: Vec<StateSeed> = documents
        .filter(|document| {
            !matches!(
                document.kind,
                CompletionKind::File | CompletionKind::Directory
            ) && document.state_boost.is_finite()
                && document.state_boost > 0.0
        })
        .map(|document| StateSeed {
            id: document.id.clone(),
            boost: document.state_boost,
        })
        .collect();
    seeds.sort_by(state_order);
    seeds.truncate(SEED_LIMIT);
    seeds
}

pub(super) fn seed_ids<'a>(
    context: &CompletionContext,
    usage: &HashMap<String, f64>,
    mut state: Vec<StateSeed>,
    lookup: impl Fn(&str) -> Option<&'a Document>,
    kinds: Option<&[CompletionKind]>,
) -> Vec<String> {
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |id: &str, kind: Option<&str>| {
        if ids.len() >= SEED_LIMIT {
            return;
        }
        if let Some(document) = lookup(id)
            && kind.is_none_or(|kind| document.kind.as_str() == kind)
            && kinds.is_none_or(|kinds| kinds.contains(&document.kind))
            && seen.insert(id.to_owned())
        {
            ids.push(id.to_owned());
        }
    };
    let paths = |paths: &[String], add: &mut dyn FnMut(&str, Option<&str>)| {
        for path in paths.iter().take(SEED_LIMIT) {
            add(&completion_document_id("file", path), None);
            let directory = path.strip_suffix('/').unwrap_or(path);
            add(&completion_document_id("directory", directory), None);
        }
    };
    paths(&context.edited_paths, &mut add);
    paths(&context.referenced_paths, &mut add);
    let mut used: Vec<(&String, f64)> = usage
        .iter()
        .filter(|(_, count)| count.is_finite() && **count > 0.0)
        .map(|(key, count)| (key, *count))
        .collect();
    used.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| nerve_compat::order::compare_code_units(a.0, b.0))
    });
    for (key, _) in used {
        if let Ok((kind, id)) = serde_json::from_str::<(String, String)>(key) {
            add(&id, Some(&kind));
        }
    }
    paths(&context.open_paths, &mut add);
    state.sort_by(state_order);
    for seed in &state {
        add(&seed.id, None);
    }
    ids
}

/// The caller holds the project queue across all reads and the active overlay. Each
/// category is queried on its own so that a large file corpus cannot exhaust the top-k.
pub(super) async fn retrieve(
    index: &nerve_files::search::SearchIndex,
    text: &str,
    kinds: Option<&[CompletionKind]>,
    seeds: Vec<String>,
    revision: u32,
) -> Result<Vec<SearchItem>, ServiceError> {
    let names = |kinds: &[CompletionKind]| -> Vec<String> {
        kinds.iter().map(|kind| kind.as_str().to_owned()).collect()
    };
    let pools = match kinds {
        Some(kinds) => vec![names(kinds)],
        None => group_kinds()
            .into_iter()
            .map(|(_, kinds)| names(kinds))
            .collect(),
    };
    let query =
        |kinds: Option<Vec<String>>, document_ids: Option<Vec<String>>, limit: usize| SearchQuery {
            text: text.to_owned(),
            kinds,
            document_ids,
            limit: Some(u32::try_from(limit).unwrap_or(u32::MAX)),
        };
    let mut queries: Vec<SearchQuery> = pools
        .into_iter()
        .map(|pool| query(Some(pool), None, 64))
        .collect();
    let supplemented = !seeds.is_empty();
    if supplemented {
        let count = seeds.len();
        queries.push(query(kinds.map(names), Some(seeds), count));
    }
    // One batch: a thread handoff for each pool cost more than some of the pools.
    let mut results = index.query_many(queries).await.map_err(index_error)?;
    let supplement = if supplemented { results.pop() } else { None };
    let check = |result: &SearchResult| {
        if result.revision == revision {
            Ok(())
        } else {
            Err(ServiceError::internal("Completion index revision mismatch"))
        }
    };
    let mut items = Vec::new();
    for result in results {
        check(&result)?;
        items.extend(result.items);
    }
    let Some(supplement) = supplement else {
        return Ok(items);
    };
    check(&supplement)?;
    let mut ids: HashSet<String> = items.iter().map(|item| item.id.clone()).collect();
    items.extend(
        supplement
            .items
            .into_iter()
            .filter(|item| ids.insert(item.id.clone())),
    );
    Ok(items)
}
