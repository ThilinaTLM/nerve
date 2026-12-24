//! The tree model: nodes keyed by a consumer id, flattened into visible rows,
//! with selection, keyboard navigation and typeahead. Pure Rust, no GPUI.
//! Ports the tested behaviour of the web's `panel-tree.ts` and
//! `panel-selection.ts`.
//!
//! The consumer owns the data: it supplies [`NodeSpec`]s with
//! [`TreeModel::set_children`] (for the roots, and for each folder once it is
//! loaded) and decides which branches are expanded. Expanding a branch that
//! is not loaded yet queues a load request ([`TreeModel::take_load_requests`]).
//! Every mutating method rebuilds the visible rows, so [`TreeModel::rows`] is
//! always current.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

/// What a node id must be: cheap to clone, hashable.
pub trait TreeKey: Clone + Eq + Hash + 'static {}
impl<T: Clone + Eq + Hash + 'static> TreeKey for T {}

/// How long typeahead keeps its buffer after the last key.
pub const TYPEAHEAD_RESET_MS: u64 = 700;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Leaf,
    /// A branch; `loaded` is false until the consumer supplies its children.
    Branch {
        loaded: bool,
    },
    /// A section header (Git's Staged and Unstaged): a branch whose children
    /// are not indented and which cannot be marked.
    Section,
}

impl NodeKind {
    fn is_branch(self) -> bool {
        !matches!(self, NodeKind::Leaf)
    }
}

/// A node the consumer hands to the model.
#[derive(Clone, Debug)]
pub struct NodeSpec<K> {
    pub key: K,
    /// The name typeahead matches.
    pub label: Arc<str>,
    pub kind: NodeKind,
}

impl<K> NodeSpec<K> {
    pub fn leaf(key: K, label: impl Into<Arc<str>>) -> Self {
        Self {
            key,
            label: label.into(),
            kind: NodeKind::Leaf,
        }
    }

    /// A branch whose children are already known (or empty).
    pub fn branch(key: K, label: impl Into<Arc<str>>) -> Self {
        Self {
            key,
            label: label.into(),
            kind: NodeKind::Branch { loaded: true },
        }
    }

    /// A branch whose children load on first expansion.
    pub fn unloaded_branch(key: K, label: impl Into<Arc<str>>) -> Self {
        Self {
            key,
            label: label.into(),
            kind: NodeKind::Branch { loaded: false },
        }
    }

    pub fn section(key: K, label: impl Into<Arc<str>>) -> Self {
        Self {
            key,
            label: label.into(),
            kind: NodeKind::Section,
        }
    }
}

/// A synthetic row standing in for children that are not there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placeholder {
    Loading,
    /// Nothing to show (an empty folder, a clean working tree).
    Empty,
    /// Loading failed; the row offers a retry.
    Error(Arc<str>),
}

/// An inline edit: renaming a node, or naming a new one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditTarget<K> {
    Rename(K),
    /// A new row, first among the children of `parent` (`None`: the roots).
    Create {
        parent: Option<K>,
        branch: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowKind<K> {
    Leaf,
    Branch,
    Section,
    Placeholder {
        parent: Option<K>,
        placeholder: Placeholder,
    },
    /// The inline row that names a new node.
    Create {
        parent: Option<K>,
        branch: bool,
    },
}

/// One folder of a folded chain, outermost first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoldedSegment<K> {
    pub key: K,
    pub label: Arc<str>,
}

/// A visible row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeRow<K> {
    /// The node (the innermost folder of a folded chain); `None` for
    /// placeholder and create rows.
    pub key: Option<K>,
    pub kind: RowKind<K>,
    pub label: Arc<str>,
    /// The single-child folders folded into this row, outermost first; the
    /// row's own `key` and `label` are the innermost.
    pub folded: Vec<FoldedSegment<K>>,
    /// Indent level.
    pub depth: usize,
    pub expanded: bool,
    /// The branch was asked to open but its children are still loading; it
    /// stays closed (`expanded` is false) and opens when they arrive.
    pub loading: bool,
    /// The node is being renamed.
    pub editing: bool,
    /// Row index of the containing branch.
    pub parent: Option<usize>,
    /// One past the last row of this row's subtree.
    pub end: usize,
    pub last_sibling: bool,
}

impl<K> TreeRow<K> {
    /// The whole name the row shows: `a / b / c` for a folded chain.
    pub fn full_label(&self) -> String {
        self.folded
            .iter()
            .map(|s| &*s.label)
            .chain([&*self.label])
            .collect::<Vec<_>>()
            .join(" / ")
    }

    /// A branch or section (can expand).
    pub fn is_branch(&self) -> bool {
        matches!(self.kind, RowKind::Branch | RowKind::Section)
    }

