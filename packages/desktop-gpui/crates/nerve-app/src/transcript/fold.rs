//! Tool folds (`tool-fold.ts`): runs of settled tool calls and finished
//! reasoning between messages collapse into one fold row. The conversation's
//! most recent calls stay full cards while a run is active, and older ones
//! are taken in one at a time at a readable pace (`LiveFolder`, timers as
//! data: the view arms a timer for [`FoldedRows::next_absorb`] and calls
//! [`FoldedRows::admit`]).
//!
//! Folding is a projection of the transcript's rows: [`FoldedRows`] maps the
//! model's rows and [`RowChange`]s to the rows the list shows, so the reducer
//! never sees folds. A fold row is keyed by its first member, so it keeps its
//! key (and measured height) while members join it.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::Transcript;
use super::rows::{FoldSummary, Row, RowChange, RowKey, RowKind};

/// The latest turn keeps this many recent tool calls as full cards.
pub const RECENT_TOOL_CALLS: usize = 3;

/// Tools that carry the user's own input stay visible in every turn.
pub const ALWAYS_VISIBLE_TOOLS: [&str; 2] = ["ask_user", "plan_present"];

/// Pacing of the recent window (`ABSORB_PACING`), in milliseconds. Each card
/// stays readable for a while, and cards leave about as fast as new ones
/// arrive, so the window keeps its size without snapping. Only a real burst
/// (more cards waiting than the window holds) drains quickly.
pub struct AbsorbPacing {
    /// Least time a call shows as a full card before it may fold.
    pub min_dwell_ms: i64,
    /// Bounds of the gap between two absorptions, which follows arrivals.
    pub min_gap_ms: i64,
    pub max_gap_ms: i64,
    /// Gap while draining a burst.
    pub burst_gap_ms: i64,
    /// More members waiting than this is a burst.
    pub burst_backlog: usize,
    /// After a run ends, the last calls stay this long, then drain a
    /// `min_gap_ms` apart.
    pub end_linger_ms: i64,
}

pub const ABSORB_PACING: AbsorbPacing = AbsorbPacing {
    min_dwell_ms: 2500,
    min_gap_ms: 700,
    max_gap_ms: 2000,
    burst_gap_ms: 250,
    burst_backlog: RECENT_TOOL_CALLS,
    end_linger_ms: 1500,
};

/// Smoothing of the measured gap between arriving calls.
const ARRIVAL_SMOOTHING: f64 = 0.4;

/// How long the fold animates a member it just took in (`ABSORB_MOTION_MS`):
/// a fold row shown later than this after the admission shows it settled.
pub const ABSORB_MOTION_MS: i64 = 700;

/// "Never": earlier than any clock reading, without overflowing sums.
const NEVER: i64 = i64::MIN / 4;

/// What folding needs to know about a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeClass {
    User,
    /// Any tool call, drafts included (they count toward the recent window);
    /// `foldable` once settled and not interactive.
    Tool {
        foldable: bool,
    },
    Thinking {
        done: bool,
    },
    Other,
}

impl NodeClass {
    pub fn of(row: &Row) -> Self {
        match &row.kind {
            RowKind::User { .. } => Self::User,
            RowKind::Tool(tool) => Self::Tool {
                foldable: tool.status.is_settled()
                    && !ALWAYS_VISIBLE_TOOLS.contains(&tool.name.as_str()),
            },
            RowKind::ThinkingGroup { streaming, .. } => Self::Thinking { done: !streaming },
            _ => Self::Other,
        }
    }

    /// Settled, non-interactive calls and finished reasoning can fold.
    fn foldable(self) -> bool {
        matches!(
            self,
            Self::Tool { foldable: true } | Self::Thinking { done: true }
        )
    }
}

/// A row as folding sees it.
#[derive(Clone, Copy, Debug)]
pub struct Node<'a> {
    pub key: &'a RowKey,
    pub class: NodeClass,
}

