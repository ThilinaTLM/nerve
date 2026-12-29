//! How a page plugs into the Settings view: one entity per open page, built
//! by [`build`]. The view draws the header and lays the blocks out; the page
//! asks it to open an item or return with a [`PageEvent`].

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription,
    Window,
};

use super::accounts::page::AccountsPage;
use super::check_ins::CheckInsPage;
use super::documents::AgentDocuments;
use super::extensions::page::ExtensionsPage;
use super::mcp::page::McpPage;
use super::models::page::ModelsPage;
use super::notifications_page::NotificationsPage;
use super::permissions::page::PermissionsPage;
use super::profiles::{Kind, ProfilesPage};
use super::prompt_templates::PromptTemplatesPage;
use super::providers::page::ProvidersPage;
use super::remote::page::RemoteAccessPage;
use super::skills::SkillsPage;
use super::speech::dictation::DictationPage;
use super::speech::read_aloud::ReadAloudPage;
use super::storage::page::StoragePage;
use super::suggestions::SuggestionsPage;
use super::system::about::AboutPage;
use super::system::advanced::AdvancedPage;
use super::system::jobs::JobsPage;
use super::titles::page::TitlesPage;
use super::tools::ToolsPage;
use super::view::SettingsView;

pub enum PageEvent {
    /// Opens the page's item (`Page › Item`).
    Open(String),
    /// Returns from the item to the list.
    Back,
    /// Shows another page's list.
    Show(&'static str),
    /// Shows another page with one of its items open.
    ShowItem(&'static str, String),
    /// The project's suggestion settings file was decided; the daemon sends no
    /// notice for it.
    SuggestionFileDecided,
}

/// What a page is built with.
#[derive(Clone)]
pub struct PageContext {
    /// The tab's project and `agent.json`; `hub()` and `api()` are there too.
    pub documents: Entity<AgentDocuments>,
}

/// How much room the page has.
#[derive(Clone, Copy, Debug, Default)]
pub struct PageLayout {
    /// Too narrow for two halves beside each other.
    pub narrow: bool,
}

#[derive(Default)]
pub struct PageHeader {
    /// The open item's title, after the page's in the breadcrumb.
    pub title: Option<SharedString>,
    /// Replaces the page's description.
    pub description: Option<SharedString>,
    pub actions: Vec<AnyElement>,
}

pub trait SettingsPage: EventEmitter<PageEvent> + Sized + 'static {
    /// `item` is the open inner item.
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> PageHeader {
        PageHeader::default()
    }

    /// A mark before the open item's title.
    fn title_mark(&self, _item: Option<&str>, _cx: &App) -> Option<AnyElement> {
        None
    }

    /// The blocks under the header, each with the id a link's section names
    /// (or "").
    fn blocks(
        &mut self,
        item: Option<&str>,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)>;

    /// The content is there, so a scroll position can be restored.
    fn ready(&self, _cx: &App) -> bool {
        true
    }
}

/// An [`Entity`] of any [`SettingsPage`].
pub trait AnyPage {
    fn header(&self, item: Option<&str>, window: &mut Window, cx: &mut App) -> PageHeader;
    fn title_mark(&self, item: Option<&str>, cx: &App) -> Option<AnyElement>;
    fn blocks(
        &self,
        item: Option<&str>,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<(&'static str, AnyElement)>;
    fn ready(&self, cx: &App) -> bool;
}

impl<P: SettingsPage> AnyPage for Entity<P> {
    fn header(&self, item: Option<&str>, window: &mut Window, cx: &mut App) -> PageHeader {
        self.update(cx, |page, cx| page.header(item, window, cx))
    }

    fn title_mark(&self, item: Option<&str>, cx: &App) -> Option<AnyElement> {
        self.read(cx).title_mark(item, cx)
    }

    fn blocks(
        &self,
        item: Option<&str>,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<(&'static str, AnyElement)> {
        self.update(cx, |page, cx| page.blocks(item, layout, window, cx))
    }

    fn ready(&self, cx: &App) -> bool {
        self.read(cx).ready(cx)
    }
}

/// The open page and what follows it.
pub struct OpenPage {
    pub id: &'static str,
    pub page: Box<dyn AnyPage>,
    _subscriptions: [Subscription; 2],
}

fn open<P: SettingsPage>(
    id: &'static str,
    new: impl FnOnce(&mut Window, &mut Context<P>) -> P,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> OpenPage {
    let page = cx.new(|cx| new(window, cx));
    let subscriptions = [
        cx.observe(&page, |_, _, cx| cx.notify()),
        cx.subscribe(&page, |view, _, event: &PageEvent, cx| {
            view.on_page_event(event, cx)
        }),
    ];
    OpenPage {
        id,
        page: Box::new(page),
        _subscriptions: subscriptions,
    }
}

/// The entity of a page, or of a sub-page with its own (`titles`, `check-ins`). `None` for
/// General and Appearance, which the view draws itself.
pub fn build(
    id: &'static str,
    ctx: PageContext,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Option<OpenPage> {
    Some(match id {
        "skills" => open(
            id,
            |window, cx| SkillsPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "tools" => open(id, |window, cx| ToolsPage::new(ctx, window, cx), window, cx),
        "suggestions" => open(
            id,
            |window, cx| SuggestionsPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "prompt-templates" => open(
            id,
            |window, cx| PromptTemplatesPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "agents" => open(
            id,
            |window, cx| ProfilesPage::new(Kind::Lead, ctx, window, cx),
            window,
            cx,
        ),
        "sub-agents" => open(
            id,
            |window, cx| ProfilesPage::new(Kind::Subagent, ctx, window, cx),
            window,
            cx,
        ),
        "mcp-servers" => open(id, |window, cx| McpPage::new(ctx, window, cx), window, cx),
        "extensions" => open(
            id,
            |window, cx| ExtensionsPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "permission-rules" => open(
            id,
            |window, cx| PermissionsPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "remote-access" => open(
            id,
            |window, cx| RemoteAccessPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "dictation" => open(
            id,
            |window, cx| DictationPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "read-aloud" => open(
            id,
            |window, cx| ReadAloudPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "background-jobs" => open(id, |window, cx| JobsPage::new(ctx, window, cx), window, cx),
        "system" => open(
            id,
            |window, cx| AdvancedPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "about" => open(id, |window, cx| AboutPage::new(ctx, window, cx), window, cx),
        "notifications" => open(
            id,
            |window, cx| NotificationsPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "storage" => open(
            id,
            |window, cx| StoragePage::new(ctx, window, cx),
            window,
            cx,
        ),
        "providers" => open(
            id,
            |window, cx| ProvidersPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "accounts" => open(
            id,
            |window, cx| AccountsPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "models" => open(
            id,
            |window, cx| ModelsPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "check-ins" => open(
            id,
            |window, cx| CheckInsPage::new(ctx, window, cx),
            window,
            cx,
        ),
        "titles" => open(
            id,
            |window, cx| TitlesPage::new(ctx, window, cx),
            window,
            cx,
        ),
        _ => return None,
    })
}
