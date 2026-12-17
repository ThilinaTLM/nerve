//! Where panels live: three docks (left, right, bottom), each an ordered set
//! of panel ids with an active panel, an open flag and a size in rem. The
//! layout persists to `<config>/nerve-gpui/layout.json`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockSide {
    Left,
    Right,
    Bottom,
}

impl DockSide {
    pub const ALL: [DockSide; 3] = [DockSide::Left, DockSide::Right, DockSide::Bottom];

    pub fn label(self) -> &'static str {
        match self {
            DockSide::Left => "left",
            DockSide::Right => "right",
            DockSide::Bottom => "bottom",
        }
    }

    /// Default size in rem (width for the side docks, height for the bottom).
    pub fn default_size(self) -> f32 {
        match self {
            DockSide::Left => 17.5,
            DockSide::Right => 20.,
            DockSide::Bottom => 12.,
        }
    }

    /// Size limits in rem.
    pub fn limits(self) -> (f32, f32) {
        match self {
            DockSide::Left => (12.5, 32.),
            DockSide::Right => (14., 40.),
            DockSide::Bottom => (6., 30.),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DockState {
    pub panels: Vec<String>,
    pub active: Option<String>,
    pub open: bool,
    pub size: f32,
}

impl DockState {
    fn new(side: DockSide, open: bool) -> Self {
        Self {
            panels: Vec::new(),
            active: None,
            open,
            size: side.default_size(),
        }
    }

    /// Open and has something to show.
    pub fn visible(&self) -> bool {
        self.open && !self.panels.is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layout {
    pub left: DockState,
    pub right: DockState,
    pub bottom: DockState,
    /// Panels the user hid; they come back through a dock's `+`.
    pub hidden: Vec<String>,
    /// The UI size (rem in px) when zoomed away from the default.
    #[serde(default)]
    pub rem_size: Option<f32>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            left: DockState::new(DockSide::Left, true),
            right: DockState::new(DockSide::Right, true),
            bottom: DockState::new(DockSide::Bottom, false),
            hidden: Vec::new(),
            rem_size: None,
        }
    }
}

impl Layout {
    pub fn dock(&self, side: DockSide) -> &DockState {
        match side {
            DockSide::Left => &self.left,
            DockSide::Right => &self.right,
            DockSide::Bottom => &self.bottom,
        }
    }

    pub fn dock_mut(&mut self, side: DockSide) -> &mut DockState {
        match side {
            DockSide::Left => &mut self.left,
            DockSide::Right => &mut self.right,
            DockSide::Bottom => &mut self.bottom,
        }
    }

    pub fn side_of(&self, panel: &str) -> Option<DockSide> {
        DockSide::ALL
            .into_iter()
            .find(|&side| self.dock(side).panels.iter().any(|p| p == panel))
    }

    /// Makes the layout match the registered panels: drops unknown ids and
    /// places new panels in their default dock. `registered` is (id, side).
    pub fn reconcile(&mut self, registered: &[(&'static str, DockSide)]) {
        let known = |id: &String| registered.iter().any(|(r, _)| r == id);
        for side in DockSide::ALL {
            let dock = self.dock_mut(side);
            dock.panels.retain(known);
            if dock
                .active
                .as_ref()
                .is_some_and(|a| !dock.panels.contains(a))
            {
                dock.active = None;
            }
        }
        self.hidden.retain(known);
        for &(id, side) in registered {
            if self.side_of(id).is_none() && !self.hidden.iter().any(|h| h == id) {
                self.dock_mut(side).panels.push(id.to_string());
            }
        }
        for side in DockSide::ALL {
            let dock = self.dock_mut(side);
            if dock.active.is_none() {
                dock.active = dock.panels.first().cloned();
            }
        }
    }

    /// Moves `panel` into `side` at `index` (end when `None`), makes it the
    /// active panel there and opens the dock. Also un-hides it.
    pub fn move_panel(&mut self, panel: &str, side: DockSide, index: Option<usize>) {
        let mut index = index;
        if let Some(from) = self.side_of(panel) {
            let dock = self.dock_mut(from);
            let at = dock.panels.iter().position(|p| p == panel).unwrap();
            dock.panels.remove(at);
            if from == side {
                index = index.map(|i| if at < i { i - 1 } else { i });
            }
            if dock.active.as_deref() == Some(panel) {
                dock.active = dock
                    .panels
                    .get(at.min(dock.panels.len().saturating_sub(1)))
                    .cloned();
            }
        }
        self.hidden.retain(|h| h != panel);
        let dock = self.dock_mut(side);
        let index = index.unwrap_or(dock.panels.len()).min(dock.panels.len());
        dock.panels.insert(index, panel.to_string());
        dock.active = Some(panel.to_string());
        dock.open = true;
    }

    pub fn hide_panel(&mut self, panel: &str) {
        if let Some(side) = self.side_of(panel) {
            let dock = self.dock_mut(side);
            let at = dock.panels.iter().position(|p| p == panel).unwrap();
            dock.panels.remove(at);
            if dock.active.as_deref() == Some(panel) {
                dock.active = dock
                    .panels
                    .get(at.min(dock.panels.len().saturating_sub(1)))
                    .cloned();
            }
            self.hidden.push(panel.to_string());
        }
    }

    /// Moves a panel one step within its dock (`delta` −1 or +1).
    pub fn shift_panel(&mut self, panel: &str, delta: isize) {
        if let Some(side) = self.side_of(panel) {
            let dock = self.dock_mut(side);
            let at = dock.panels.iter().position(|p| p == panel).unwrap();
            let to = at as isize + delta;
            if to >= 0 && (to as usize) < dock.panels.len() {
                dock.panels.swap(at, to as usize);
            }
        }
    }

    pub fn load() -> Self {
        layout_path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = layout_path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_vec_pretty(self) {
            Ok(bytes) => {
                if let Err(e) = std::fs::write(&path, bytes) {
                    log::warn!("saving layout to {}: {e}", path.display());
                }
            }
            Err(e) => log::warn!("serialising layout: {e}"),
        }
    }
}

fn layout_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("nerve-gpui").join("layout.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        let mut l = Layout::default();
        l.reconcile(&[
            ("conversations", DockSide::Left),
            ("files", DockSide::Left),
            ("details", DockSide::Right),
            ("logs", DockSide::Bottom),
        ]);
        l
    }

    #[test]
    fn reconcile_places_new_panels_and_drops_unknown_ones() {
        let mut l = layout();
        assert_eq!(l.left.panels, ["conversations", "files"]);
        assert_eq!(l.left.active.as_deref(), Some("conversations"));
        l.right.panels.push("gone".into());
        l.reconcile(&[
            ("conversations", DockSide::Left),
            ("details", DockSide::Right),
        ]);
        assert_eq!(l.left.panels, ["conversations"]);
        assert_eq!(l.right.panels, ["details"]);
    }

    #[test]
    fn moving_a_panel_activates_it_and_fixes_the_source_dock() {
        let mut l = layout();
        l.move_panel("conversations", DockSide::Right, Some(0));
        assert_eq!(l.right.panels, ["conversations", "details"]);
        assert_eq!(l.right.active.as_deref(), Some("conversations"));
        assert_eq!(l.left.panels, ["files"]);
        assert_eq!(l.left.active.as_deref(), Some("files"));
    }

    #[test]
    fn reordering_within_a_dock_accounts_for_the_removed_slot() {
        let mut l = layout();
        // Drop "conversations" before index 2 (after "files").
        l.move_panel("conversations", DockSide::Left, Some(2));
        assert_eq!(l.left.panels, ["files", "conversations"]);
    }

    #[test]
    fn hidden_panels_are_not_re_added_and_return_on_move() {
        let mut l = layout();
        l.hide_panel("logs");
        assert!(!l.bottom.visible());
        l.reconcile(&[("logs", DockSide::Bottom)]);
        assert!(l.bottom.panels.is_empty());
        l.move_panel("logs", DockSide::Left, None);
        assert!(l.hidden.is_empty());
        assert_eq!(l.left.panels.last().map(String::as_str), Some("logs"));
    }
}