    /// Can the cursor rest here?
    pub fn is_selectable(&self) -> bool {
        self.key.is_some()
    }

    /// Can it be part of a multi-selection?
    pub fn is_markable(&self) -> bool {
        matches!(self.kind, RowKind::Leaf | RowKind::Branch)
    }
}

/// The cursor, the anchor of a shift-range and the marked set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection<K: TreeKey> {
    pub cursor: Option<K>,
    pub anchor: Option<K>,
    pub marked: HashSet<K>,
}

impl<K: TreeKey> Default for Selection<K> {
    fn default() -> Self {
        Self {
            cursor: None,
            anchor: None,
            marked: HashSet::new(),
        }
    }
}

/// Where the cursor goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Next,
    Previous,
    PageDown,
    PageUp,
    First,
    Last,
}

struct Node<K> {
    label: Arc<str>,
    kind: NodeKind,
    parent: Option<K>,
    children: Vec<K>,
}

#[derive(Default)]
struct Typeahead {
    buffer: String,
    last_ms: Option<u64>,
}

pub struct TreeModel<K: TreeKey> {
    nodes: HashMap<K, Node<K>>,
    roots: Vec<K>,
    expanded: HashSet<K>,
    placeholders: HashMap<Option<K>, Placeholder>,
    edit: Option<EditTarget<K>>,
    fold: bool,
    rows: Vec<TreeRow<K>>,
    /// Row of every visible key, including the keys folded into a row.
    index: HashMap<K, usize>,
    selection: Selection<K>,
    typeahead: Typeahead,
    load_requests: Vec<K>,
    requested: HashSet<K>,
    revision: u64,
    selection_revision: u64,
    /// The rows are rebuilt at the end of [`Self::batch`].
    batching: bool,
}

