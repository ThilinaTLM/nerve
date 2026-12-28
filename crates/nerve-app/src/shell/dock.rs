//! Where panels live: three docks (left, right, below the centre), each an ordered set
//! of panel ids with an active panel, an open flag and a size in rem. The
//! layout persists in [`LocalStorage`].

use gpui::App;
use serde::{Deserialize, Serialize};

use crate::local_storage::LocalStorage;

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

    /// Default width (height, below the centre) in rem.
    pub fn default_size(self) -> f32 {
        match self {
            DockSide::Left => 17.5,
            DockSide::Right => 20.,
            DockSide::Bottom => 18.,
        }
    }

    /// Size limits in rem.
    pub fn limits(self) -> (f32, f32) {
        match self {
            DockSide::Left => (12.5, 32.),
            DockSide::Right => (14., 40.),
            DockSide::Bottom => (8., 44.),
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
    /// Empty and closed until a panel is moved there.
    #[serde(default = "default_bottom")]
    pub bottom: DockState,
    /// Panels the user hid; they come back through a dock's `+`.
    pub hidden: Vec<String>,
    /// Where the panels of extensions were that are not there now: another
    /// project is shown, or their list has not arrived.
    #[serde(default)]
    pub away: Vec<Away>,
    /// The UI size (rem in px) when zoomed away from the default.
    #[serde(default)]
    pub rem_size: Option<f32>,
}

/// The place of a panel that is not registered now.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Away {
    pub id: String,
    pub side: DockSide,
    pub index: usize,
    /// It was the active panel of its dock.
    pub active: bool,
}

/// Starts the ids of the panels that extensions bring.
pub const EXTENSION_PANEL: &str = "ext:";
/// Places kept for panels that are away.
const MAX_AWAY: usize = 50;

fn default_bottom() -> DockState {
    DockState::new(DockSide::Bottom, false)
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            left: DockState::new(DockSide::Left, true),
            right: DockState::new(DockSide::Right, true),
            bottom: default_bottom(),
            hidden: Vec::new(),
            away: Vec::new(),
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
    /// places new panels in their default dock. An extension's panel goes
    /// back to where it was. `registered` is (id, side).
    pub fn reconcile(&mut self, registered: &[(&str, DockSide)]) {
        let known = |id: &String| registered.iter().any(|(r, _)| r == id);
        for side in DockSide::ALL {
            let dock = self.dock_mut(side);
            let gone: Vec<Away> = (dock.panels.iter().enumerate())
                .filter(|(_, id)| id.starts_with(EXTENSION_PANEL) && !known(id))
                .map(|(index, id)| Away {
                    id: id.clone(),
                    side,
                    index,
                    active: dock.active.as_ref() == Some(id),
                })
                .collect();
            dock.panels.retain(known);
            if dock
                .active
                .as_ref()
                .is_some_and(|a| !dock.panels.contains(a))
            {
                dock.active = None;
            }
            self.away.extend(gone);
        }
        self.hidden
            .retain(|id| known(id) || id.starts_with(EXTENSION_PANEL));
        let excess = self.away.len().saturating_sub(MAX_AWAY);
        self.away.drain(..excess);
        let (back, away): (Vec<Away>, Vec<Away>) = std::mem::take(&mut self.away)
            .into_iter()
            .partition(|one| known(&one.id));
        self.away = away;
        for one in back {
            if self.side_of(&one.id).is_some() {
                continue;
            }
            let dock = self.dock_mut(one.side);
            let index = one.index.min(dock.panels.len());
            dock.panels.insert(index, one.id.clone());
            if one.active {
                dock.active = Some(one.id);
            }
        }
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

    pub fn load(cx: &App) -> Self {
        LocalStorage::get(cx, STORAGE_KEY).unwrap_or_default()
    }

    pub fn save(&self, cx: &mut App) {
        LocalStorage::set(cx, STORAGE_KEY, self);
    }
}

/// The layout's key in [`LocalStorage`].
const STORAGE_KEY: &str = "layout";

#[cfg(test)]
#[path = "tests/dock.rs"]
mod tests;
