//! The settings pages as data: ids, titles, descriptions, icons, the nav
//! layout and the redirects (the web's `settings-page-data.ts` and
//! `settings-pages.ts`). The surface is the same with or without a project.

use nerve_ui::IconName;

use crate::settings_target::SettingsTarget;

/// A less-used page opened from a page's More section.
pub struct Subpage {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub icon: IconName,
    /// A phone offers it too, where it offers the page.
    pub phone: bool,
}

pub struct Page {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub icon: IconName,
    /// The page opens one item at a time (`Page › Item`).
    pub detail: bool,
    pub subpages: &'static [Subpage],
}

/// General opens first, even though Connections leads the nav.
pub const DEFAULT_PAGE: &str = "general";

/// The nav's groups and order.
pub const NAV: [(&str, &[&str]); 4] = [
    ("Connections", &["providers", "accounts"]),
    (
        "Agent",
        &[
            "general",
            "models",
            "agents",
            "sub-agents",
            "permission-rules",
            "tools",
            "skills",
            "mcp-servers",
            "extensions",
        ],
    ),
    (
        "App",
        &[
            "workbench",
            "notifications",
            "dictation",
            "read-aloud",
            "suggestions",
            "prompt-templates",
        ],
    ),
    (
        "System",
        &[
            "remote-access",
            "storage",
            "background-jobs",
            "system",
            "about",
        ],
    ),
];

/// The pages a phone offers, in nav order: its devices, how Nerve gets its
/// attention, and dictation and read aloud, which run on the phone itself.
/// The rest is set up on a computer.
pub const PHONE_PAGES: [&str; 4] = ["notifications", "dictation", "read-aloud", "remote-access"];

const fn page(
    id: &'static str,
    label: &'static str,
    icon: IconName,
    description: &'static str,
) -> Page {
    Page {
        id,
        label,
        description,
        icon,
        detail: false,
        subpages: &[],
    }
}

const fn with_detail(mut page: Page) -> Page {
    page.detail = true;
    page
}

const fn with_subpages(mut page: Page, subpages: &'static [Subpage]) -> Page {
    page.detail = true;
    page.subpages = subpages;
    page
}

pub static PAGES: [Page; 22] = [
    with_subpages(
        page(
            "providers",
            "Providers",
            IconName::CloudCog,
            "Where Nerve gets its models: subscriptions, API keys and custom endpoints.",
        ),
        &[
            Subpage {
                id: "custom-providers",
                label: "Custom providers",
                description: "Local or self-hosted endpoints with their own API key.",
                icon: IconName::Server,
                phone: true,
            },
            Subpage {
                id: "custom-models",
                label: "Custom models",
                description: "Models the composer picker offers beyond the built-in list.",
                icon: IconName::Boxes,
                phone: true,
            },
        ],
    ),
    page(
        "accounts",
        "Accounts",
        IconName::KeyRound,
        "Credentials extensions use to reach other services.",
    ),
    with_subpages(
        page(
            "general",
            "General",
            IconName::SlidersHorizontal,
            "Defaults for new conversations. Projects can override them.",
        ),
        &[
            Subpage {
                id: "titles",
                label: "Titles",
                description: "Name new conversations with a small model.",
                icon: IconName::TextCursorInput,
                phone: true,
            },
            Subpage {
                id: "check-ins",
                label: "Check-ins",
                description: "Wake an agent when the work it waits for takes unusually long.",
                icon: IconName::ClockAlert,
                phone: true,
            },
        ],
    ),
    page(
        "models",
        "Scoped models",
        IconName::ListChecks,
        "The models the composer offers, picked by hand. With none listed, it offers every authenticated model.",
    ),
    with_detail(page(
        "agents",
        "Agent profiles",
        IconName::Bot,
        "Profiles that set a conversation's model, tools and instructions. Edits don't change conversations already started.",
    )),
    with_detail(page(
        "sub-agents",
        "Sub-agents",
        IconName::Users,
        "Profiles the lead agent can delegate to. Edits don't change sub-agents already started.",
    )),
    with_detail(page(
        "permission-rules",
        "Permissions",
        IconName::Shield,
        "Rule sets decide which tool calls are allowed, asked about or blocked.",
    )),
    page(
        "tools",
        "Tools",
        IconName::Wrench,
        "What the agent can use, grouped by where each tool comes from.",
    ),
    with_detail(page(
        "skills",
        "Skills",
        IconName::Library,
        "Grouped by where each skill comes from. A project skill replaces one of yours with the same name.",
    )),
    with_detail(page(
        "mcp-servers",
        "MCP servers",
        IconName::Plug,
        "Programs and services that give the agent more tools. A project server replaces one of yours with the same name once you approve it.",
    )),
    with_detail(page(
        "extensions",
        "Extensions",
        IconName::Blocks,
        "Open an extension to set it up and add the accounts it uses.",
    )),
    page(
        "workbench",
        "Appearance",
        IconName::Monitor,
        "How Nerve looks and behaves on this computer.",
    ),
    page(
        "notifications",
        "Notifications",
        IconName::Bell,
        "When and how Nerve alerts you.",
    ),
    page(
        "dictation",
        "Dictation",
        IconName::Mic,
        "Speak instead of typing, with ChatGPT or on this computer.",
    ),
    page(
        "read-aloud",
        "Read aloud",
        IconName::AudioLines,
        "Hear replies and Markdown documents read to you.",
    ),
    with_detail(page(
        "suggestions",
        "Suggestions",
        IconName::Lightbulb,
        "Prompts offered in the composer. A project suggestion replaces one with the same name.",
    )),
    page(
        "prompt-templates",
        "Prompt templates",
        IconName::SquareSlash,
        "Text you reuse. Type / in the prompt to insert it.",
    ),
    with_subpages(
        page(
            "remote-access",
            "Remote access",
            IconName::Radio,
            "Open Nerve from your phone or another computer.",
        ),
        &[
            Subpage {
                id: "devices",
                label: "Devices",
                description: "Who can open this Nerve. Rename or revoke them.",
                icon: IconName::Smartphone,
                phone: false,
            },
            Subpage {
                id: "network",
                label: "Same network",
                description: "Connect over your Wi-Fi or home network, without Tailscale.",
                icon: IconName::Network,
                phone: false,
            },
            Subpage {
                id: "activity",
                label: "Recent activity",
                description: "Pairing, failed attempts and revocations.",
                icon: IconName::History,
                phone: true,
            },
        ],
    ),
    page(
        "storage",
        "Storage",
        IconName::HardDrive,
        "What Nerve keeps on this computer, and how to free space.",
    ),
    page(
        "background-jobs",
        "Jobs",
        IconName::Timer,
        "Work Nerve does on its own. A job that keeps failing shows in the notification bell.",
    ),
    page(
        "system",
        "Advanced",
        IconName::ServerCog,
        "Listener, diagnostics and daemon controls.",
    ),
    with_subpages(
        page(
            "about",
            "About",
            IconName::Info,
            "The version you run, its license and where to learn more.",
        ),
        &[Subpage {
            id: "shortcuts",
            label: "Shortcuts",
            description: "Fixed keys; the primary modifier follows your platform.",
            icon: IconName::Keyboard,
            phone: true,
        }],
    ),
];