impl<K: TreeKey> Default for TreeModel<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: TreeKey> TreeModel<K> {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            roots: Vec::new(),
            expanded: HashSet::new(),
            placeholders: HashMap::new(),
            edit: None,
            fold: false,
            rows: Vec::new(),
            index: HashMap::new(),
            selection: Selection::default(),
            typeahead: Typeahead::default(),
            load_requests: Vec::new(),
            requested: HashSet::new(),
            revision: 0,
            selection_revision: 0,
            batching: false,
        }
    }

    // ---- Reading ---------------------------------------------------------

    pub fn rows(&self) -> &[TreeRow<K>] {
        &self.rows
    }

    pub fn row(&self, ix: usize) -> Option<&TreeRow<K>> {
        self.rows.get(ix)
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The row showing `key` (also for a key folded into a longer row).
    pub fn row_index(&self, key: &K) -> Option<usize> {
        self.index.get(key).copied()
    }

    /// Changes whenever the rows do.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Changes whenever the selection does.
    pub fn selection_revision(&self) -> u64 {
        self.selection_revision
    }

    pub fn contains(&self, key: &K) -> bool {
        self.nodes.contains_key(key)
    }

    pub fn kind(&self, key: &K) -> Option<NodeKind> {
        self.nodes.get(key).map(|n| n.kind)
    }

    pub fn label(&self, key: &K) -> Option<&Arc<str>> {
        self.nodes.get(key).map(|n| &n.label)
    }

    pub fn parent(&self, key: &K) -> Option<&K> {
        self.nodes.get(key).and_then(|n| n.parent.as_ref())
    }

    /// The loaded children of a node (or the roots).
    pub fn children(&self, parent: Option<&K>) -> &[K] {
        match parent {
            None => &self.roots,
            Some(k) => self.nodes.get(k).map_or(&[], |n| &n.children),
        }
    }

    pub fn is_expanded(&self, key: &K) -> bool {
        self.expanded.contains(key)
    }

    pub fn is_loaded(&self, key: &K) -> bool {
        self.nodes.get(key).is_some_and(|n| match n.kind {
            NodeKind::Branch { loaded } => loaded,
            NodeKind::Section => true,
            NodeKind::Leaf => false,
        })
    }

    pub fn is_descendant(&self, key: &K, ancestor: &K) -> bool {
        let mut cur = self.parent(key);
        while let Some(p) = cur {
            if p == ancestor {
                return true;
            }
            cur = self.parent(p);
        }
        false
    }

    /// An order-independent digest of the expanded set: it changes when
    /// branches are expanded or collapsed, whichever way.
    pub fn expansion_digest(&self) -> u64 {
        use std::hash::{BuildHasher, BuildHasherDefault, Hasher};
        let build = BuildHasherDefault::<std::collections::hash_map::DefaultHasher>::default();
        self.expanded
            .iter()
            .map(|key| {
                let mut hasher = build.build_hasher();
                std::hash::Hash::hash(key, &mut hasher);
                hasher.finish()
            })
            .fold(0u64, u64::wrapping_add)
    }

    /// The expanded ids, for the consumer to persist.
    pub fn expanded(&self) -> impl Iterator<Item = &K> {
        self.expanded.iter()
    }

    pub fn edit(&self) -> Option<&EditTarget<K>> {
        self.edit.as_ref()
    }

    // ---- Configuration and data -----------------------------------------

    /// Fold chains of single-child folders into one row.
    pub fn set_fold_single_children(&mut self, fold: bool) {
        if self.fold != fold {
            self.fold = fold;
            self.rebuild();
        }
    }

    /// Runs several changes and rebuilds the rows once, after the last one.
    /// The rows are out of date while `f` runs.
    pub fn batch(&mut self, f: impl FnOnce(&mut Self)) {
        self.batching = true;
        f(self);
        self.batching = false;
        self.rebuild();
    }

    /// Replaces the children of `parent` (the roots for `None`). Children
    /// that stay keep their own children; the ones that go take their
    /// subtrees with them. Marks `parent` loaded and drops its placeholder.
    pub fn set_children(&mut self, parent: Option<&K>, specs: Vec<NodeSpec<K>>) {
        if let Some(p) = parent
            && !self.nodes.contains_key(p)
        {
            return;
        }
        let keep: HashSet<&K> = specs.iter().map(|s| &s.key).collect();
        let gone: Vec<K> = self
            .children(parent)
            .iter()
            .filter(|k| !keep.contains(k))
            .cloned()
            .collect();
        for key in gone {
            self.remove_subtree(&key);
        }
        let mut keys = Vec::with_capacity(specs.len());
        for spec in specs {
            keys.push(spec.key.clone());
            match self.nodes.get_mut(&spec.key) {
                Some(node) => {
                    node.label = spec.label;
                    node.parent = parent.cloned();
                    let same = matches!(
                        (node.kind, spec.kind),
                        (NodeKind::Leaf, NodeKind::Leaf)
                            | (NodeKind::Section, NodeKind::Section)
                            | (NodeKind::Branch { .. }, NodeKind::Branch { .. })
                    );
                    if same {
                        // A listing cannot know whether a folder was loaded.
                        if let (
                            NodeKind::Branch { loaded: old },
                            NodeKind::Branch { loaded: new },
                        ) = (node.kind, spec.kind)
                        {
                            node.kind = NodeKind::Branch { loaded: old || new };
                        }
                    } else {
                        let children = std::mem::take(&mut node.children);
                        node.kind = spec.kind;
                        for child in children {
                            self.remove_subtree(&child);
                        }
                    }
                }
                None => {
                    self.nodes.insert(
                        spec.key,
                        Node {
                            label: spec.label,
                            kind: spec.kind,
                            parent: parent.cloned(),
                            children: Vec::new(),
                        },
                    );
                }
            }
        }
        match parent {
            None => self.roots = keys,
            Some(p) => {
                let node = self.nodes.get_mut(p).expect("checked above");
                node.children = keys;
                if let NodeKind::Branch { loaded } = &mut node.kind {
                    *loaded = true;
                }
                self.requested.remove(p);
            }
        }
        self.placeholders.remove(&parent.cloned());
        self.prune_selection();
        self.rebuild();
    }

    /// Shows `placeholder` as the only child row of `parent` while it has
    /// no children (`None` clears it). An unloaded, expanded branch shows
    /// [`Placeholder::Loading`] without being told.
    pub fn set_placeholder(&mut self, parent: Option<&K>, placeholder: Option<Placeholder>) {
        let key = parent.cloned();
        match placeholder {
            Some(p) => {
                self.placeholders.insert(key, p);
            }
            None => {
                self.placeholders.remove(&key);
            }
        }
        self.rebuild();
    }

    /// Forgets a folder's children, so expanding it loads them again.
    pub fn mark_unloaded(&mut self, key: &K) {
        let Some(node) = self.nodes.get_mut(key) else {
            return;
        };
        let NodeKind::Branch { loaded } = &mut node.kind else {
            return;
        };
        *loaded = false;
        let children = std::mem::take(&mut node.children);
        self.requested.remove(key);
        for child in children {
            self.remove_subtree(&child);
        }
        self.prune_selection();
        self.rebuild();
    }

    /// Asks for `key`'s children again (a retry), whether or not they loaded.
    pub fn request_load(&mut self, key: &K) {
        self.requested.insert(key.clone());
        self.load_requests.push(key.clone());
    }

    /// The branches that need their children, once each.
    pub fn take_load_requests(&mut self) -> Vec<K> {
        std::mem::take(&mut self.load_requests)
    }

    fn remove_subtree(&mut self, key: &K) {
        let mut stack = vec![key.clone()];
        while let Some(k) = stack.pop() {
            if let Some(node) = self.nodes.remove(&k) {
                stack.extend(node.children);
            }
            self.requested.remove(&k);
            self.placeholders.remove(&Some(k));
        }
    }

    fn prune_selection(&mut self) {
        let nodes = &self.nodes;
        let before = self.selection.clone();
        self.selection.marked.retain(|k| nodes.contains_key(k));
        if self
            .selection
            .cursor
            .as_ref()
            .is_some_and(|k| !nodes.contains_key(k))
        {
            self.selection.cursor = None;
        }
        if self
            .selection
            .anchor
            .as_ref()
            .is_some_and(|k| !nodes.contains_key(k))
        {
            self.selection.anchor = None;
        }
        if before != self.selection {
            self.selection_revision += 1;
        }
    }

    // ---- Expansion -------------------------------------------------------

    /// Replaces the expanded set (restoring a persisted one).
    pub fn set_expanded(&mut self, keys: impl IntoIterator<Item = K>) {
        self.expanded = keys.into_iter().collect();
        self.rebuild();
        self.relocate_hidden_selection();
    }

    fn can_expand(&self, key: &K) -> bool {
        self.nodes.get(key).is_some_and(|n| n.kind.is_branch())
    }

    pub fn expand(&mut self, key: &K) -> bool {
        if !self.can_expand(key) || !self.expanded.insert(key.clone()) {
            return false;
        }
        self.rebuild();
        true
    }

    pub fn collapse(&mut self, key: &K) -> bool {
        if !self.expanded.remove(key) {
            return false;
        }
        self.cancel_pending_below(key);
        self.rebuild();
        self.relocate_hidden_selection();
        true
    }

    /// Whether `key` waits for its children before opening.
    pub fn is_loading(&self, key: &K) -> bool {
        self.rows
            .iter()
            .any(|r| r.loading && r.key.as_ref() == Some(key))
    }

    /// Cancels the pending opens under `key` (a collapsed ancestor): their
    /// loads still fill the cache but nothing opens by itself later.
    fn cancel_pending_below(&mut self, key: &K) {
        let mut stack = vec![key.clone()];
        while let Some(k) = stack.pop() {
            let Some(node) = self.nodes.get(&k) else {
                continue;
            };
            stack.extend(node.children.iter().cloned());
            if node.kind == (NodeKind::Branch { loaded: false })
                && !self.placeholders.contains_key(&Some(k.clone()))
            {
                self.expanded.remove(&k);
            }
        }
    }

    pub fn toggle_expanded(&mut self, key: &K) -> bool {
        if self.expanded.contains(key) {
            self.collapse(key)
        } else {
            self.expand(key)
        }
    }

    /// Expands `key` and every known branch below it.
    pub fn expand_recursive(&mut self, key: &K) -> bool {
        let mut changed = false;
        let mut stack = vec![key.clone()];
        while let Some(k) = stack.pop() {
            let Some(node) = self.nodes.get(&k) else {
                continue;
            };
            if node.kind.is_branch() {
                changed |= self.expanded.insert(k);
                stack.extend(node.children.iter().cloned());
            }
        }
        if changed {
            self.rebuild();
        }
        changed
    }

    /// Collapses `key` and every branch below it.
    pub fn collapse_recursive(&mut self, key: &K) -> bool {
        let mut changed = false;
        let mut stack = vec![key.clone()];
        while let Some(k) = stack.pop() {
            changed |= self.expanded.remove(&k);
            if let Some(node) = self.nodes.get(&k) {
                stack.extend(node.children.iter().cloned());
            }
        }
        if changed {
            self.rebuild();
            self.relocate_hidden_selection();
        }
        changed
    }

    /// Expands `key`'s siblings and itself (the `*` key).
    pub fn expand_siblings(&mut self, key: &K) -> bool {
        let siblings: Vec<K> = self.children(self.parent(key)).to_vec();
        let mut changed = false;
        for k in siblings {
            if self.can_expand(&k) {
                changed |= self.expanded.insert(k);
            }
        }
        if changed {
            self.rebuild();
        }
        changed
    }

    pub fn collapse_all(&mut self) -> bool {
        if self.expanded.is_empty() {
            return false;
        }
        self.expanded.clear();
        self.rebuild();
        self.relocate_hidden_selection();
        true
    }

    /// Expands the ancestors of `key`; the row it lands on.
    pub fn reveal(&mut self, key: &K) -> Option<usize> {
        let mut changed = false;
        let mut cur = self.parent(key).cloned();
        while let Some(p) = cur {
            changed |= self.expanded.insert(p.clone());
            cur = self.parent(&p).cloned();
        }
        if changed {
            self.rebuild();
        }
        self.row_index(key)
    }

    /// A collapsed ancestor takes over the selection of what it hides.
    fn relocate_hidden_selection(&mut self) {
        let before = self.selection.clone();
        let visible_ancestor = |model: &Self, key: &K| -> Option<K> {
            let mut cur = Some(key.clone());
            while let Some(k) = cur {
                if model.index.contains_key(&k) {
                    return Some(k);
                }
                cur = model.parent(&k).cloned();
            }
            None
        };
        let marked: Vec<K> = self.selection.marked.iter().cloned().collect();
        for k in marked {
            if !self.index.contains_key(&k) {
                self.selection.marked.remove(&k);
                if let Some(a) = visible_ancestor(self, &k)
                    && self.row_is_markable(&a)
                {
                    self.selection.marked.insert(a);
                }
            }
        }
        for slot in [0, 1] {
            let key = if slot == 0 {
                self.selection.cursor.clone()
            } else {
                self.selection.anchor.clone()
            };
            if let Some(k) = key
                && !self.index.contains_key(&k)
            {
                let new = visible_ancestor(self, &k);
                if slot == 0 {
                    self.selection.cursor = new;
                } else {
                    self.selection.anchor = new;
                }
            }
        }
        if before != self.selection {
            self.selection_revision += 1;
        }
        self.settle_folded_selection();
    }

    fn row_is_markable(&self, key: &K) -> bool {
        self.index
            .get(key)
            .and_then(|&i| self.rows.get(i))
            .is_some_and(TreeRow::is_markable)
    }

    // ---- Editing ---------------------------------------------------------

    /// Starts an inline edit. A create expands (and so may load) its parent.
    pub fn begin_edit(&mut self, target: EditTarget<K>) {
        if let EditTarget::Create {
            parent: Some(p), ..
        } = &target
        {
            self.reveal(p);
            self.expanded.insert(p.clone());
        }
        if let EditTarget::Rename(k) = &target {
            self.reveal(k);
        }
        self.edit = Some(target);
        self.rebuild();
    }

    pub fn end_edit(&mut self) -> Option<EditTarget<K>> {
        let target = self.edit.take();
        if target.is_some() {
            self.rebuild();
        }
        target
    }

    // ---- Flattening ------------------------------------------------------

    fn rebuild(&mut self) {
        if self.batching {
            return;
        }
        let mut out = Flatten {
            model: self,
            rows: Vec::new(),
            index: HashMap::new(),
            wanted: Vec::new(),
        };
        out.level(None, &self.roots, 0, None);
        let Flatten {
            rows,
            index,
            wanted,
            ..
        } = out;
        self.rows = rows;
        self.index = index;
        for key in wanted {
            if self.requested.insert(key.clone()) {
                self.load_requests.push(key);
            }
        }
        self.revision += 1;
        self.settle_folded_selection();
    }

    /// A folder that folded into a longer row hands its selection to the
    /// row's own (innermost) folder, which is what the row acts on.
    fn settle_folded_selection(&mut self) {
        if !self.fold {
            return;
        }
        let row_key = |key: &K| -> K {
            self.index
                .get(key)
                .and_then(|&ix| self.rows[ix].key.clone())
                .unwrap_or_else(|| key.clone())
        };
        let next = Selection {
            cursor: self.selection.cursor.as_ref().map(row_key),
            anchor: self.selection.anchor.as_ref().map(row_key),
            marked: self.selection.marked.iter().map(row_key).collect(),
        };
        self.set_selection(next);
    }

    // ---- Selection -------------------------------------------------------

    pub fn selection(&self) -> &Selection<K> {
        &self.selection
    }

    pub fn cursor(&self) -> Option<&K> {
        self.selection.cursor.as_ref()
    }

    pub fn is_marked(&self, key: &K) -> bool {
        self.selection.marked.contains(key)
    }

    /// The marked rows in order, or the cursor row alone.
    pub fn selected_keys(&self) -> Vec<K> {
        if self.selection.marked.is_empty() {
            return self.selection.cursor.iter().cloned().collect();
        }
        self.rows
            .iter()
            .filter_map(|r| r.key.as_ref())
            .filter(|k| self.selection.marked.contains(k))
            .cloned()
            .collect()
    }

    /// What dragging `dragged` carries: the marked set if it is part of it.
    pub fn drag_items(&self, dragged: &K) -> Vec<K> {
        if self.selection.marked.contains(dragged) {
            self.selected_keys()
        } else {
            vec![dragged.clone()]
        }
    }

    fn set_selection(&mut self, selection: Selection<K>) -> bool {
        if self.selection == selection {
            return false;
        }
        self.selection = selection;
        self.selection_revision += 1;
        true
    }

    /// A plain click: the cursor and anchor go here, marks clear.
    pub fn select(&mut self, key: &K) -> bool {
        if !self.index.contains_key(key) {
            return false;
        }
        let before = self.selection_revision;
        self.set_selection(Selection {
            cursor: Some(key.clone()),
            anchor: Some(key.clone()),
            marked: HashSet::new(),
        });
        self.settle_folded_selection();
        self.selection_revision != before
    }

    /// Ctrl/Cmd+click: adds or removes a row, starting from the cursor row.
    pub fn toggle_mark(&mut self, key: &K) -> bool {
        if !self.row_is_markable(key) {
            return false;
        }
        let mut next = self.selection.clone();
        if next.marked.is_empty()
            && let Some(c) = &next.cursor
            && c != key
            && self.row_is_markable(c)
        {
            next.marked.insert(c.clone());
        }
        if !next.marked.remove(key) {
            next.marked.insert(key.clone());
        }
        next.cursor = Some(key.clone());
        next.anchor = Some(key.clone());
        self.set_selection(next)
    }

    /// Shift+click: marks the rows from the anchor to `key`.
    pub fn select_range(&mut self, key: &K) -> bool {
        let Some(&to) = self.index.get(key) else {
            return false;
        };
        let anchor = self
            .selection
            .anchor
            .clone()
            .or(self.selection.cursor.clone());
        let Some(from) = anchor.as_ref().and_then(|a| self.index.get(a).copied()) else {
            return self.select(key);
        };
        let (lo, hi) = if from <= to { (from, to) } else { (to, from) };
        let marked: HashSet<K> = self.rows[lo..=hi]
            .iter()
            .filter(|r| r.is_markable())
            .filter_map(|r| r.key.clone())
            .collect();
        self.set_selection(Selection {
            cursor: Some(key.clone()),
            anchor,
            marked,
        })
    }

    pub fn select_all(&mut self) -> bool {
        let marked: HashSet<K> = self
            .rows
            .iter()
            .filter(|r| r.is_markable())
            .filter_map(|r| r.key.clone())
            .collect();
        let first = self.rows.iter().find_map(|r| r.key.clone());
        let mut next = self.selection.clone();
        next.marked = marked;
        if next.cursor.is_none() {
            next.cursor = first.clone();
            next.anchor = first;
        }
        self.set_selection(next)
    }

    /// Escape: clears the marks (the cursor stays).
    pub fn clear_marks(&mut self) -> bool {
        if self.selection.marked.is_empty() {
            return false;
        }
        let mut next = self.selection.clone();
        next.marked.clear();
        self.set_selection(next)
    }

    /// Drops the cursor and the marks.
    pub fn clear_selection(&mut self) -> bool {
        self.set_selection(Selection::default())
    }

    // ---- Navigation ------------------------------------------------------

    fn selectable_from(&self, mut ix: usize, forward: bool) -> Option<usize> {
        loop {
            if self.rows.get(ix)?.is_selectable() {
                return Some(ix);
            }
            if forward {
                ix += 1;
            } else {
                ix = ix.checked_sub(1)?;
            }
        }
    }

    /// Moves the cursor; with `extend` it grows the marked range from the
    /// anchor (Shift+arrow). `page` is how many rows a page moves.
    pub fn navigate(&mut self, movement: Move, page: usize, extend: bool) -> bool {
        if self.rows.is_empty() {
            return false;
        }
        let last = self.rows.len() - 1;
        let current = self.cursor().and_then(|k| self.row_index(k));
        let page = page.max(1);
        let target = match (movement, current) {
            (Move::First, _) => self.selectable_from(0, true),
            (Move::Last, _) => self.selectable_from(last, false),
            (Move::Next, None)
            | (Move::PageDown, None)
            | (Move::Previous, None)
            | (Move::PageUp, None) => self.selectable_from(0, true),
            (Move::Next, Some(c)) => self.selectable_from(c + 1, true).or(Some(c)),
            (Move::Previous, Some(c)) => c
                .checked_sub(1)
                .and_then(|p| self.selectable_from(p, false))
                .or(Some(c)),
            (Move::PageDown, Some(c)) => {
                let to = (c + page).min(last);
                self.selectable_from(to, false)
                    .filter(|&i| i >= c)
                    .or_else(|| self.selectable_from(to, true))
                    .or(Some(c))
            }
            (Move::PageUp, Some(c)) => {
                let to = c.saturating_sub(page);
                self.selectable_from(to, true)
                    .filter(|&i| i <= c)
                    .or_else(|| self.selectable_from(to, false))
                    .or(Some(c))
            }
        };
        let Some(key) = target.and_then(|i| self.rows[i].key.clone()) else {
            return false;
        };
        if extend {
            if self.selection.anchor.is_none() {
                self.selection.anchor = self.selection.cursor.clone();
            }
            self.select_range(&key)
        } else {
            self.select(&key)
        }
    }

    /// Left: collapse the cursor's branch, else go to its parent.
    pub fn collapse_or_parent(&mut self) -> bool {
        let Some(ix) = self.cursor().and_then(|k| self.row_index(k)) else {
            return false;
        };
        let row = &self.rows[ix];
        if row.is_branch()
            && (row.expanded || row.loading)
            && let Some(key) = row.key.clone()
        {
            return self.collapse(&key);
        }
        match row.parent.and_then(|p| self.rows[p].key.clone()) {
            Some(parent) => self.select(&parent),
            None => false,
        }
    }

    /// Right: expand the cursor's branch, else go to its first child.
    pub fn expand_or_first_child(&mut self) -> bool {
        let Some(ix) = self.cursor().and_then(|k| self.row_index(k)) else {
            return false;
        };
        let row = &self.rows[ix];
        if !row.is_branch() {
            return false;
        }
        let Some(key) = row.key.clone() else {
            return false;
        };
        if !row.expanded {
            return self.expand(&key);
        }
        match self.rows.get(ix + 1).filter(|_| row.end > ix + 1) {
            Some(child) if child.is_selectable() => {
                let k = child.key.clone().expect("selectable");
                self.select(&k)
            }
            _ => false,
        }
    }

    // ---- Typeahead -------------------------------------------------------

    /// Appends typed text and jumps to the next row whose name starts with
    /// the buffer; one repeated character cycles through the rows starting
    /// with it. The buffer resets [`TYPEAHEAD_RESET_MS`] after the last key.
    /// `now_ms` is any monotonic clock, in milliseconds.
    pub fn typeahead(&mut self, text: &str, now_ms: u64) -> bool {
        if self
            .typeahead
            .last_ms
            .is_none_or(|t| now_ms.saturating_sub(t) > TYPEAHEAD_RESET_MS)
        {
            self.typeahead.buffer.clear();
        }
        self.typeahead.last_ms = Some(now_ms);
        self.typeahead.buffer.push_str(text);
        let query = self.typeahead.buffer.to_lowercase();
        let Some(first) = query.chars().next() else {
            return false;
        };
        if self.rows.is_empty() {
            return false;
        }
        let cycling = query.chars().all(|c| c == first);
        let prefix: String = if cycling { first.to_string() } else { query };
        let current = self.cursor().and_then(|k| self.row_index(k));
        let n = self.rows.len();
        let start = match current {
            None => 0,
            Some(c) if cycling => c + 1,
            Some(c) => c,
        };
        for offset in 0..n {
            let row = &self.rows[(start + offset) % n];
            let Some(key) = &row.key else { continue };
            let matches = row
                .folded
                .iter()
                .map(|s| &s.label)
                .chain([&row.label])
                .any(|name| name.to_lowercase().starts_with(&prefix));
            if matches {
                let key = key.clone();
                return self.select(&key);
            }
        }
        false
    }

    /// Forgets the typeahead buffer.
    pub fn reset_typeahead(&mut self) {
        self.typeahead = Typeahead::default();
    }

    // ---- Derived rows ----------------------------------------------------

    /// Row indices of the ancestors of `row`, outermost first, at most `cap`
    /// of them (the innermost ones).
    pub fn ancestors(&self, row: usize, cap: usize) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut cur = self.rows.get(row).and_then(|r| r.parent);
        while let Some(p) = cur {
            chain.push(p);
            cur = self.rows[p].parent;
        }
        chain.reverse();
        if chain.len() > cap {
            chain.drain(..chain.len() - cap);
        }
        chain
    }

    /// The branch whose indent guide is highlighted: the cursor's own row
    /// if it is an open branch, else its parent.
    pub fn active_folder_row(&self) -> Option<usize> {
        let ix = self.cursor().and_then(|k| self.row_index(k))?;
        let row = &self.rows[ix];
        if row.is_branch() && row.expanded {
            Some(ix)
        } else {
            row.parent
        }
    }
}

