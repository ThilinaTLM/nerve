//! Page text of one document, extracted on demand and kept in an LRU cache
//! with a memory budget. Shared by the view (visible pages, copy) and find's
//! background scan, so a page is extracted once while it stays cached.

use std::sync::{Arc, Mutex, PoisonError};

use super::cache::{Key, PageCache};
use super::engine::{PageText, SharedEngine};

/// 64 MB: the text of a ~750-page manual.
pub const TEXT_BUDGET: usize = 64 * 1024 * 1024;

pub struct TextStore {
    engine: SharedEngine,
    cache: Mutex<PageCache<Arc<PageText>>>,
}

fn key(page: usize) -> Key {
    Key { page, bucket: 0 }
}

impl TextStore {
    pub fn new(engine: SharedEngine, budget: usize) -> Arc<Self> {
        Arc::new(Self {
            engine,
            cache: Mutex::new(PageCache::new(budget)),
        })
    }

    pub fn page_count(&self) -> usize {
        self.engine.page_sizes().len()
    }

    /// The page's text if it is cached; marks it used.
    pub fn cached(&self, page: usize) -> Option<Arc<PageText>> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let text = cache.best_for(page, 0).map(|(_, text)| text.clone());
        if text.is_some() {
            cache.touch(key(page));
        }
        text
    }

    /// The page's text, extracting it on a miss (blocks: call from a
    /// background thread). A page that fails to extract has no text.
    pub fn load(&self, page: usize) -> Arc<PageText> {
        if let Some(text) = self.cached(page) {
            return text;
        }
        let text = Arc::new(self.engine.extract_text(page).unwrap_or_else(|error| {
            tracing::warn!("pdf: text of page {}: {error}", page + 1);
            PageText::default()
        }));
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.insert(key(page), text.clone(), text.bytes() + 64);
        cache.evict(|k| k.page == page);
        text
    }
}
