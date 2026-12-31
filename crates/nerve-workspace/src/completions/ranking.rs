//! Policy only: the search index is the sole lexical matcher and top-k owner.

use std::collections::HashMap;

use nerve_contracts::{
    CompletionGroup, CompletionItem, CompletionKind, CompletionSearchResultGroupsItem,
};

const USAGE: f64 = 480.0;
const MAX_USAGE: f64 = 1600.0;

/// Collision-free across kinds, even when source identities contain delimiters.
pub(super) fn usage_id(kind: &str, source_id: &str) -> String {
    let quote = nerve_compat::json::quote;
    format!("[{},{}]", quote(kind), quote(source_id))
}

pub(super) fn group_kinds() -> [(CompletionGroup, &'static [CompletionKind]); 7] {
    use CompletionKind as Kind;
    [
        (
            CompletionGroup::Repositories,
            &[Kind::Repository, Kind::Worktree],
        ),
        (CompletionGroup::PullRequests, &[Kind::PullRequest]),
        (CompletionGroup::Issues, &[Kind::Issue]),
        (CompletionGroup::Skills, &[Kind::Skill]),
        (CompletionGroup::Tools, &[Kind::Tool]),
        (
            CompletionGroup::Agents,
            &[Kind::AgentProfile, Kind::Subagent],
        ),
        (
            CompletionGroup::Launches,
            &[Kind::Launch, Kind::LaunchDefinition],
        ),
    ]
}

pub(super) fn rank(
    items: Vec<CompletionItem>,
    usage: &HashMap<String, f64>,
    empty_query: bool,
) -> Vec<CompletionItem> {
    let mut ranked: Vec<(CompletionItem, f64)> = items
        .into_iter()
        .map(|mut item| {
            let identity = item.document_id.as_deref().unwrap_or(&item.label);
            let count = usage
                .get(&usage_id(item.kind.as_str(), identity))
                .copied()
                .filter(|count| count.is_finite())
                .map_or(0.0, |count| count.max(0.0));
            let usage_boost = MAX_USAGE
                .min(USAGE * (1.0 + count.min(100.0)).log2())
                .round();
            item.sort_score = Some(item.sort_score.unwrap_or(0.0) + usage_boost);
            if let Some(factors) = &mut item.score_factors {
                factors.usage = usage_boost;
            }
            (item, count)
        })
        .collect();
    // Stable: equal candidates keep the index's order.
    ranked.sort_by(|(a, a_count), (b, b_count)| {
        let unavailable = |item: &CompletionItem| item.available == Some(false);
        unavailable(a)
            .cmp(&unavailable(b))
            .then_with(|| {
                if empty_query {
                    b_count.total_cmp(a_count)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| {
                b.sort_score
                    .unwrap_or(0.0)
                    .total_cmp(&a.sort_score.unwrap_or(0.0))
            })
    });
    ranked.into_iter().map(|(item, _)| item).collect()
}

/// Keeps the ranked order while preventing one category from crowding out another.
pub(super) fn rank_groups(
    candidates: Vec<CompletionItem>,
    usage: &HashMap<String, f64>,
    text: &str,
    scoped: bool,
    limit: usize,
) -> (Vec<CompletionItem>, Vec<CompletionSearchResultGroupsItem>) {
    let empty = nerve_compat::text::trim(text).is_empty();
    let cap = if scoped { 12 } else { 3 };
    // In order of first appearance: (group, total, shown).
    let mut counts: Vec<(CompletionGroup, u64, u64)> = Vec::new();
    let mut items = Vec::new();
    for item in rank(candidates, usage, empty) {
        let Some((group, _)) = group_kinds()
            .into_iter()
            .find(|(_, kinds)| kinds.contains(&item.kind))
        else {
            continue;
        };
        let at = counts
            .iter()
            .position(|(known, ..)| *known == group)
            .unwrap_or_else(|| {
                counts.push((group, 0, 0));
                counts.len() - 1
            });
        let entry = &mut counts[at];
        entry.1 += 1;
        if entry.2 >= cap || items.len() >= limit {
            continue;
        }
        entry.2 += 1;
        items.push(item);
    }
    let groups = counts
        .into_iter()
        .map(|(group, total, shown)| CompletionSearchResultGroupsItem {
            group,
            more: total - shown,
        })
        .collect();
    (items, groups)
}
