//! Which page the phone layout shows: a root (one per entry of the tab bar)
//! with a stack of pages on it. The workspace's open tabs stay as they are on
//! the desktop; a page shows one of them.

use crate::tabs::TabKey;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Root {
    #[default]
    Inbox,
    Projects,
}

/// The parts of a project's page with its working tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Changes,
    Files,
    PullRequests,
    Issues,
    Launches,
    Notes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Project(String),
    /// The project's working tree.
    Work(String, Work),
    /// An open tab of a project.
    Tab(String, TabKey),
    Settings,
    /// The daemon and provider usage.
    Status,
}

impl Page {
    pub fn project(&self) -> Option<&str> {
        match self {
            Page::Project(id) | Page::Work(id, _) | Page::Tab(id, _) => Some(id),
            Page::Settings | Page::Status => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct Nav {
    pub root: Root,
    stack: Vec<Page>,
}

impl Nav {
    pub fn top(&self) -> Option<&Page> {
        self.stack.last()
    }

    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    pub fn select_root(&mut self, root: Root) {
        self.root = root;
        self.stack.clear();
    }

    /// Shows `page`, going back to it if it is already in the stack.
    pub fn open(&mut self, page: Page) {
        match self.stack.iter().position(|p| *p == page) {
            Some(ix) => self.stack.truncate(ix + 1),
            None => self.stack.push(page),
        }
    }

    /// Shows `page` in place of the current one.
    pub fn replace(&mut self, page: Page) {
        self.stack.pop();
        self.open(page);
    }

    pub fn back(&mut self) -> Option<Page> {
        self.stack.pop()
    }

    /// Follows the tabs `project` has now, of which `active` is active: a
    /// draft that was sent becomes its conversation, and the page of any other
    /// tab that is gone goes too. Returns whether that changed the stack.
    pub fn sync_tabs(
        &mut self,
        project: &str,
        is_open: impl Fn(&TabKey) -> bool,
        active: Option<&TabKey>,
    ) -> bool {
        let before = self.stack.clone();
        let last = self.stack.len().saturating_sub(1);
        let mut ix = 0;
        self.stack.retain_mut(|page| {
            let at = ix;
            ix += 1;
            let Page::Tab(owner, key) = page else {
                return true;
            };
            if owner != project || is_open(key) {
                return true;
            }
            match active {
                Some(new @ TabKey::Conversation(_))
                    if at == last && matches!(key, TabKey::Draft(_)) =>
                {
                    *key = new.clone();
                    true
                }
                _ => false,
            }
        });
        self.stack.dedup();
        self.stack != before
    }

    /// Drops the pages of projects that are gone.
    pub fn retain_projects(&mut self, exists: impl Fn(&str) -> bool) -> bool {
        let before = self.stack.len();
        self.stack.retain(|page| page.project().is_none_or(&exists));
        self.stack.len() != before
    }
}

#[cfg(test)]
#[path = "tests/nav.rs"]
mod tests;
