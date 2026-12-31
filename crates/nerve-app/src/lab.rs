//! What UI mocks (`crates/nerve-lab`) may use of the app, in debug builds only.
//! Add a re-export when a mock needs another component. An item that is not
//! `pub` where it is defined has to become so first.

use std::path::Path;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{App, AppContext as _, Entity};
use nerve_client::{Client, ClientEvent, DaemonTarget};
use nerve_ui::ThemeId;
use serde_json::Value;

/// The daemon's types, which the components take.
pub use nerve_client::contracts;

// Components that draw the data they are given.
pub use crate::activity::Indicator;
pub use crate::composer::settings::{ModelRef, ThinkingLevel, provider_display_name};
pub use crate::conversation_item::ConversationItem;
pub use crate::git_ui::pr_card::PrCard;
pub use crate::launches::types::LaunchStatus;
pub use crate::panels::launches::status_icon::StatusIcon;
pub use crate::trust::{TrustDecisionActions, TrustStateBadge};
pub use crate::views::launchpad::ProjectAvatar;
pub use crate::views::model_picker::{
    compact_tokens, model_name, model_of, model_sections, reasoning_footer,
};
pub use crate::views::notification_entry::{EntryAction, EntryTone, NotificationEntry};
pub use crate::views::transcript::tools::{
    CardAction, CardGlyph, Chip, GlyphSpec, OutputBlock, OutputKind, PrimaryArg, Skeleton,
    SkeletonVariant, ToolCard,
};

/// The frames of items in a phone's lists.
pub use crate::views::phone::{CardKind, card, nav_card};

// Views that read a `Hub`: give them an `OfflineHub`'s.
pub use crate::hub::Hub;
pub use crate::panels::{
    ConversationsPanel, FilesPanel, GitPanel, LaunchesPanel, NotesPanel, PullRequestsPanel,
};

/// No daemon made this home, so nothing is ever stored in it.
const HOME: &str = "nerve-lab-without-a-home";

/// Sets up what the app's views expect: storage, the theme and the keys.
pub fn init(theme: ThemeId, cx: &mut App) {
    crate::local_storage::LocalStorage::init(Path::new(HOME), cx);
    crate::start::init(Some(theme), cx);
}

/// The time `minutes` ago, as the contracts write it.
pub fn ago(minutes: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::minutes(minutes)).to_rfc3339()
}

/// A `Hub` without a daemon, for showing real views with made-up data.
pub struct OfflineHub {
    pub hub: Entity<Hub>,
    conversations: UnboundedSender<ClientEvent>,
    workbench: UnboundedSender<ClientEvent>,
}

impl OfflineHub {
    /// A connected hub. `answer` replies to what the views request, given the
    /// method (`project.list`) and its params, with the operation's result as
    /// JSON; `None` fails the request, as without a connection.
    pub fn new(
        answer: impl Fn(&str, &Value) -> Option<Value> + Clone + Send + 'static,
        cx: &mut App,
    ) -> Self {
        let (conversations, conversation_events) = unbounded();
        let (workbench, workbench_events) = unbounded();
        let client = Client::scripted({
            let answer = answer.clone();
            move |method, params| answer(method, params)
        });
        let tools = Client::scripted(move |method, params| answer(method, params));
        let hub = cx.new(|cx| {
            Hub::with_channels(
                DaemonTarget::new(HOME),
                None,
                (client, conversation_events),
                (tools, workbench_events),
                cx,
            )
        });
        for events in [&conversations, &workbench] {
            let _ = events.unbounded_send(ClientEvent::Connected {
                session_id: "session_lab".into(),
            });
        }
        Self {
            hub,
            conversations,
            workbench,
        }
    }

    /// Sends an event of the conversations channel, such as `conversation.changed`.
    pub fn conversation_notice(&self, event_type: &str, data: Value) {
        notice(&self.conversations, event_type, data);
    }

    /// Sends an event of the workbench channel, such as `activity.updated`.
    pub fn workbench_notice(&self, event_type: &str, data: Value) {
        notice(&self.workbench, event_type, data);
    }
}

fn notice(events: &UnboundedSender<ClientEvent>, event_type: &str, data: Value) {
    let _ = events.unbounded_send(ClientEvent::Notice {
        event_type: event_type.into(),
        data,
    });
}
