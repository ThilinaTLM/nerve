//! The tree's key actions. They live under the `TreeView` key context (and
//! only while no inline edit is open), so they can be rebound; consumers add
//! their own actions in their own context, such as `FilesPanel`.

use gpui::{App, KeyBinding, actions};

/// The key context of a focused tree. While an inline edit is open it also
/// carries [`EDITING_CONTEXT`].
pub const KEY_CONTEXT: &str = "TreeView";
pub const EDITING_CONTEXT: &str = "editing";

actions!(
    tree_view,
    [
        SelectNext,
        SelectPrevious,
        SelectPageDown,
        SelectPageUp,
        SelectFirst,
        SelectLast,
        ExtendNext,
        ExtendPrevious,
        ExtendFirst,
        ExtendLast,
        /// Left: collapse, else go to the parent.
        CollapseOrParent,
        /// Right: expand, else go to the first child.
        ExpandOrFirstChild,
        ExpandRecursive,
        CollapseRecursive,
        /// `*`: expand the cursor row's siblings.
        ExpandSiblings,
        SelectAll,
        /// Escape: clear the marked rows.
        ClearSelection,
        ToggleMark,
        /// Enter: open the cursor row, or toggle a folder.
        Confirm,
        /// Mod+Enter: the secondary open.
        ConfirmSecondary,
        ShowContextMenu,
        /// Alt+arrows, only in a tree with reordering: move the row among
        /// its siblings, into the previous sibling, or out of its parent.
        ReorderUp,
        ReorderDown,
        ReorderIn,
        ReorderOut,
    ]
);

/// Binds the tree's keys. Call once at startup, next to the app's own
/// `bind_keys`.
pub fn bind_keys(cx: &mut App) {
    let ctx = Some("TreeView && !editing");
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, ctx),
        KeyBinding::new("up", SelectPrevious, ctx),
        KeyBinding::new("pagedown", SelectPageDown, ctx),
        KeyBinding::new("pageup", SelectPageUp, ctx),
        KeyBinding::new("home", SelectFirst, ctx),
        KeyBinding::new("end", SelectLast, ctx),
        KeyBinding::new("shift-down", ExtendNext, ctx),
        KeyBinding::new("shift-up", ExtendPrevious, ctx),
        KeyBinding::new("shift-home", ExtendFirst, ctx),
        KeyBinding::new("shift-end", ExtendLast, ctx),
        KeyBinding::new("left", CollapseOrParent, ctx),
        KeyBinding::new("right", ExpandOrFirstChild, ctx),
        KeyBinding::new("alt-right", ExpandRecursive, ctx),
        KeyBinding::new("alt-left", CollapseRecursive, ctx),
        KeyBinding::new("*", ExpandSiblings, ctx),
        KeyBinding::new(secondary!("a"), SelectAll, ctx),
        KeyBinding::new("escape", ClearSelection, ctx),
        KeyBinding::new(secondary!("space"), ToggleMark, ctx),
        KeyBinding::new("enter", Confirm, ctx),
        KeyBinding::new(secondary!("enter"), ConfirmSecondary, ctx),
        KeyBinding::new("shift-f10", ShowContextMenu, ctx),
        KeyBinding::new("menu", ShowContextMenu, ctx),
        KeyBinding::new("contextmenu", ShowContextMenu, ctx),
    ]);
    // Later and more specific than the recursive expand above, which they
    // replace in a tree with reordering.
    let reorder = Some("TreeView && reorder && !editing");
    cx.bind_keys([
        KeyBinding::new("alt-up", ReorderUp, reorder),
        KeyBinding::new("alt-down", ReorderDown, reorder),
        KeyBinding::new("alt-right", ReorderIn, reorder),
        KeyBinding::new("alt-left", ReorderOut, reorder),
    ]);
}