/// One shown row: a node as it is, or a fold of nodes (indices into the
/// folded slice).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    Row(usize),
    Fold(Vec<usize>),
}

/// Folds runs of settled tool calls and reasoning between messages. The
/// `keep_recent` most recent calls of the conversation, and everything after
/// the first of them, stay as they are, whichever turn they belong to: a new
/// prompt folds nothing, and older calls are taken in only as new ones
/// arrive. Members in `stay_folded` (keys already taken in) never come back
/// out, even while a call is between its draft and its stored record. Calls
/// still in flight, interactive tools and notices are never folded.
pub fn fold_tool_activity(
    nodes: &[Node],
    keep_recent: usize,
    stay_folded: &HashSet<RowKey>,
) -> Vec<Slot> {
    let window_start = if keep_recent > 0 {
        recent_window_start(nodes, keep_recent)
    } else {
        nodes.len()
    };
    fold_runs(nodes, |node, ix| {
        node.class.foldable() && (ix < window_start || stay_folded.contains(node.key))
    })
}

/// Index of the `keep_recent`-th last tool call, or 0 with fewer calls.
fn recent_window_start(nodes: &[Node], keep_recent: usize) -> usize {
    let mut seen = 0;
    for (ix, node) in nodes.iter().enumerate().rev() {
        if !matches!(node.class, NodeClass::Tool { .. }) {
            continue;
        }
        seen += 1;
        if seen == keep_recent {
            return ix;
        }
    }
    0
}

/// Groups consecutive members accepted by `folds` into folds.
fn fold_runs(nodes: &[Node], folds: impl Fn(&Node, usize) -> bool) -> Vec<Slot> {
    let mut out = Vec::with_capacity(nodes.len());
    let mut run: Vec<usize> = Vec::new();
    for (ix, node) in nodes.iter().enumerate() {
        if folds(node, ix) {
            run.push(ix);
            continue;
        }
        if !run.is_empty() {
            out.push(Slot::Fold(std::mem::take(&mut run)));
        }
        out.push(Slot::Row(ix));
    }
    if !run.is_empty() {
        out.push(Slot::Fold(run));
    }
    out
}

/// The result of [`LiveFolder::fold`].
#[derive(Clone, Debug, PartialEq)]
pub struct LiveFold {
    pub slots: Vec<Slot>,
    /// The oldest member due to be taken in; `admit` it to fold it.
    pub next: Option<RowKey>,
    /// When `next` may be admitted, on the clock passed to `fold`.
    pub next_at: i64,
}

/// Folds the live part of a conversation on every update, taking members in
/// one at a time (`LiveTranscriptFolder`): a member due to fold stays as it is
/// until it is admitted, oldest first, at `next_at` (see [`ABSORB_PACING`]),
/// so the caller can time and animate each step. While a run is active its
/// recent calls stay full cards; once it ends they are due too, so a finished
/// turn drains into its folds. Folding only moves forward: admitted members
/// stay folded. A conversation seen for the first time (opened, or opened
/// mid-run) folds at once. So does an update that catches up (a hidden view
/// gets everything it missed at once): when a member is due the moment it
/// first shows, the reader saw none of it.
#[derive(Debug)]
pub struct LiveFolder {
    fresh: bool,
    folded: HashSet<RowKey>,
    /// When each member first showed, to give it its dwell time.
    seen_at: HashMap<RowKey, i64>,
    last_arrival: Option<i64>,
    arrival_gap: f64,
    last_admit: i64,
    ended_at: Option<i64>,
}

impl Default for LiveFolder {
    fn default() -> Self {
        Self {
            fresh: true,
            folded: HashSet::new(),
            seen_at: HashMap::new(),
            last_arrival: None,
            arrival_gap: ABSORB_PACING.max_gap_ms as f64,
            last_admit: NEVER,
            ended_at: None,
        }
    }
}

