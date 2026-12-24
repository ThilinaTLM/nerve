use gpui::{AnyView, App, Window};

/// Where the mocked part sits in the app. It decides the place in the stand-in
/// frame, and the width when the mock is shown alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    LeftDock,
    RightDock,
    /// A page or tab in the middle.
    Centre,
}

/// The pair of choices a view is built for. A mock matches on the ids it declared.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Scene {
    pub option: &'static str,
    pub state: &'static str,
}

type Build = fn(&Scene, &mut Window, &mut App) -> AnyView;

/// A design question: the options to compare and the states each is shown in.
pub struct Mock {
    pub(crate) title: &'static str,
    pub(crate) slot: Slot,
    /// (id, label)
    pub(crate) options: Vec<(&'static str, &'static str)>,
    /// (id, label)
    pub(crate) states: Vec<(&'static str, &'static str)>,
    pub(crate) build: Build,
}

impl Mock {
    /// `build` makes the view for one scene. Its root should be `size_full`.
    /// The view is kept until the user resets it, so it holds its own state.
    pub fn new(title: &'static str, slot: Slot, build: Build) -> Self {
        Self {
            title,
            slot,
            options: Vec::new(),
            states: Vec::new(),
            build,
        }
    }

    /// Adds a design option. `id` is what `--option` takes.
    pub fn option(mut self, id: &'static str, label: &'static str) -> Self {
        self.options.push((id, label));
        self
    }

    /// Adds a state every option is shown in. `id` is what `--state` takes.
    pub fn state(mut self, id: &'static str, label: &'static str) -> Self {
        self.states.push((id, label));
        self
    }
}
