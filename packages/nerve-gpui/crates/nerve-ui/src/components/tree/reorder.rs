//! Opt-in reordering (the web's `panel-reorder.ts`): where a dragged or
//! keyboard-moved row lands relative to a target row. The tree reports
//! [`TreeEvent::Reorder`](super::TreeEvent::Reorder); the consumer owns the
//! data and applies the move.

use std::collections::HashSet;
use std::rc::Rc;

use super::model::{NodeKind, TreeKey, TreeModel};

/// Where moved rows land relative to the target row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderZone {
    Before,
    /// As the last children of the target, which can contain rows.
    Inside,
    After,
}

/// Keyboard moves: among siblings, into the previous sibling, out of the parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderKey {
    Up,
    Down,
    In,
    Out,
}

type CanDrag<K> = Rc<dyn Fn(&K) -> bool>;
type Sources<K> = Rc<dyn Fn(&K) -> Vec<K>>;
type CanReorder<K> = Rc<dyn Fn(&[K], Option<&K>, ReorderZone) -> bool>;

/// Reordering for a tree: pass to `TreeView::reorder`.
///
/// Mouse: drag a row onto the top or bottom edge of another row (`Before`,
/// `After`), onto the middle of a row that can contain rows (`Inside`;
/// containers use quarter, half, quarter), or onto the empty area below the
/// rows (`target` is `None`, zone `Inside`: the top level). Dropping after an
/// expanded container with children is reported as before its first child.
///
/// Keyboard: Alt+Up/Down move among siblings, Alt+Right into the previous
/// sibling container, Alt+Left out after the parent. A multi-selection moves
/// together.
#[derive(Clone)]
pub struct ReorderConfig<K> {
    pub(super) can_drag: CanDrag<K>,
    pub(super) sources: Option<Sources<K>>,
    pub(super) can_drop: CanReorder<K>,
}

impl<K: TreeKey> ReorderConfig<K> {
    /// `can_drop(sources, target, zone)` says whether the placement is valid;
    /// an invalid one shows no indicator and drops nothing.
    pub fn new(can_drop: impl Fn(&[K], Option<&K>, ReorderZone) -> bool + 'static) -> Self {
        Self {
            can_drag: Rc::new(|_| true),
            sources: None,
            can_drop: Rc::new(can_drop),
        }
    }

    /// Which rows can be dragged or moved (default: all).
    pub fn can_drag(mut self, f: impl Fn(&K) -> bool + 'static) -> Self {
        self.can_drag = Rc::new(f);
        self
    }

    /// The rows that move together when `key` is dragged (default: the marked
    /// rows when `key` is one of them, else `key`).
    pub fn sources(mut self, f: impl Fn(&K) -> Vec<K> + 'static) -> Self {
        self.sources = Some(Rc::new(f));
        self
    }
}

/// Pointer position within a row (0 top, 1 bottom) to a drop zone.
pub fn zone_from_ratio(ratio: f32, can_contain: bool) -> ReorderZone {
    if can_contain {
        if ratio < 0.25 {
            ReorderZone::Before
        } else if ratio > 0.75 {
            ReorderZone::After
        } else {
            ReorderZone::Inside
        }
    } else if ratio < 0.5 {
        ReorderZone::Before
    } else {
        ReorderZone::After
    }
}

impl<K: TreeKey> TreeModel<K> {
    /// Rows can be dropped inside this node.
    pub fn can_contain(&self, key: &K) -> bool {
        matches!(self.kind(key), Some(NodeKind::Branch { .. }))
    }

    /// The slot below an open container is its first child, so `After` an
    /// expanded container with children is `Before` that first child.
    pub fn normalize_drop(&self, key: &K, zone: ReorderZone) -> (K, ReorderZone) {
        if zone == ReorderZone::After
            && self.can_contain(key)
            && self.is_expanded(key)
            && let Some(first) = self.children(Some(key)).first()
        {
            return (first.clone(), ReorderZone::Before);
        }
        (key.clone(), zone)
    }

    /// The target and zone of a keyboard move of `key`, skipping the rows in
    /// `moving` (they move along). `None` when the move is impossible.
    pub fn key_drop(
        &self,
        key: &K,
        movement: ReorderKey,
        moving: &HashSet<K>,
    ) -> Option<(K, ReorderZone)> {
        let parent = self.parent(key);
        let siblings = self.children(parent);
        let at = siblings.iter().position(|k| k == key)?;
        let movable = |k: &&K| {
            !moving.contains(*k)
                && matches!(self.kind(k), Some(NodeKind::Leaf | NodeKind::Branch { .. }))
        };
        match movement {
            ReorderKey::Up => siblings[..at]
                .iter()
                .rev()
                .find(movable)
                .map(|k| (k.clone(), ReorderZone::Before)),
            ReorderKey::Down => siblings[at + 1..]
                .iter()
                .find(movable)
                .map(|k| (k.clone(), ReorderZone::After)),
            ReorderKey::In => siblings[..at]
                .iter()
                .rev()
                .find(movable)
                .filter(|k| self.can_contain(k))
                .map(|k| (k.clone(), ReorderZone::Inside)),
            ReorderKey::Out => parent
                .filter(|p| !moving.contains(*p))
                .map(|p| (p.clone(), ReorderZone::After)),
        }
    }
}

#[cfg(test)]
#[path = "tests/reorder.rs"]
mod tests;