impl LiveFolder {
    pub fn fold(&mut self, nodes: &[Node], running: bool, now: i64) -> LiveFold {
        if running {
            self.ended_at = None;
        } else {
            self.ended_at.get_or_insert(now);
        }
        let arrived: HashSet<&RowKey> = nodes
            .iter()
            .filter(|node| self.see(node, now))
            .map(|node| node.key)
            .collect();

        let keep = if running { RECENT_TOOL_CALLS } else { 0 };
        let mut due: Vec<RowKey> = Vec::new();
        let mut unseen_due = false;
        for slot in fold_tool_activity(nodes, keep, &self.folded) {
            let Slot::Fold(members) = slot else {
                continue;
            };
            for ix in members {
                let key = nodes[ix].key;
                if self.fresh {
                    self.folded.insert(key.clone());
                } else if !self.folded.contains(key) {
                    unseen_due |= arrived.contains(key);
                    due.push(key.clone());
                }
            }
        }
        if unseen_due {
            self.folded.extend(due.drain(..));
        }
        if !nodes.is_empty() {
            self.fresh = false;
        }
        let next_at = match due.first() {
            Some(key) => self.next_at(key, due.len()),
            None => now,
        };
        LiveFold {
            slots: fold_runs(nodes, |node, _| {
                node.class.foldable() && self.folded.contains(node.key)
            }),
            next: due.into_iter().next(),
            next_at,
        }
    }

    pub fn admit(&mut self, key: RowKey, now: i64) {
        self.folded.insert(key);
        self.last_admit = now;
    }

    /// Records when a node first shows; true when that is now.
    fn see(&mut self, node: &Node, now: i64) -> bool {
        if self.seen_at.contains_key(node.key) {
            return false;
        }
        self.seen_at.insert(node.key.clone(), now);
        if !matches!(node.class, NodeClass::Tool { .. }) || self.fresh {
            return true;
        }
        if let Some(last) = self.last_arrival {
            self.arrival_gap += ARRIVAL_SMOOTHING * ((now - last) as f64 - self.arrival_gap);
        }
        self.last_arrival = Some(now);
        true
    }

    fn next_at(&self, key: &RowKey, waiting: usize) -> i64 {
        let pacing = &ABSORB_PACING;
        if waiting > pacing.burst_backlog {
            return self.last_admit + pacing.burst_gap_ms;
        }
        // A finished turn has nothing left arriving: it drains at a steady pace.
        if let Some(ended_at) = self.ended_at {
            return (ended_at + pacing.end_linger_ms).max(self.last_admit + pacing.min_gap_ms);
        }
        let gap = (self.arrival_gap.round() as i64).clamp(pacing.min_gap_ms, pacing.max_gap_ms);
        let seen_at = self.seen_at.get(key).copied().unwrap_or(NEVER);
        (seen_at + pacing.min_dwell_ms).max(self.last_admit + gap)
    }
}

/// One row the list shows.
#[derive(Clone, Debug)]
enum Entry {
    /// A transcript row as it is, by index, with the key and version it had
    /// when last folded.
    Row {
        base: usize,
        key: RowKey,
        version: u64,
    },
    /// A fold of transcript rows (indices) and its row.
    Fold { members: Vec<usize>, row: Rc<Row> },
}

impl Entry {
    fn key(&self) -> &RowKey {
        match self {
            Entry::Row { key, .. } => key,
            Entry::Fold { row, .. } => &row.key,
        }
    }

    fn version(&self) -> u64 {
        match self {
            Entry::Row { version, .. } => *version,
            Entry::Fold { row, .. } => row.version,
        }
    }
}

/// The transcript's rows with folds applied: what the list shows. Keeps the
/// live folder and maps the transcript's changes to changes of the shown rows.
#[derive(Debug, Default)]
pub struct FoldedRows {
    folder: LiveFolder,
    entries: Vec<Entry>,
    /// Shown row index of each transcript row (its fold, for members).
    shown_at: Vec<usize>,
    /// The class of each transcript row as last folded.
    classes: Vec<NodeClass>,
    /// Shown index by key; fold members map to their fold.
    index: HashMap<RowKey, usize>,
    /// Versions of fold rows.
    clock: u64,
    running: bool,
    next: Option<(RowKey, i64)>,
    /// The member taken in last, and when.
    absorbing: Option<(RowKey, i64)>,
}

