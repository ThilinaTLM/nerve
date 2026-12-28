//! Panels of personal extensions: what the extension's code returns and the client draws.
#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(PanelTone {
    Neutral = "neutral",
    Brand = "brand",
    Info = "info",
    Success = "success",
    Warning = "warning",
    Destructive = "destructive",
});

string_enum!(PanelTextRole {
    Body = "body",
    Caption = "caption",
    Heading = "heading",
});

string_enum!(PanelButtonStyle {
    Filled = "filled",
    Outlined = "outlined",
    Subtle = "subtle",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PanelOption {
    pub value: ::std::string::String,
    pub label: ::std::string::String,
}

string_enum!(PanelModels {
    Scoped = "scoped",
    All = "all",
});

/// A model an extension asks, with the reasoning level the user chose for it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct PanelModel {
    #[contract(len(min = 1))]
    pub provider: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "modelId")]
    pub model_id: ::std::string::String,
    #[serde(
        rename = "reasoningLevel",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub reasoning_level: ::std::option::Option<ThinkingLevel>,
}

/// One component. `key` is unique in the tree and the same while the component stays in its
/// place, so that the client keeps its focus and scroll position. A field with a `bind` shows
/// and changes that key of the panel's state.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Contract)]
#[serde(tag = "type")]
pub enum PanelNode {
    #[contract(strict)]
    #[serde(rename = "column")]
    Column {
        key: ::std::string::String,
        #[serde(default)]
        children: ::std::vec::Vec<PanelNode>,
    },
    /// Wraps when the panel is narrow.
    #[contract(strict)]
    #[serde(rename = "row")]
    Row {
        key: ::std::string::String,
        #[serde(default)]
        children: ::std::vec::Vec<PanelNode>,
    },
    #[contract(strict)]
    #[serde(rename = "text")]
    Text {
        key: ::std::string::String,
        text: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        role: ::std::option::Option<PanelTextRole>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        tone: ::std::option::Option<PanelTone>,
    },
    #[contract(strict)]
    #[serde(rename = "markdown")]
    Markdown {
        key: ::std::string::String,
        text: ::std::string::String,
    },
    #[contract(strict)]
    #[serde(rename = "button")]
    Button {
        key: ::std::string::String,
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        icon: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        style: ::std::option::Option<PanelButtonStyle>,
        #[serde(default)]
        disabled: bool,
        #[serde(default)]
        busy: bool,
    },
    /// A button that shows only its icon; `label` names it.
    #[contract(strict)]
    #[serde(rename = "iconButton")]
    IconButton {
        key: ::std::string::String,
        label: ::std::string::String,
        icon: ::std::string::String,
        #[serde(default)]
        disabled: bool,
    },
    /// Copies `text` to the clipboard.
    #[contract(strict)]
    #[serde(rename = "copy")]
    Copy {
        key: ::std::string::String,
        text: ::std::string::String,
    },
    /// Enter sends `submit`.
    #[contract(strict)]
    #[serde(rename = "input")]
    Input {
        key: ::std::string::String,
        #[contract(len(min = 1))]
        bind: ::std::string::String,
        value: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        label: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        placeholder: ::std::option::Option<::std::string::String>,
    },
    /// Ctrl+Enter sends `submit`.
    #[contract(strict)]
    #[serde(rename = "textarea")]
    Textarea {
        key: ::std::string::String,
        #[contract(len(min = 1))]
        bind: ::std::string::String,
        value: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        label: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        placeholder: ::std::option::Option<::std::string::String>,
        /// Lines shown before the text scrolls.
        #[contract(int, range(min = 1, max = 40))]
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        lines: ::std::option::Option<u32>,
    },
    #[contract(strict)]
    #[serde(rename = "select")]
    Select {
        key: ::std::string::String,
        #[contract(len(min = 1))]
        bind: ::std::string::String,
        value: ::std::string::String,
        label: ::std::string::String,
        options: ::std::vec::Vec<PanelOption>,
    },
    #[contract(strict)]
    #[serde(rename = "segmented")]
    Segmented {
        key: ::std::string::String,
        #[contract(len(min = 1))]
        bind: ::std::string::String,
        value: ::std::string::String,
        label: ::std::string::String,
        options: ::std::vec::Vec<PanelOption>,
    },
    /// Chooses a model and its reasoning level. Without a `value` it is Nerve's default
    /// model.
    #[contract(strict)]
    #[serde(rename = "model")]
    Model {
        key: ::std::string::String,
        #[contract(len(min = 1))]
        bind: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        value: ::std::option::Option<PanelModel>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        label: ::std::option::Option<::std::string::String>,
        /// What it offers: the project's scoped models, as the composer does and also when
        /// absent, or every model of the configured providers.
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        models: ::std::option::Option<PanelModels>,
    },
    #[contract(strict)]
    #[serde(rename = "switch")]
    Switch {
        key: ::std::string::String,
        #[contract(len(min = 1))]
        bind: ::std::string::String,
        value: bool,
        label: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        description: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict)]
    #[serde(rename = "callout")]
    Callout {
        key: ::std::string::String,
        title: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        text: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        tone: ::std::option::Option<PanelTone>,
    },
    #[contract(strict)]
    #[serde(rename = "empty")]
    Empty {
        key: ::std::string::String,
        title: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        text: ::std::option::Option<::std::string::String>,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        icon: ::std::option::Option<::std::string::String>,
    },
    #[contract(strict)]
    #[serde(rename = "spinner")]
    Spinner {
        key: ::std::string::String,
        #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
        label: ::std::option::Option<::std::string::String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionPanel {
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    pub id: ::std::string::String,
    pub title: ::std::string::String,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub icon: ::std::option::Option<::std::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsPanelsListParams {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
#[contract(strict)]
pub struct ExtensionsPanelsListResult {
    pub panels: ::std::vec::Vec<ExtensionPanel>,
}

/// One panel of one project.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionPanelRef {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "panelId")]
    pub panel_id: ::std::string::String,
}

pub type ExtensionsPanelsGetParams = ExtensionPanelRef;
pub type ExtensionsPanelsGetResult = ExtensionPanelView;
pub type ExtensionsPanelsRestartParams = ExtensionPanelRef;
pub type ExtensionsPanelsRestartResult = ExtensionPanelView;
pub type ExtensionsPanelsEventResult = ExtensionPanelView;

/// What a panel shows. `revision` grows with every change while the extension runs.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionPanelView {
    #[contract(int, range(min = 0))]
    pub revision: u64,
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub tree: ::std::option::Option<PanelNode>,
    /// The extension's code failed; `tree` is absent when nothing can be shown.
    #[serde(default, skip_serializing_if = "::std::option::Option::is_none")]
    pub error: ::std::option::Option<::std::string::String>,
}

string_enum!(PanelEventKind {
    Click = "click",
    Submit = "submit",
    Change = "change",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct ExtensionsPanelsEventParams {
    pub panel: ExtensionPanelRef,
    /// The component it happened on.
    pub key: ::std::string::String,
    pub event: PanelEventKind,
    /// Changed fields by their `bind`; written into the state before the handler runs.
    #[serde(default)]
    pub values: ::serde_json::Map<::std::string::String, ::serde_json::Value>,
}

/// The panel looks different now; whoever shows it asks for it again.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct ExtensionsPanelsChangedNotice {
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[serde(rename = "extensionId")]
    pub extension_id: ::std::string::String,
    #[serde(rename = "panelId")]
    pub panel_id: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub revision: u64,
}
