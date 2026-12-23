//! The attention island's state as pure transitions (the web's
//! `application/attention-island/attention-island.ts`) and the small texts of
//! its rows (`presentation/activity/attention-island.ts`).

use std::collections::HashSet;

/// What an arrival line announces. Trust (configuration that needs the user's
/// trust) always comes before conversations that wait for an answer.
/// Long-running work arrives too, but never waits in line and never covers
/// what waits for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arrival {
    Trust(String),
    Conversation(String),
    Work { key: String, finished: bool },
}

impl Arrival {
    fn is_work(&self) -> bool {
        matches!(self, Arrival::Work { .. })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    /// One new item shows on one line, then settles.
    Arrival,
    /// The bell with the count of the highest level waiting.
    #[default]
    Compact,
    /// The lists.
    Expanded,
    /// Hidden, with the transcript marker, until a new trust item arrives.
    Later,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct IslandState {
    pub phase: Phase,
    pub arrival: Option<Arrival>,
    /// Arrivals waiting their turn, trust first; never work.
    pub queue: Vec<Arrival>,
    /// Work that finished since the list was last folded: "Just finished".
    pub recent_work: Vec<String>,
    /// Bumped on every trust arrival: the transcript marker pulses again.
    pub trust_arrivals: u64,
    seen_trust: HashSet<String>,
    seen_conversations: HashSet<String>,
    /// Trust scopes (projects, or "") whose first read was recorded quietly.
    trust_baselines: HashSet<String>,
    conversations_baselined: bool,
}

impl IslandState {
    fn show(&mut self, next: Arrival) {
        self.phase = Phase::Arrival;
        if matches!(next, Arrival::Trust(_)) {
            self.trust_arrivals += 1;
        }
        self.arrival = Some(next);
    }

    /// The current arrival is done: the next one in line shows, else the bell.
    pub fn settle(&mut self) {
        if self.phase != Phase::Arrival {
            return;
        }
        if self.queue.is_empty() {
            self.phase = Phase::Compact;
            self.arrival = None;
        } else {
            let next = self.queue.remove(0);
            self.show(next);
        }
    }

    /// Queues arrivals. Later lets only trust through; the open list shows
    /// them anyway.
    fn enqueue(&mut self, mut arrivals: Vec<Arrival>) {
        if self.phase == Phase::Expanded {
            return;
        }
        if self.phase == Phase::Later {
            arrivals.retain(|a| matches!(a, Arrival::Trust(_)));
        }
        if arrivals.is_empty() {
            return;
        }
        self.queue.extend(arrivals);
        self.queue.sort_by_key(|a| !matches!(a, Arrival::Trust(_)));
        // What waits for the user replaces a work line at once.
        if self.phase == Phase::Arrival && !self.arrival.as_ref().is_some_and(Arrival::is_work) {
            return;
        }
        let next = self.queue.remove(0);
        self.show(next);
    }

    /// Records the trust items read for one scope. The first read of a scope
    /// is what was already waiting: quiet. Keys never seen before arrive.
    pub fn observe_trust(&mut self, scope: &str, keys: &[String]) {
        let fresh: Vec<&String> = keys
            .iter()
            .filter(|k| !self.seen_trust.contains(*k))
            .collect();
        let arrivals = fresh.iter().map(|k| Arrival::Trust((*k).clone())).collect();
        self.seen_trust.extend(keys.iter().cloned());
        if self.trust_baselines.insert(scope.to_string()) {
            return;
        }
        self.enqueue(arrivals);
    }

    /// Records the conversations waiting for the user, as `(key,
    /// conversation)`. The first read is quiet; the conversation already open
    /// never arrives, and an item arrives only once.
    pub fn observe_conversations(&mut self, items: &[(String, String)], open: Option<&str>) {
        let arrivals = items
            .iter()
            .filter(|(key, _)| !self.seen_conversations.contains(key))
            .filter(|(_, conversation)| Some(conversation.as_str()) != open)
            .map(|(key, _)| Arrival::Conversation(key.clone()))
            .collect();
        self.seen_conversations
            .extend(items.iter().map(|(key, _)| key.clone()));
        if !self.conversations_baselined {
            self.conversations_baselined = true;
            return;
        }
        self.enqueue(arrivals);
    }

    /// Work arrives on one line unless something waiting for the user shows.
    /// A finished stage is remembered for "Just finished" even when it does
    /// not show. Later and the open list take no lines.
    pub fn arrive_work(&mut self, key: &str, finished: bool) {
        if finished && !self.recent_work.iter().any(|k| k == key) {
            self.recent_work.push(key.to_string());
        }
        if matches!(self.phase, Phase::Later | Phase::Expanded) {
            return;
        }
        if self.phase == Phase::Arrival && !self.arrival.as_ref().is_some_and(Arrival::is_work) {
            return;
        }
        self.show(Arrival::Work {
            key: key.to_string(),
            finished,
        });
    }

    /// Drops arrivals for items that no longer wait or work that is gone.
    pub fn prune(
        &mut self,
        trust: &HashSet<String>,
        conversations: &HashSet<String>,
        work: &HashSet<String>,
    ) {
        let listed = |arrival: &Arrival| match arrival {
            Arrival::Work { key, .. } => work.contains(key),
            Arrival::Trust(key) => trust.contains(key),
            Arrival::Conversation(key) => conversations.contains(key),
        };
        self.queue.retain(&listed);
        self.recent_work.retain(|key| work.contains(key));
        if self.arrival.as_ref().is_some_and(|a| !listed(a)) {
            self.phase = Phase::Arrival;
            self.settle();
        }
    }

    pub fn expand(&mut self) {
        self.phase = Phase::Expanded;
        self.arrival = None;
        self.queue.clear();
    }

    /// Folding the list reads what just finished.
    pub fn collapse(&mut self) {
        if self.phase == Phase::Expanded {
            self.phase = Phase::Compact;
            self.recent_work.clear();
        }
    }

    /// Leaves the arrival or list for the review dialog or a conversation.
    pub fn dismiss(&mut self) {
        if self.phase == Phase::Later {
            return;
        }
        self.phase = Phase::Compact;
        self.arrival = None;
        self.queue.clear();
        self.recent_work.clear();
    }

    /// Hides the island and the marker until a new trust item arrives.
    pub fn later(&mut self) {
        self.phase = Phase::Later;
        self.arrival = None;
        self.queue.clear();
    }

    /// The island replaces the bell while anything waits or work runs, while
    /// a line shows, and while the list is open; unless folded away.
    pub fn shown(&self, trust: usize, conversations: usize, work: usize) -> bool {
        if self.phase == Phase::Later {
            return false;
        }
        trust + conversations + work > 0
            || (self.phase == Phase::Arrival && self.arrival.is_some())
            || (self.phase == Phase::Expanded && !self.recent_work.is_empty())
    }

    /// The transcript marker shows trust items only.
    pub fn marker_shown(&self, trust: usize) -> bool {
        self.phase != Phase::Later && trust > 0
    }
}

/// "3/12" for multi-item work, nothing for one item.
pub fn work_count(progress: Option<(f64, f64)>) -> String {
    match progress {
        Some((done, total)) if total > 1. => format!("{}/{}", done.min(total), total),
        _ => String::new(),
    }
}

/// The compact label: "3/12" for one, "2 · 42%" for several running.
pub fn work_compact_label(progress: &[Option<(f64, f64)>]) -> String {
    if let [only] = progress {
        return work_count(*only);
    }
    let total: f64 = progress.iter().flatten().map(|(_, total)| total).sum();
    let done: f64 = progress
        .iter()
        .flatten()
        .map(|(done, total)| done.min(*total))
        .sum();
    if total > 0. {
        format!(
            "{} · {}%",
            progress.len(),
            (done / total * 100.).round() as i64
        )
    } else {
        progress.len().to_string()
    }
}

/// The marker's text: "3 waiting for your review".
pub fn waiting_label(count: usize) -> String {
    format!("{count} waiting for your review")
}

#[cfg(test)]
#[path = "tests/island.rs"]
mod tests;
