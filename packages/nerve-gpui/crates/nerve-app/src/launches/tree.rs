//! The launch catalog as one mixed tree of folders and saved launches, and
//! the planning of moves in it: a port of the web's `launch-tree.ts`.

use std::collections::{HashMap, HashSet};

use super::projection::DefinitionEntry;
use super::types::{EntryKind, EntryRef, LaunchFolder};

#[derive(Clone, Debug, PartialEq)]
pub enum TreeNode {
    Folder {
        folder: LaunchFolder,
        parent_id: Option<String>,
        children: Vec<TreeNode>,
        /// Distinct definitions below this folder with at least one active run.
        active_count: usize,
    },
    Definition {
        entry: Box<DefinitionEntry>,
        parent_id: Option<String>,
    },
}

impl TreeNode {
    pub fn id(&self) -> &str {
        match self {
            Self::Folder { folder, .. } => &folder.id,
            Self::Definition { entry, .. } => &entry.definition.id,
        }
    }

    pub fn kind(&self) -> EntryKind {
        match self {
            Self::Folder { .. } => EntryKind::Folder,
            Self::Definition { .. } => EntryKind::Definition,
        }
    }

    pub fn parent_id(&self) -> Option<&str> {
        match self {
            Self::Folder { parent_id, .. } | Self::Definition { parent_id, .. } => {
                parent_id.as_deref()
            }
        }
    }

    pub fn entry_ref(&self) -> EntryRef {
        EntryRef {
            kind: self.kind(),
            id: self.id().to_string(),
        }
    }

    pub fn children(&self) -> &[TreeNode] {
        match self {
            Self::Folder { children, .. } => children,
            Self::Definition { .. } => &[],
        }
    }
}

/// Where a move lands relative to the target; no target means the top level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropZone {
    Before,
    After,
    Inside,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovePlan {
    pub destination_folder_id: Option<String>,
    /// The anchor every entry is placed before (in order); `None` appends.
    pub before_sibling: Option<EntryRef>,
    /// Entries to move, in tree order, without ones that travel inside a
    /// moved folder.
    pub entries: Vec<EntryRef>,
    /// The entries would land exactly where they already are.
    pub noop: bool,
}

struct Item<'a> {
    order: i64,
    id: &'a str,
    folder: Option<&'a LaunchFolder>,
    entry: Option<&'a DefinitionEntry>,
}

/// Builds the single mixed sibling list per parent from persisted placement.
/// An unknown parent falls back to the top level, so a record never
/// disappears.
pub fn build_launch_tree(folders: &[LaunchFolder], entries: &[DefinitionEntry]) -> Vec<TreeNode> {
    let folder_ids: HashSet<&str> = folders.iter().map(|f| f.id.as_str()).collect();
    let parent_of = |parent: Option<&'_ String>| -> Option<String> {
        parent.filter(|p| folder_ids.contains(p.as_str())).cloned()
    };
    let mut groups: HashMap<Option<String>, Vec<Item>> = HashMap::new();
    for folder in folders {
        groups
            .entry(parent_of(folder.parent_folder_id.as_ref()))
            .or_default()
            .push(Item {
                order: folder.order,
                id: &folder.id,
                folder: Some(folder),
                entry: None,
            });
    }
    for entry in entries {
        groups
            .entry(parent_of(entry.definition.parent_folder_id.as_ref()))
            .or_default()
            .push(Item {
                order: entry.definition.order,
                id: &entry.definition.id,
                folder: None,
                entry: Some(entry),
            });
    }
    for list in groups.values_mut() {
        list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(b.id)));
    }

    fn build(
        parent: Option<String>,
        groups: &HashMap<Option<String>, Vec<Item>>,
        visiting: &mut HashSet<String>,
    ) -> Vec<TreeNode> {
        let mut nodes = Vec::new();
        for item in groups.get(&parent).map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(entry) = item.entry {
                nodes.push(TreeNode::Definition {
                    entry: Box::new(entry.clone()),
                    parent_id: parent.clone(),
                });
                continue;
            }
            let Some(folder) = item.folder else { continue };
            if !visiting.insert(item.id.to_string()) {
                continue;
            }
            let children = build(Some(item.id.to_string()), groups, visiting);
            visiting.remove(item.id);
            let active_count = children
                .iter()
                .map(|child| match child {
                    TreeNode::Folder { active_count, .. } => *active_count,
                    TreeNode::Definition { entry, .. } => {
                        usize::from(!entry.active_runs.is_empty())
                    }
                })
                .sum();
            nodes.push(TreeNode::Folder {
                folder: folder.clone(),
                parent_id: parent.clone(),
                children,
                active_count,
            });
        }
        nodes
    }
    build(None, &groups, &mut HashSet::new())
}

/// Every node in tree order (parents before children).
pub fn flatten_launch_tree(nodes: &[TreeNode]) -> Vec<&TreeNode> {
    let mut out = Vec::new();
    for node in nodes {
        out.push(node);
        out.extend(flatten_launch_tree(node.children()));
    }
    out
}

pub fn index_launch_tree(nodes: &[TreeNode]) -> HashMap<EntryRef, &TreeNode> {
    flatten_launch_tree(nodes)
        .into_iter()
        .map(|node| (node.entry_ref(), node))
        .collect()
}

pub fn siblings_of<'a>(nodes: &'a [TreeNode], parent_id: Option<&str>) -> &'a [TreeNode] {
    let Some(parent_id) = parent_id else {
        return nodes;
    };
    match index_launch_tree(nodes).get(&EntryRef::folder(parent_id)) {
        Some(TreeNode::Folder { children, .. }) => children,
        _ => &[],
    }
}