impl FoldedRows {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The shown row at `ix`.
    pub fn row(&self, ix: usize, base: &[Rc<Row>]) -> Option<Rc<Row>> {
        match self.entries.get(ix)? {
            Entry::Row { base: b, .. } => base.get(*b).cloned(),
            Entry::Fold { row, .. } => Some(row.clone()),
        }
    }

    /// The keys of the shown rows, in order.
    pub fn keys(&self) -> Vec<RowKey> {
        self.entries.iter().map(|e| e.key().clone()).collect()
    }

    /// The shown index of a row; a fold member is shown by its fold.
    pub fn index_of(&self, key: &RowKey) -> Option<usize> {
        self.index.get(key).copied()
    }

    /// The member due to be taken in next and when, on the folding clock.
    pub fn next_absorb(&self) -> Option<&(RowKey, i64)> {
        self.next.as_ref()
    }

    /// The member taken in last, while its fold animates it.
    pub fn absorbing(&self, now: i64) -> Option<&RowKey> {
        self.absorbing
            .as_ref()
            .filter(|(_, at)| now - at < ABSORB_MOTION_MS)
            .map(|(key, _)| key)
    }

    /// Takes in the member due next, then folds again.
    pub fn admit(
        &mut self,
        key: RowKey,
        base: &[Rc<Row>],
        running: bool,
        now: i64,
    ) -> Vec<RowChange> {
        self.folder.admit(key.clone(), now);
        self.absorbing = Some((key, now));
        self.refold(base, running, now)
    }

    /// Applies the transcript's changes since the last call. Changes that
    /// only update rows in place without making them (un)foldable map to
    /// the same updates; anything else folds again.
    pub fn apply(
        &mut self,
        base: &[Rc<Row>],
        changes: &[RowChange],
        running: bool,
        now: i64,
    ) -> Vec<RowChange> {
        let in_place = running == self.running
            && base.len() == self.shown_at.len()
            && changes.iter().all(|change| match change {
                RowChange::Updated(ix) => base
                    .get(*ix)
                    .is_some_and(|row| NodeClass::of(row) == self.classes[*ix]),
                RowChange::Splice { .. } => false,
            });
        if !in_place {
            return self.refold(base, running, now);
        }
        let mut out: Vec<RowChange> = Vec::new();
        for change in changes {
            let RowChange::Updated(ix) = change else {
                continue;
            };
            let shown = self.shown_at[*ix];
            let fold_changed = match &mut self.entries[shown] {
                Entry::Row { version, .. } => {
                    *version = base[*ix].version;
                    false
                }
                Entry::Fold { .. } => true,
            };
            if fold_changed && let Entry::Fold { members, row } = self.entries[shown].clone() {
                let rebuilt = self.fold_row(&members, Some(&row), base);
                self.entries[shown] = Entry::Fold {
                    members,
                    row: rebuilt,
                };
            }
            if out.last() != Some(&RowChange::Updated(shown)) {
                out.push(RowChange::Updated(shown));
            }
        }
        out
    }

