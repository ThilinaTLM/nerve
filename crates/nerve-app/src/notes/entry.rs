//! One project's scratch notes as this client knows them: what the daemon
//! stores, unsaved drafts, the save on its way and conflicts with other
//! clients. GPUI-free; [`super::NotesModel`] drives it.

use serde::Deserialize;

/// A note as the daemon sends it. Titles exist too; this client neither
/// shows nor changes them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: String,
    pub content: String,
    pub created_at: String,
    /// ISO 8601 in UTC with milliseconds, so later ones compare greater.
    pub updated_at: String,
}

/// Another client changed the note while it had a draft here. Saving waits
/// for the user's choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflict {
    Changed,
    Deleted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// As last read from or written to the daemon.
    stored: Note,
    /// The text on screen while it is not known to be stored.
    draft: Option<String>,
    /// The text of the save on its way.
    saving: Option<String>,
    /// The text of the last save, kept while its outcome is unknown (the
    /// connection broke): reading it back is no conflict.
    sent: Option<String>,
    error: Option<String>,
    conflict: Option<Conflict>,
    pub deleting: bool,
}

impl Entry {
    fn new(note: Note) -> Self {
        Self {
            stored: note,
            draft: None,
            saving: None,
            sent: None,
            error: None,
            conflict: None,
            deleting: false,
        }
    }

    pub fn id(&self) -> &str {
        &self.stored.id
    }

    /// The text on screen.
    pub fn text(&self) -> &str {
        self.draft.as_deref().unwrap_or(&self.stored.content)
    }

    pub fn is_unsaved(&self) -> bool {
        self.draft.is_some()
    }

    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// Why the last save failed; stays until one succeeds.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn conflict(&self) -> Option<Conflict> {
        self.conflict
    }

    /// The user typed. Returns whether there is something to save.
    pub fn edit(&mut self, text: &str) -> bool {
        // While a save is on its way, going back to the stored text is a
        // change too: that save replaces it.
        let differs = text != self.stored.content || self.saving.is_some();
        self.draft = (differs || self.conflict == Some(Conflict::Deleted)).then(|| text.into());
        if self.draft.is_none() {
            self.error = None;
            self.conflict = None;
        }
        self.wants_save()
    }

    fn wants_save(&self) -> bool {
        self.draft.is_some() && self.conflict.is_none() && !self.deleting
    }

    /// Starts a save and returns its text; `None` when there is nothing to
    /// save or one is on its way ([`Self::saved`] asks for the next).
    pub fn begin_save(&mut self) -> Option<String> {
        if !self.wants_save() || self.saving.is_some() {
            return None;
        }
        self.saving = self.draft.clone();
        self.sent = self.draft.clone();
        self.draft.clone()
    }

    /// The daemon stored `note`. Returns whether newer text waits.
    pub fn saved(&mut self, note: Note) -> bool {
        let text = self.saving.take();
        self.sent = None;
        self.error = None;
        // It replaced whatever another client wrote meanwhile.
        self.conflict = None;
        if self.draft == text {
            self.draft = None;
        }
        if note.updated_at >= self.stored.updated_at {
            self.stored = note;
        }
        self.wants_save()
    }

    pub fn save_failed(&mut self, error: String) {
        self.saving = None;
        self.error = Some(error);
    }

    /// The choice after [`Conflict::Changed`]: this client's text...
    pub fn keep_mine(&mut self) {
        self.conflict = None;
    }

    /// ...or the stored one.
    pub fn use_theirs(&mut self) {
        self.conflict = None;
        self.error = None;
        self.draft = None;
    }

    /// Applies the note as the daemon now has it.
    fn read(&mut self, note: Note) {
        // Read before our last save was stored.
        if note.updated_at < self.stored.updated_at {
            return;
        }
        let known =
            note.content == self.stored.content || self.sent.as_ref() == Some(&note.content);
        self.stored = note;
        if self.draft.as_ref() == Some(&self.stored.content) && self.saving.is_none() {
            self.use_theirs();
            self.sent = None;
        } else if self.draft.is_some() && !known {
            self.conflict = Some(Conflict::Changed);
        }
    }
}

/// The notes of one project, newest first. The daemon's own order (most
/// recently changed first) would move a card while the user types in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    entries: Vec<Entry>,
}

impl Notes {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id() == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.id() == id)
    }

    /// Adds a note this client created, unless a list already brought it.
    pub fn insert(&mut self, note: Note) {
        if self.get(&note.id).is_none() {
            self.entries.push(Entry::new(note));
            self.sort();
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.entries.retain(|e| e.id() != id);
    }

    /// Applies the daemon's list. A note missing from it is gone, except when
    /// it has a draft here: then the user decides.
    pub fn read(&mut self, notes: Vec<Note>) {
        self.entries.retain_mut(|entry| {
            if notes.iter().any(|n| n.id == entry.stored.id) {
                return true;
            }
            if entry.draft.is_some() && !entry.deleting {
                entry.conflict = Some(Conflict::Deleted);
                entry.error = None;
            }
            entry.conflict == Some(Conflict::Deleted)
        });
        for note in notes {
            match self.get_mut(&note.id) {
                Some(entry) => entry.read(note),
                None => self.entries.push(Entry::new(note)),
            }
        }
        self.sort();
    }

    fn sort(&mut self) {
        self.entries.sort_by(|a, b| {
            let key = |e: &Entry| (e.stored.created_at.clone(), e.stored.id.clone());
            key(b).cmp(&key(a))
        });
    }
}

#[cfg(test)]
#[path = "tests/entry.rs"]
mod tests;