/// Folder ids at or below `folder_id`.
pub fn folder_subtree_ids(nodes: &[TreeNode], folder_id: &str) -> HashSet<String> {
    let mut ids = HashSet::new();
    fn visit(node: &TreeNode, ids: &mut HashSet<String>) {
        if let TreeNode::Folder {
            folder, children, ..
        } = node
        {
            ids.insert(folder.id.clone());
            children.iter().for_each(|child| visit(child, ids));
        }
    }
    if let Some(root) = index_launch_tree(nodes).get(&EntryRef::folder(folder_id)) {
        visit(root, &mut ids);
    }
    ids
}

/// Resolves a placement of entries into move requests, or `None` when it is
/// invalid (the target is among the moved entries, a folder goes into its own
/// subtree). Entries are moved one by one before the same anchor, which keeps
/// their order.
pub fn plan_launch_moves(
    nodes: &[TreeNode],
    dragged: &[EntryRef],
    target: Option<&EntryRef>,
    zone: DropZone,
) -> Option<MovePlan> {
    let index = index_launch_tree(nodes);
    let dragged_keys: HashSet<&EntryRef> = dragged.iter().collect();
    // A selected folder carries its selected descendants with it.
    let has_moved_ancestor = |node: &TreeNode| -> bool {
        let mut parent = node.parent_id();
        while let Some(id) = parent {
            let key = EntryRef::folder(id);
            if dragged_keys.contains(&key) {
                return true;
            }
            parent = index.get(&key).and_then(|n| n.parent_id());
        }
        false
    };
    let sources: Vec<&TreeNode> = flatten_launch_tree(nodes)
        .into_iter()
        .filter(|node| dragged_keys.contains(&node.entry_ref()) && !has_moved_ancestor(node))
        .collect();
    if sources.is_empty() {
        return None;
    }
    let source_refs: HashSet<EntryRef> = sources.iter().map(|n| n.entry_ref()).collect();

    let target_node = target.and_then(|t| index.get(t).copied());
    let destination: Option<String> = match target {
        None => None,
        Some(target) => {
            let node = target_node?;
            if dragged_keys.contains(target) {
                return None;
            }
            if zone == DropZone::Inside {
                if node.kind() != EntryKind::Folder {
                    return None;
                }
                Some(node.id().to_string())
            } else {
                node.parent_id().map(str::to_string)
            }
        }
    };

    if let Some(destination) = &destination {
        for source in &sources {
            if source.kind() == EntryKind::Folder
                && folder_subtree_ids(nodes, source.id()).contains(destination)
            {
                return None;
            }
        }
    }

    let original: Vec<&TreeNode> = siblings_of(nodes, destination.as_deref()).iter().collect();
    let remaining: Vec<&TreeNode> = original
        .iter()
        .copied()
        .filter(|node| !source_refs.contains(&node.entry_ref()))
        .collect();
    let mut insert_at = remaining.len();
    if let (Some(target_node), true) = (target_node, zone != DropZone::Inside) {
        let at = remaining
            .iter()
            .position(|node| node.entry_ref() == target_node.entry_ref())?;
        insert_at = if zone == DropZone::Before { at } else { at + 1 };
    }
    let next = remaining.get(insert_at).map(|n| n.entry_ref());
    let result: Vec<EntryRef> = remaining[..insert_at]
        .iter()
        .chain(sources.iter())
        .chain(remaining[insert_at..].iter())
        .map(|n| n.entry_ref())
        .collect();
    let original_refs: Vec<EntryRef> = original.iter().map(|n| n.entry_ref()).collect();
    Some(MovePlan {
        destination_folder_id: destination.clone(),
        before_sibling: next,
        entries: sources.iter().map(|n| n.entry_ref()).collect(),
        noop: sources
            .iter()
            .all(|n| n.parent_id() == destination.as_deref())
            && result == original_refs,
    })
}

/// The placement of a one-slot keyboard or menu move within the current parent.
pub fn launch_step_target(
    nodes: &[TreeNode],
    entry: &EntryRef,
    up: bool,
) -> Option<(EntryRef, DropZone)> {
    let index = index_launch_tree(nodes);
    let node = *index.get(entry)?;
    let siblings = siblings_of(nodes, node.parent_id());
    let at = siblings.iter().position(|n| n.entry_ref() == *entry)?;
    let neighbour = if up {
        at.checked_sub(1).and_then(|i| siblings.get(i))
    } else {
        siblings.get(at + 1)
    }?;
    Some((
        neighbour.entry_ref(),
        if up {
            DropZone::Before
        } else {
            DropZone::After
        },
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderOption {
    pub id: String,
    /// The full path, such as `Apps / Web`.
    pub label: String,
}

/// Every folder in tree order, optionally without one folder's subtree.
pub fn launch_folder_options(
    nodes: &[TreeNode],
    exclude_subtree_of: Option<&str>,
) -> Vec<FolderOption> {
    fn visit(
        nodes: &[TreeNode],
        path: &[String],
        exclude: Option<&str>,
        out: &mut Vec<FolderOption>,
    ) {
        for node in nodes {
            let TreeNode::Folder {
                folder, children, ..
            } = node
            else {
                continue;
            };
            if Some(folder.id.as_str()) == exclude {
                continue;
            }
            let mut trail = path.to_vec();
            trail.push(folder.label.clone());
            out.push(FolderOption {
                id: folder.id.clone(),
                label: trail.join(" / "),
            });
            visit(children, &trail, exclude, out);
        }
    }
    let mut out = Vec::new();
    visit(nodes, &[], exclude_subtree_of, &mut out);
    out
}

#[cfg(test)]
#[path = "tests/tree.rs"]
mod tests;
