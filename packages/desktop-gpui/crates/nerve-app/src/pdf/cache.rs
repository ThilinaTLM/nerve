//! The LRU bitmap cache of the PDF view, keyed by (page, DPI bucket) with a
//! memory budget. Generic over the cached value so it is tested without
//! images.

use std::collections::HashMap;

/// 256 MB, the default budget.
pub const DEFAULT_BUDGET: usize = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub page: usize,
    pub bucket: usize,
}

struct Entry<V> {
    value: V,
    bytes: usize,
    used: u64,
}

pub struct PageCache<V> {
    entries: HashMap<Key, Entry<V>>,
    bytes: usize,
    budget: usize,
    clock: u64,
}

impl<V> PageCache<V> {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            bytes: 0,
            budget,
            clock: 0,
        }
    }

    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn contains(&self, key: Key) -> bool {
        self.entries.contains_key(&key)
    }

    /// Marks the entry as just used.
    pub fn touch(&mut self, key: Key) {
        self.clock += 1;
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.used = self.clock;
        }
    }

    /// The bitmap to show for a page that wants `bucket`: that bucket when
    /// cached, else the nearest cached one above it (downscaled stays sharp),
    /// else the highest below. Returns the bucket found with the value.
    pub fn best_for(&self, page: usize, bucket: usize) -> Option<(usize, &V)> {
        let mut above: Option<(usize, &V)> = None;
        let mut below: Option<(usize, &V)> = None;
        for (key, entry) in &self.entries {
            if key.page != page {
                continue;
            }
            if key.bucket == bucket {
                return Some((bucket, &entry.value));
            }
            if key.bucket > bucket {
                if above.is_none_or(|(b, _)| key.bucket < b) {
                    above = Some((key.bucket, &entry.value));
                }
            } else if below.is_none_or(|(b, _)| key.bucket > b) {
                below = Some((key.bucket, &entry.value));
            }
        }
        above.or(below)
    }

    /// Adds an entry, replacing (and returning) one under the same key.
    pub fn insert(&mut self, key: Key, value: V, bytes: usize) -> Option<V> {
        self.clock += 1;
        let old = self.entries.insert(
            key,
            Entry {
                value,
                bytes,
                used: self.clock,
            },
        );
        self.bytes += bytes;
        old.map(|old| {
            self.bytes -= old.bytes;
            old.value
        })
    }

    /// Evicts least recently used entries until the cache fits its budget,
    /// skipping those `keep` says are needed on screen. Returns the evicted
    /// values so the caller can release them (GPU atlas).
    pub fn evict(&mut self, keep: impl Fn(Key) -> bool) -> Vec<V> {
        let mut evicted = Vec::new();
        if self.bytes <= self.budget {
            return evicted;
        }
        let mut candidates: Vec<(u64, Key)> = self
            .entries
            .iter()
            .filter(|(key, _)| !keep(**key))
            .map(|(key, entry)| (entry.used, *key))
            .collect();
        candidates.sort_unstable();
        for (_, key) in candidates {
            if self.bytes <= self.budget {
                break;
            }
            if let Some(entry) = self.entries.remove(&key) {
                self.bytes -= entry.bytes;
                evicted.push(entry.value);
            }
        }
        evicted
    }

    /// Removes everything and returns the values.
    pub fn clear(&mut self) -> Vec<V> {
        self.bytes = 0;
        self.entries.drain().map(|(_, entry)| entry.value).collect()
    }
}

#[cfg(test)]
#[path = "tests/cache.rs"]
mod tests;