/// The page for an id; unknown ids fall back to General.
pub fn get(id: &str) -> &'static Page {
    PAGES
        .iter()
        .find(|p| p.id == id)
        .unwrap_or_else(|| get(DEFAULT_PAGE))
}

/// Old page or section targets and where they live now.
struct Redirect {
    page: &'static str,
    item: Option<&'static str>,
    section: Option<&'static str>,
    to: (&'static str, Option<&'static str>),
}

const fn moved(page: &'static str, to: &'static str) -> Redirect {
    Redirect {
        page,
        item: None,
        section: None,
        to: (to, None),
    }
}

const REDIRECTS: [Redirect; 10] = [
    moved("integrations", "extensions"),
    Redirect {
        page: "providers",
        item: None,
        section: Some("custom-providers"),
        to: ("providers", Some("custom-providers")),
    },
    Redirect {
        page: "providers",
        item: None,
        section: Some("custom-models"),
        to: ("providers", Some("custom-models")),
    },
    Redirect {
        page: "general",
        item: Some("voice"),
        section: None,
        to: ("dictation", None),
    },
    moved("voice", "dictation"),
    Redirect {
        page: "titles",
        item: None,
        section: None,
        to: ("general", Some("titles")),
    },
    Redirect {
        page: "shortcuts",
        item: None,
        section: None,
        to: ("about", Some("shortcuts")),
    },
    moved("remote", "remote-access"),
    Redirect {
        page: "devices",
        item: None,
        section: Some("activity"),
        to: ("remote-access", Some("activity")),
    },
    Redirect {
        page: "devices",
        item: None,
        section: None,
        to: ("remote-access", Some("devices")),
    },
];

/// Where a link lands: the page, its open item (only on pages that have
/// one) and a section. Section-specific redirects win over page-wide ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub page: &'static str,
    pub item: Option<String>,
    pub section: Option<String>,
}

pub fn resolve(target: &SettingsTarget) -> Location {
    let id = target.page.as_str();
    let (item, section) = (target.item.as_deref(), target.section.as_deref());
    let redirect = REDIRECTS
        .iter()
        .find(|r| r.page == id && r.item.is_some() && r.item == item)
        .or_else(|| {
            REDIRECTS.iter().find(|r| {
                r.page == id && r.item.is_none() && r.section.is_some() && r.section == section
            })
        })
        .or_else(|| {
            REDIRECTS
                .iter()
                .find(|r| r.page == id && r.item.is_none() && r.section.is_none())
        });
    let (page, item) = match redirect {
        Some(r) => (get(r.to.0), r.to.1),
        None => (get(id), item),
    };
    // Sub-page ids are known here; other lists validate their items.
    let item = item
        .filter(|item| {
            page.detail && (page.subpages.is_empty() || page.subpages.iter().any(|s| s.id == *item))
        })
        .map(str::to_string);
    Location {
        page: page.id,
        item,
        section: target.section.clone(),
    }
}

#[cfg(test)]
#[path = "tests/pages.rs"]
mod tests;
