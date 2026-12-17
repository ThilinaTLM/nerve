//! Lucide icons (ISC), rendered as monochrome masks in the text colour.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, IntoElement, RenderOnce, Styled, Transformation, Window,
    percentage, svg,
};

use crate::label::TextColor;
use crate::style::IconSize;

/// Declares `IconName` and embeds each icon's SVG from `assets/icons`, so
/// the enum and the bundled files cannot drift apart. Add an icon by copying
/// its Lucide SVG there (`stroke="currentColor"`) and adding a line here.
macro_rules! icons {
    ($($variant:ident => $file:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum IconName {
            $($variant,)*
        }

        impl IconName {
            pub fn path(self) -> &'static str {
                match self {
                    $(IconName::$variant => concat!("icons/", $file, ".svg"),)*
                }
            }
        }

        /// (asset path, SVG bytes) for every icon.
        pub(crate) const ICON_FILES: &[(&str, &[u8])] = &[
            $((
                concat!("icons/", $file, ".svg"),
                include_bytes!(concat!("../../../assets/icons/", $file, ".svg")),
            ),)*
        ];
    };
}

icons! {
    Archive => "archive",
    ArrowLeft => "arrow-left",
    ArrowRight => "arrow-right",
    ArrowUp => "arrow-up",
    AtSign => "at-sign",
    Bell => "bell",
    Book => "book",
    BookOpen => "book-open",
    Bot => "bot",
    Boxes => "boxes",
    Brain => "brain",
    Check => "check",
    ChevronDown => "chevron-down",
    ChevronLeft => "chevron-left",
    ChevronRight => "chevron-right",
    ChevronUp => "chevron-up",
    ChevronsUpDown => "chevrons-up-down",
    Circle => "circle",
    CircleAlert => "circle-alert",
    CircleCheck => "circle-check",
    CircleDot => "circle-dot",
    CircleOff => "circle-off",
    CirclePlus => "circle-plus",
    CircleStop => "circle-stop",
    Clipboard => "clipboard",
    ClipboardCheck => "clipboard-check",
    ClipboardList => "clipboard-list",
    Clock => "clock",
    ClockAlert => "clock-alert",
    CloudOff => "cloud-off",
    Code => "code",
    Code2 => "code-xml",
    Command => "command",
    Copy => "copy",
    Cpu => "cpu",
    Diamond => "diamond",
    Ellipsis => "ellipsis",
    ExternalLink => "external-link",
    Eye => "eye",
    EyeOff => "eye-off",
    File => "file",
    FileText => "file-text",
    FoldVertical => "fold-vertical",
    Folder => "folder",
    FolderOpen => "folder-open",
    FolderTree => "folder-tree",
    Gauge => "gauge",
    GitBranch => "git-branch",
    GitCommit => "git-commit-horizontal",
    GitPullRequest => "git-pull-request",
    GitPullRequestCreateArrow => "git-pull-request-create-arrow",
    Hash => "hash",
    History => "history",
    Image => "image",
    Info => "info",
    LayoutGrid => "layout-grid",
    LayoutPanelLeft => "layout-panel-left",
    Lightbulb => "lightbulb",
    ListChecks => "list-checks",
    LoaderCircle => "loader-circle",
    Lock => "lock",
    Maximize2 => "maximize-2",
    Menu => "menu",
    MessageCircleQuestion => "message-circle-question-mark",
    MessageSquare => "message-square",
    MessageSquarePlus => "message-square-plus",
    MessageSquareText => "message-square-text",
    MessagesSquare => "messages-square",
    Mic => "mic",
    Minimize2 => "minimize-2",
    Minus => "minus",
    NerveMark => "nerve-mark",
    Network => "network",
    NotebookPen => "notebook-pen",
    Palette => "palette",
    PanelLeft => "panel-left",
    PanelRight => "panel-right",
    Paperclip => "paperclip",
    Pencil => "pencil",
    Pin => "pin",
    PinOff => "pin-off",
    Play => "play",
    Plus => "plus",
    ProviderAnthropic => "provider-anthropic",
    ProviderAws => "provider-aws",
    ProviderAzure => "provider-azure",
    ProviderCerebras => "provider-cerebras",
    ProviderCohere => "provider-cohere",
    ProviderDeepseek => "provider-deepseek",
    ProviderFireworks => "provider-fireworks",
    ProviderGemini => "provider-gemini",
    ProviderGithubCopilot => "provider-github-copilot",
    ProviderGoogleCloud => "provider-google-cloud",
    ProviderGrok => "provider-grok",
    ProviderHuggingface => "provider-huggingface",
    ProviderKimi => "provider-kimi",
    ProviderMeta => "provider-meta",
    ProviderMinimax => "provider-minimax",
    ProviderMistral => "provider-mistral",
    ProviderOllama => "provider-ollama",
    ProviderOpenAi => "provider-openai",
    ProviderOpenrouter => "provider-openrouter",
    ProviderPerplexity => "provider-perplexity",
    ProviderQwen => "provider-qwen",
    ProviderVercel => "provider-vercel",
    ProviderXai => "provider-xai",
    RefreshCw => "refresh-cw",
    RotateCcw => "rotate-ccw",
    Search => "search",
    Settings => "settings",
    Settings2 => "settings-2",
    Shield => "shield",
    ShieldAlert => "shield-alert",
    ShieldCheck => "shield-check",
    ShieldCog => "shield-cog",
    ShieldEllipsis => "shield-ellipsis",
    ShieldMinus => "shield-minus",
    ShieldOff => "shield-off",
    ShieldZap => "shield-zap",
    SkillAgentBrowser => "skill-agent-browser",
    SkillBrowserValet => "skill-browser-valet",
    SkillNerve => "skill-nerve",
    Slash => "slash",
    SlidersHorizontal => "sliders-horizontal",
    Sparkles => "sparkles",
    Square => "square",
    SquareSlash => "square-slash",
    SquareSplitHorizontal => "square-split-horizontal",
    Terminal => "terminal",
    Trash2 => "trash-2",
    TriangleAlert => "triangle-alert",
    User => "user",
    Users => "users",
    Wrench => "wrench",
    X => "x",
    ZoomIn => "zoom-in",
}

#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: IconSize,
    color: TextColor,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: IconSize::default(),
            color: TextColor::Muted,
        }
    }

    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// Muted by default; icons sit beside text and should not outshout it.
    pub fn color(mut self, color: impl Into<TextColor>) -> Self {
        self.color = color.into();
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        svg()
            .path(self.name.path())
            .flex_none()
            .size(self.size.rems())
            .text_color(self.color.hsla(cx))
    }
}

/// The shared loading indicator.
#[derive(IntoElement)]
pub struct Spinner {
    size: IconSize,
    color: TextColor,
}

impl Spinner {
    pub fn new() -> Self {
        Self {
            size: IconSize::Small,
            color: TextColor::Muted,
        }
    }

    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: impl Into<TextColor>) -> Self {
        self.color = color.into();
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        svg()
            .path(IconName::LoaderCircle.path())
            .flex_none()
            .size(self.size.rems())
            .text_color(self.color.hsla(cx))
            .with_animation(
                "spinner",
                Animation::new(Duration::from_millis(900)).repeat(),
                |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
            )
    }
}
