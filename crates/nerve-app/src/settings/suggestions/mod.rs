//! Settings › Suggestions (the web's `SuggestionsSettingsPage` and
//! `CreatePromptSuggestionDialog`): the composer's prompt suggestions by
//! origin, each switched per layer and with a page of its own.

mod create_dialog;
mod file_watch;
mod model;
mod page;

pub use file_watch::FileWatch;
pub use page::SuggestionsPage;