/// Selects the stem of a file name for renaming: everything before the last
/// dot, unless the dot starts the name (`.gitignore`) or there is none.
pub fn stem_len(name: &str) -> usize {
    match name.rfind('.') {
        Some(dot) if dot > 0 => dot,
        _ => name.len(),
    }
}

struct Flatten<'a, K: TreeKey> {
    model: &'a TreeModel<K>,
    rows: Vec<TreeRow<K>>,
    index: HashMap<K, usize>,
    wanted: Vec<K>,
}

impl<K: TreeKey> Flatten<'_, K> {
    fn level(
        &mut self,
        parent: Option<&K>,
        children: &[K],
        depth: usize,
        parent_row: Option<usize>,
    ) {
        let model = self.model;
        let create = match &model.edit {
            Some(EditTarget::Create { parent: p, branch }) if p.as_ref() == parent => Some(*branch),
            _ => None,
        };
        let total = children.len() + usize::from(create.is_some());
        if let Some(branch) = create {
            let ix = self.rows.len();
            self.rows.push(TreeRow {
                key: None,
                kind: RowKind::Create {
                    parent: parent.cloned(),
                    branch,
                },
                label: Arc::from(""),
                folded: Vec::new(),
                depth,
                expanded: false,
                loading: false,
                editing: true,
                parent: parent_row,
                end: ix + 1,
                last_sibling: total == 1,
            });
        }
        if children.is_empty()
            && let Some(placeholder) = model.placeholders.get(&parent.cloned())
        {
            self.placeholder(parent, placeholder.clone(), depth, parent_row);
        }
        for (i, key) in children.iter().enumerate() {
            let last = i + 1 == children.len();
            self.node(key, depth, parent_row, last);
        }
    }

    fn placeholder(
        &mut self,
        parent: Option<&K>,
        placeholder: Placeholder,
        depth: usize,
        parent_row: Option<usize>,
    ) {
        let ix = self.rows.len();
        self.rows.push(TreeRow {
            key: None,
            kind: RowKind::Placeholder {
                parent: parent.cloned(),
                placeholder,
            },
            label: Arc::from(""),
            folded: Vec::new(),
            depth,
            expanded: false,
            loading: false,
            editing: false,
            parent: parent_row,
            end: ix + 1,
            last_sibling: true,
        });
    }

    /// The chain of single-child folders starting at `first`.
    fn chain(&self, first: &K) -> Vec<K> {
        let model = self.model;
        let mut chain = vec![first.clone()];
        if !model.fold {
            return chain;
        }
        let mut cur = first;
        loop {
            let node = &model.nodes[cur];
            if !matches!(node.kind, NodeKind::Branch { loaded: true })
                || !model.expanded.contains(cur)
                || node.children.len() != 1
                || model.edit == Some(EditTarget::Rename(cur.clone()))
                || matches!(&model.edit, Some(EditTarget::Create { parent: Some(p), .. }) if p == cur)
                || model.placeholders.contains_key(&Some(cur.clone()))
            {
                break;
            }
            let next = &node.children[0];
            if !matches!(model.nodes[next].kind, NodeKind::Branch { .. })
                || model.edit == Some(EditTarget::Rename(next.clone()))
            {
                break;
            }
            chain.push(next.clone());
            cur = next;
        }
        chain
    }

    fn node(&mut self, key: &K, depth: usize, parent_row: Option<usize>, last_sibling: bool) {
        let model = self.model;
        let chain = self.chain(key);
        let ix = self.rows.len();
        let leaf = chain.last().expect("non-empty chain").clone();
        let node = &model.nodes[&leaf];
        for k in &chain {
            self.index.insert(k.clone(), ix);
        }
        let folded = chain[..chain.len() - 1]
            .iter()
            .map(|k| FoldedSegment {
                key: k.clone(),
                label: model.nodes[k].label.clone(),
            })
            .collect();
        // Asked to open, nothing there yet and nothing to show instead (an
        // error or an explicit placeholder): wait closed rather than show a
        // row that is replaced by the children a moment later.
        let loading = node.kind == (NodeKind::Branch { loaded: false })
            && model.expanded.contains(&leaf)
            && !model.placeholders.contains_key(&Some(leaf.clone()));
        if loading {
            self.wanted.push(leaf.clone());
        }
        let expanded = node.kind.is_branch() && model.expanded.contains(&leaf) && !loading;
        self.rows.push(TreeRow {
            key: Some(leaf.clone()),
            kind: match node.kind {
                NodeKind::Leaf => RowKind::Leaf,
                NodeKind::Branch { .. } => RowKind::Branch,
                NodeKind::Section => RowKind::Section,
            },
            label: node.label.clone(),
            folded,
            depth,
            expanded,
            loading,
            editing: model.edit == Some(EditTarget::Rename(leaf.clone())),
            parent: parent_row,
            end: ix + 1,
            last_sibling,
        });
        if expanded {
            let child_depth = if node.kind == NodeKind::Section {
                depth
            } else {
                depth + 1
            };
            match node.kind {
                NodeKind::Branch { loaded: false } => {
                    if let Some(p) = model.placeholders.get(&Some(leaf.clone())) {
                        self.placeholder(Some(&leaf), p.clone(), child_depth, Some(ix));
                    }
                }
                _ => self.level(Some(&leaf), &node.children, child_depth, Some(ix)),
            }
            self.rows[ix].end = self.rows.len();
        }
    }
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
