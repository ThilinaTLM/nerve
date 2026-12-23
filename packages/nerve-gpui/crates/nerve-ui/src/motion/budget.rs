//! Entrance budget and ledger (`conversation-motion-budget.ts`,
//! `transcript-entry-motion.ts`). Pure: callers pass a monotonic timestamp.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::time::Duration;

use super::tokens::MotionProfile;

pub const BURST_WINDOW: Duration = Duration::from_millis(160);
pub const COOLDOWN: Duration = Duration::from_millis(240);
pub const COMPACT_THRESHOLD: usize = 4;
pub const MINIMAL_THRESHOLD: usize = 9;
pub const COMPACT_DELAY_STEP: Duration = Duration::from_millis(12);
pub const COMPACT_DELAY_CAP: Duration = Duration::from_millis(60);

/// A profile for a batch of entrances and each one's start delay.
#[derive(Clone, Debug, PartialEq)]
pub struct Allocation {
    pub profile: MotionProfile,
    pub delays: Vec<Duration>,
}

fn profile_for_count(count: usize) -> MotionProfile {
    if count >= MINIMAL_THRESHOLD {
        MotionProfile::Minimal
    } else if count >= COMPACT_THRESHOLD {
        MotionProfile::Compact
    } else {
        MotionProfile::Standard
    }
}

/// Rolling motion budget. It drives no state or timers; callers claim a
/// profile only when a visual transition actually starts.
#[derive(Debug, Default)]
pub struct MotionBudget {
    event_times: Vec<Duration>,
    last_event: Option<Duration>,
    profile: MotionProfile,
}

impl MotionBudget {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allocate_batch(&mut self, now: Duration, count: usize) -> Allocation {
        if count == 0 {
            return Allocation {
                profile: MotionProfile::Standard,
                delays: Vec::new(),
            };
        }
        self.prepare_window(now);
        self.event_times.extend(std::iter::repeat_n(now, count));
        self.last_event = Some(now);
        // Only ever denser within a burst.
        self.profile = self.profile.max(profile_for_count(self.event_times.len()));
        let delays = (0..count)
            .map(|index| match self.profile {
                MotionProfile::Compact => {
                    (COMPACT_DELAY_STEP * index as u32).min(COMPACT_DELAY_CAP)
                }
                _ => Duration::ZERO,
            })
            .collect();
        Allocation {
            profile: self.profile,
            delays,
        }
    }

    pub fn claim(&mut self, now: Duration) -> MotionProfile {
        self.allocate_batch(now, 1).profile
    }

    /// The active profile without registering an event. Continuous motion
    /// (row height followers) reads this so streaming growth never inflates
    /// the burst count.
    pub fn current_profile(&mut self, now: Duration) -> MotionProfile {
        self.prepare_window(now);
        self.profile
    }

    pub fn reset(&mut self) {
        self.event_times.clear();
        self.last_event = None;
        self.profile = MotionProfile::Standard;
    }

    fn prepare_window(&mut self, now: Duration) {
        if self
            .last_event
            .is_some_and(|last| now.saturating_sub(last) >= COOLDOWN)
        {
            self.reset();
        }
        let cutoff = now.saturating_sub(BURST_WINDOW);
        self.event_times.retain(|time| *time >= cutoff);
    }
}

/// One pending entrance. `token` identifies it for `claim`.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrance {
    pub token: u64,
    pub profile: MotionProfile,
    pub delay: Duration,
}

/// Per-conversation one-shot entrance ledger. The first projection of a
/// scope (initial history) is seeded without motion; later eligible keys get
/// an entrance that can be claimed once. Seen keys stay for the scope, so
/// replay gaps and virtualised remounts never make an old row look new.
#[derive(Debug)]
pub struct EntranceLedger<K> {
    scope: Option<String>,
    seeded: bool,
    sequence: u64,
    seen: HashSet<K>,
    pending: HashMap<K, Entrance>,
    budget: MotionBudget,
}

impl<K> Default for EntranceLedger<K> {
    fn default() -> Self {
        Self {
            scope: None,
            seeded: false,
            sequence: 0,
            seen: HashSet::new(),
            pending: HashMap::new(),
            budget: MotionBudget::new(),
        }
    }
}

impl<K: Clone + Eq + Hash> EntranceLedger<K> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register the current rows (`(key, eligible)`, in order) and return the
    /// pending entrances among them.
    pub fn project(
        &mut self,
        scope: &str,
        now: Duration,
        candidates: &[(K, bool)],
    ) -> HashMap<K, Entrance> {
        if self.scope.as_deref() != Some(scope) {
            self.reset(scope);
        }
        if !self.seeded {
            self.seen
                .extend(candidates.iter().map(|(key, _)| key.clone()));
            self.seeded = true;
            return HashMap::new();
        }

        let mut additions = Vec::new();
        for (key, eligible) in candidates {
            if !self.seen.insert(key.clone()) || !eligible {
                continue;
            }
            self.sequence += 1;
            additions.push((key.clone(), self.sequence));
        }
        if !additions.is_empty() {
            let allocation = self.budget.allocate_batch(now, additions.len());
            for (index, (key, token)) in additions.into_iter().enumerate() {
                self.pending.insert(
                    key,
                    Entrance {
                        token,
                        profile: allocation.profile,
                        delay: allocation.delays.get(index).copied().unwrap_or_default(),
                    },
                );
            }
        }

        let projected: HashSet<&K> = candidates.iter().map(|(key, _)| key).collect();
        self.pending.retain(|key, _| projected.contains(key));
        candidates
            .iter()
            .filter_map(|(key, _)| self.pending.get(key).map(|e| (key.clone(), e.clone())))
            .collect()
    }

    /// Acknowledge an entrance before it starts; false when already claimed
    /// or replaced.
    pub fn claim(&mut self, key: &K, token: u64) -> bool {
        if self.pending.get(key).map(|e| e.token) != Some(token) {
            return false;
        }
        self.pending.remove(key);
        true
    }

    fn reset(&mut self, scope: &str) {
        self.scope = Some(scope.to_owned());
        self.seeded = false;
        self.seen.clear();
        self.pending.clear();
    }
}

#[cfg(test)]
#[path = "tests/budget.rs"]
mod tests;
