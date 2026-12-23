//! Where a link into Settings lands (the web's `SettingsTarget`). Pages are
//! named by the web's page ids (`settings-page-data.ts`).

/// A settings page, optionally one of its items (an inner page) or sections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsTarget {
    /// The project whose settings tab opens; `None` uses the selected one.
    pub project_id: Option<String>,
    pub page: String,
    /// The inner page's item, in the web's item id format (`user:<name>`).
    pub item: Option<String>,
    pub section: Option<String>,
}

impl SettingsTarget {
    pub fn page(page: impl Into<String>) -> Self {
        Self {
            project_id: None,
            page: page.into(),
            item: None,
            section: None,
        }
    }
}