    /// Folds every row again and reports the difference to what was shown.
    pub fn refold(&mut self, base: &[Rc<Row>], running: bool, now: i64) -> Vec<RowChange> {
        self.running = running;
        self.classes = base.iter().map(|row| NodeClass::of(row)).collect();
        let nodes: Vec<Node> = base
            .iter()
            .zip(&self.classes)
            .map(|(row, class)| Node {
                key: &row.key,
                class: *class,
            })
            .collect();
        let fold = self.folder.fold(&nodes, running, now);
        self.next = fold.next.map(|key| (key, fold.next_at));

        let old_folds: HashMap<RowKey, Rc<Row>> = self
            .entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Fold { row, .. } => Some((row.key.clone(), row.clone())),
                Entry::Row { .. } => None,
            })
            .collect();
        let entries: Vec<Entry> = fold
            .slots
            .into_iter()
            .map(|slot| match slot {
                Slot::Row(ix) => Entry::Row {
                    base: ix,
                    key: base[ix].key.clone(),
                    version: base[ix].version,
                },
                Slot::Fold(members) => {
                    let key = fold_key(&base[members[0]].key);
                    let row = self.fold_row(&members, old_folds.get(&key), base);
                    Entry::Fold { members, row }
                }
            })
            .collect();

        let changes = diff(&self.entries, &entries);
        self.entries = entries;
        self.shown_at = vec![0; base.len()];
        self.index.clear();
        for (shown, entry) in self.entries.iter().enumerate() {
            self.index.insert(entry.key().clone(), shown);
            match entry {
                Entry::Row { base, .. } => self.shown_at[*base] = shown,
                Entry::Fold { members, .. } => {
                    for &member in members {
                        self.shown_at[member] = shown;
                        self.index.insert(base_key(base, member), shown);
                    }
                }
            }
        }
        changes
    }

    /// The fold row of `members`: the previous one when nothing in it changed.
    fn fold_row(
        &mut self,
        members: &[usize],
        previous: Option<&Rc<Row>>,
        base: &[Rc<Row>],
    ) -> Rc<Row> {
        let rows: Vec<Rc<Row>> = members.iter().map(|&ix| base[ix].clone()).collect();
        if let Some(previous) = previous
            && let RowKind::Fold(summary) = &previous.kind
            && summary.members.len() == rows.len()
            && summary
                .members
                .iter()
                .zip(&rows)
                .all(|(a, b)| a.key == b.key && a.version == b.version)
        {
            return previous.clone();
        }
        self.clock += 1;
        Rc::new(Row {
            key: fold_key(&rows[0].key),
            version: self.clock,
            kind: RowKind::Fold(FoldSummary { members: rows }),
        })
    }
}

fn base_key(base: &[Rc<Row>], ix: usize) -> RowKey {
    base[ix].key.clone()
}

/// A fold is keyed by its first member, so it keeps its key while calls join.
pub fn fold_key(first: &RowKey) -> RowKey {
    RowKey::Fold {
        first: Box::new(first.clone()),
    }
}

/// Changes that turn the shown rows `old` into `new`: rows with the same key
/// at the start and end stay (updated when their version changed), the
/// middle is spliced.
fn diff(old: &[Entry], new: &[Entry]) -> Vec<RowChange> {
    let prefix = old
        .iter()
        .zip(new)
        .take_while(|(a, b)| a.key() == b.key())
        .count();
    let max_suffix = old.len().min(new.len()) - prefix;
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(max_suffix)
        .take_while(|(a, b)| a.key() == b.key())
        .count();
    let mut changes: Vec<RowChange> = (0..prefix)
        .filter(|&ix| old[ix].version() != new[ix].version())
        .map(RowChange::Updated)
        .collect();
    let old_mid = prefix..old.len() - suffix;
    let new_mid = new.len() - suffix - prefix;
    if !old_mid.is_empty() || new_mid > 0 {
        changes.push(RowChange::Splice {
            range: old_mid,
            count: new_mid,
        });
    }
    let new_start = new.len() - suffix;
    let old_start = old.len() - suffix;
    changes.extend(
        (0..suffix)
            .filter(|&k| old[old_start + k].version() != new[new_start + k].version())
            .map(|k| RowChange::Updated(new_start + k)),
    );
    changes
}

impl Transcript {
    /// The conversation is running (or waiting on a tool or sub-agent): its
    /// recent tool calls stay full cards.
    pub fn running(&self) -> bool {
        self.msg.running()
    }
}

#[cfg(test)]
#[path = "tests/fold.rs"]
mod tests;
