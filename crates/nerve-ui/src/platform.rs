//! The platform whose keys are bound and named. Every key binding and key
//! label asks [`Platform::current`] instead of `cfg!`, so tests can check the
//! keymap of all three platforms from any of them.

use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Mac,
    Windows,
}

thread_local! {
    static SIMULATED: Cell<Option<Platform>> = const { Cell::new(None) };
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Linux, Platform::Mac, Platform::Windows];

    pub fn current() -> Self {
        SIMULATED.get().unwrap_or(if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Linux
        })
    }

    /// Makes this the platform from now on. For a browser, where the build
    /// target does not say whose keyboard it is.
    pub fn assume(self) {
        SIMULATED.set(Some(self));
    }

    pub fn is_mac(self) -> bool {
        self == Platform::Mac
    }

    /// Runs `f` with [`Platform::current`] answering `self` on this thread.
    /// For tests.
    pub fn simulate<T>(self, f: impl FnOnce() -> T) -> T {
        let before = SIMULATED.replace(Some(self));
        let result = f();
        SIMULATED.set(before);
        result
    }
}

/// How a key pressed with Ctrl (Cmd on macOS) is written: `S` → `⌘S`, `Ctrl+S`.
pub(crate) fn shortcut_hint(key: &str) -> gpui::SharedString {
    if Platform::current().is_mac() {
        format!("⌘{key}").into()
    } else {
        format!("Ctrl+{key}").into()
    }
}
