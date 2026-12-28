//! What the window shows: option, state, theme, size and frame. It comes from
//! the flags or, after a rebuild, from the file the previous window wrote.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use nerve_ui::ThemeId;
use serde::{Deserialize, Serialize};

use crate::Mock;

/// The option id that shows every option side by side.
pub const ALL: &str = "all";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    /// The mock at dock width, in a window wide enough for the desktop layout.
    Panel,
    /// The same at the narrowest width the user can drag a dock to.
    Narrow,
    Phone,
    Laptop,
    Desktop,
}

impl Size {
    pub const ALL: [Size; 5] = [
        Size::Panel,
        Size::Narrow,
        Size::Phone,
        Size::Laptop,
        Size::Desktop,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Size::Panel => "panel",
            Size::Narrow => "narrow",
            Size::Phone => "phone",
            Size::Laptop => "laptop",
            Size::Desktop => "desktop",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Size::Panel => "Dock panel",
            Size::Narrow => "Narrow dock",
            Size::Phone => "Phone",
            Size::Laptop => "Laptop",
            Size::Desktop => "Desktop",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.key() == key)
    }

    /// Whether the mock is shown by itself at a dock's width.
    pub fn is_dock(self) -> bool {
        matches!(self, Size::Panel | Size::Narrow)
    }

    /// The space for the mock, without the lab's toolbar.
    pub fn stage(self) -> (f32, f32) {
        match self {
            Size::Panel | Size::Narrow => (1100., 760.),
            Size::Phone => (390., 844.),
            Size::Laptop => (1280., 800.),
            Size::Desktop => (1440., 900.),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Selection {
    pub option: String,
    pub state: String,
    pub theme: String,
    pub size: Size,
    /// Whether the stand-in app surrounds the mock.
    pub framed: bool,
}

impl Selection {
    pub fn first(mock: &Mock) -> Self {
        Self {
            option: mock.options.first().map_or("", |o| o.0).into(),
            state: mock.states.first().map_or("", |s| s.0).into(),
            theme: ThemeId::NerveDark.key().into(),
            size: Size::Laptop,
            framed: true,
        }
    }

    pub fn theme(&self) -> ThemeId {
        ThemeId::from_key(&self.theme).unwrap_or(ThemeId::NerveDark)
    }

    pub fn compares(&self) -> bool {
        self.option == ALL
    }

    /// Replaces what `mock` does not have (it was edited since the file was
    /// written) or the size cannot show.
    pub fn fit(mut self, mock: &Mock) -> Self {
        let first = Self::first(mock);
        let compares = self.compares() && self.size != Size::Phone;
        if !compares && !mock.options.iter().any(|o| o.0 == self.option) {
            self.option = first.option;
        }
        if !mock.states.iter().any(|s| s.0 == self.state) {
            self.state = first.state;
        }
        self
    }
}

pub struct Args {
    pub selection: Selection,
    /// Written on every change, read when the file exists and no flag is given.
    pub file: Option<PathBuf>,
}

/// `args` are the program's arguments without its name.
pub fn parse(args: impl IntoIterator<Item = String>, mock: &Mock) -> Result<Args> {
    let mut selection = Selection::first(mock);
    let mut file = None;
    let mut flags = false;
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut value = || args.next().with_context(|| format!("{flag} needs a value"));
        if flag == "--selection" {
            file = Some(PathBuf::from(value()?));
            continue;
        }
        flags = true;
        match flag.as_str() {
            "--option" => {
                let ids = mock.options.iter().map(|o| o.0).chain([ALL]);
                selection.option = one_of("option", value()?, ids)?;
            }
            "--state" => {
                selection.state = one_of("state", value()?, mock.states.iter().map(|s| s.0))?;
            }
            "--theme" => {
                selection.theme = one_of("theme", value()?, ThemeId::ALL.map(ThemeId::key))?;
            }
            "--size" => {
                let key = one_of("size", value()?, Size::ALL.map(Size::key))?;
                selection.size = Size::from_key(&key).unwrap_or(selection.size);
            }
            "--alone" => selection.framed = false,
            other => {
                bail!("unknown argument {other}; use --option, --state, --theme, --size or --alone")
            }
        }
    }
    if !flags && let Some(saved) = file.as_deref().and_then(read) {
        selection = saved;
    }
    Ok(Args {
        selection: selection.fit(mock),
        file,
    })
}

fn one_of(
    what: &str,
    value: String,
    valid: impl IntoIterator<Item = &'static str>,
) -> Result<String> {
    let valid: Vec<_> = valid.into_iter().collect();
    if !valid.contains(&value.as_str()) {
        bail!("unknown {what} {value}; one of {}", valid.join(", "));
    }
    Ok(value)
}

fn read(file: &Path) -> Option<Selection> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

pub fn write(file: &Path, selection: &Selection) {
    let written = serde_json::to_string(selection)
        .map_err(anyhow::Error::from)
        .and_then(|json| Ok(std::fs::write(file, json)?));
    if let Err(error) = written {
        tracing::warn!("saving the selection: {error:#}");
    }
}

#[cfg(test)]
#[path = "tests/selection.rs"]
mod tests;
