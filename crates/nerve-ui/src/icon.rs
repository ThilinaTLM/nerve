//! Lucide icons (ISC), rendered as monochrome masks in the text colour.

use gpui::{
    App, Easing, IntoElement, RenderOnce, Styled, TimedTransformation, Transformation, Window,
    prelude::FluentBuilder, svg,
};

use crate::label::TextColor;
use crate::motion::PULSE_PERIOD;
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
            /// By Lucide name (`copy-check`), for icons named in data.
            pub fn named(name: &str) -> Option<Self> {
                match name {
                    $($file => Some(IconName::$variant),)*
                    _ => None,
                }
            }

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
    Ban => "ban",
    ArchiveRestore => "archive-restore",
    ArrowDownUp => "arrow-down-up",
    Cloud => "cloud",
    CloudDownload => "cloud-download",
    CloudUpload => "cloud-upload",
    GithubMark => "github-mark",
    House => "house",
    ArrowDown => "arrow-down",
    ArrowLeft => "arrow-left",
    ArrowRight => "arrow-right",
    ArrowRightLeft => "arrow-right-left",
    ArrowUp => "arrow-up",
    ArrowUpToLine => "arrow-up-to-line",
    AtSign => "at-sign",
    Bell => "bell",
    BellOff => "bell-off",
    BellDot => "bell-dot",
    BellRing => "bell-ring",
    Book => "book",
    BookOpen => "book-open",
    BookOpenText => "book-open-text",
    Bot => "bot",
    Boxes => "boxes",
    Brain => "brain",
    Check => "check",
    ChevronDown => "chevron-down",
    ChevronLeft => "chevron-left",
    ChevronRight => "chevron-right",
    ChevronUp => "chevron-up",
    ChevronsDownUp => "chevrons-down-up",
    ChevronsUpDown => "chevrons-up-down",
    Circle => "circle",
    CircleAlert => "circle-alert",
    CircleDashed => "circle-dashed",
    CircleCheck => "circle-check",
    CircleDot => "circle-dot",
    CircleMinus => "circle-minus",
    CircleOff => "circle-off",
    CirclePlay => "circle-play",
    CirclePlus => "circle-plus",
    CircleStop => "circle-stop",
    CircleQuestionMark => "circle-question-mark",
    CircleSlash => "circle-slash",
    CircleX => "circle-x",
    Clipboard => "clipboard",
    ClipboardCheck => "clipboard-check",
    ClipboardList => "clipboard-list",
    ClipboardPaste => "clipboard-paste",
    Clock => "clock",
    ClockAlert => "clock-alert",
    ClockFading => "clock-fading",
    CloudOff => "cloud-off",
    Code => "code",
    Code2 => "code-xml",
    Command => "command",
    Copy => "copy",
    CopyPlus => "copy-plus",
    Cpu => "cpu",
    Diamond => "diamond",
    Diff => "diff",
    Dot => "dot",
    Download => "download",
    Ellipsis => "ellipsis",
    ExternalLink => "external-link",
    Eye => "eye",
    EyeOff => "eye-off",
    File => "file",
    FileCog => "file-cog",
    FileCode => "file-code",
    FilePlus => "file-plus",
    FileText => "file-text",
    FoldVertical => "fold-vertical",
    Folder => "folder",
    FolderOpen => "folder-open",
    FolderPlus => "folder-plus",
    FolderInput => "folder-input",
    FolderTree => "folder-tree",
    Gauge => "gauge",
    GitBranch => "git-branch",
    GitBranchPlus => "git-branch-plus",
    GitCommit => "git-commit-horizontal",
    GitMerge => "git-merge",
    GitFork => "git-fork",
    GitPullRequest => "git-pull-request",
    GitPullRequestClosed => "git-pull-request-closed",
    GitPullRequestDraft => "git-pull-request-draft",
    GitPullRequestCreateArrow => "git-pull-request-create-arrow",
    Hash => "hash",
    History => "history",
    Image => "image",
    ImageOff => "image-off",
    Hammer => "hammer",
    Skull => "skull",
    Save => "save",
    Info => "info",
    LayoutGrid => "layout-grid",
    ListTodo => "list-todo",
    LayoutPanelLeft => "layout-panel-left",
    Inbox => "inbox",
    Layers => "layers",
    Lightbulb => "lightbulb",
    Link => "link",
    ListChecks => "list-checks",
    ListFilter => "list-filter",
    ListEnd => "list-end",
    List => "list",
    LoaderCircle => "loader-circle",
    Locate => "locate",
    Lock => "lock",
    LockOpen => "lock-open",
    LogOut => "log-out",
    Maximize2 => "maximize-2",
    Menu => "menu",
    MessageCircleQuestion => "message-circle-question-mark",
    MessageSquare => "message-square",
    MessageSquarePlus => "message-square-plus",
    MessageSquareText => "message-square-text",
    MonitorCheck => "monitor-check",
    MessagesSquare => "messages-square",
    Mic => "mic",
    Minimize2 => "minimize-2",
    Minus => "minus",
    Mouse => "mouse",
    NerveMark => "nerve-mark",
    Network => "network",
    NotebookPen => "notebook-pen",
    Palette => "palette",
    PanelLeft => "panel-left",
    PanelLeftClose => "panel-left-close",
    Activity => "activity",
    PanelBottom => "panel-bottom",
    PanelBottomClose => "panel-bottom-close",
    PanelRight => "panel-right",
    PanelRightClose => "panel-right-close",
    PanelRightOpen => "panel-right-open",
    PanelsTopLeft => "panels-top-left",
    Paperclip => "paperclip",
    Pencil => "pencil",
    PenLine => "pen-line",
    Pin => "pin",
    PinOff => "pin-off",
    Pause => "pause",
    Play => "play",
    SkipBack => "skip-back",
    SkipForward => "skip-forward",
    Film => "film",
    Music => "music",
    Video => "video",
    VideoOff => "video-off",
    Volume1 => "volume-1",
    Volume2 => "volume-2",
    VolumeX => "volume-x",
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
    Route => "route",
    Rocket => "rocket",
    RotateCcw => "rotate-ccw",
    RotateCw => "rotate-cw",
    Scan => "scan",
    ScanQrCode => "scan-qr-code",
    Smartphone => "smartphone",
    Scissors => "scissors",
    Search => "search",
    CaseSensitive => "case-sensitive",
    WholeWord => "whole-word",
    Regex => "regex",
    Replace => "replace",
    ReplaceAll => "replace-all",
    Send => "send",
    Settings => "settings",
    Settings2 => "settings-2",
    Shield => "shield",
    ShieldAlert => "shield-alert",
    ShieldCheck => "shield-check",
    ShieldCog => "shield-cog",
    ShieldEllipsis => "shield-ellipsis",
    ShieldMinus => "shield-minus",
    ShieldOff => "shield-off",
    ShieldQuestionMark => "shield-question-mark",
    ShieldZap => "shield-zap",
    SkillAgentBrowser => "skill-agent-browser",
    SkillBrowserValet => "skill-browser-valet",
    SkillNerve => "skill-nerve",
    Slash => "slash",
    SlidersHorizontal => "sliders-horizontal",
    Sparkles => "sparkles",
    Square => "square",
    Star => "star",
    SquareSlash => "square-slash",
    SquareSplitHorizontal => "square-split-horizontal",
    Terminal => "terminal",
    TextAlignStart => "text-align-start",
    TextQuote => "text-quote",
    TextSelect => "text-select",
    Trash2 => "trash-2",
    TriangleAlert => "triangle-alert",
    Redo2 => "redo-2",
    Undo2 => "undo-2",
    UnfoldVertical => "unfold-vertical",
    User => "user",
    Users => "users",
    Wrench => "wrench",
    X => "x",
    ZoomIn => "zoom-in",
    ZoomOut => "zoom-out",
    Coffee => "coffee",
    Flame => "flame",
    FolderCog => "folder-cog",
    AudioLines => "audio-lines",
    Blocks => "blocks",
    Package => "package",
    SquareTerminal => "square-terminal",
    Globe => "globe",
    Zap => "zap",
    ArrowUpRight => "arrow-up-right",
    BriefcaseBusiness => "briefcase-business",
    CircleUser => "circle-user",
    CloudCog => "cloud-cog",
    Eraser => "eraser",
    Tag => "tag",
    HardDrive => "hard-drive",
    KeyRound => "key-round",
    Keyboard => "keyboard",
    Library => "library",
    Monitor => "monitor",
    Plug => "plug",
    Unplug => "unplug",
    Radio => "radio",
    Server => "server",
    ServerCog => "server-cog",
    TextCursorInput => "text-cursor-input",
    Timer => "timer",
}

#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: IconSize,
    color: TextColor,
    pulse: bool,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: IconSize::default(),
            color: TextColor::Muted,
            pulse: false,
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

    /// Fades in and out for work in progress, as a pulsing `StatusDot`:
    /// nothing re-renders per frame, and it is still under reduced motion.
    pub fn pulse(mut self, pulse: bool) -> Self {
        self.pulse = pulse;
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
            .when(self.pulse && !cx.reduce_motion(), |el| {
                el.with_timed_transformation(
                    TimedTransformation::new(PULSE_PERIOD)
                        .to(Transformation::alpha(0.4))
                        .with_easing(Easing::EaseInOut)
                        .alternate(),
                )
            })
    }
}

pub use crate::motion::Spinner;
