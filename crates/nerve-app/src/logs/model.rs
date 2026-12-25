//! The logs tab's state: the filters and the pages loaded for them
//! (`logs-pane-controller.ts`). Every filter change starts a new generation,
//! so a late reply for old filters is dropped.

use std::collections::HashSet;

use nerve_client::contracts::{
    ApplicationLogLevel, ApplicationLogPruneRequest, ApplicationLogQuery,
    ApplicationLogQueryResponse, ApplicationLogRecord, ApplicationLogSource,
};

const PAGE_SIZE: u64 = 200;

#[derive(Default)]
pub struct LogsModel {
    /// Newest first.
    pub rows: Vec<ApplicationLogRecord>,
    pub level: Option<ApplicationLogLevel>,
    pub source: Option<ApplicationLogSource>,
    pub component: String,
    pub contains: String,
    pub has_more_before: bool,
    pub loading: bool,
    pub loading_earlier: bool,
    pub pruning: bool,
    pub error: Option<String>,
    pub history_error: Option<String>,
    generation: u64,
}

fn text(value: &str) -> Option<String> {
    Some(value.trim().to_string()).filter(|v| !v.is_empty())
}

impl LogsModel {
    pub fn filters(&self) -> ApplicationLogPruneRequest {
        ApplicationLogPruneRequest {
            level: self.level.clone(),
            source: self.source.clone(),
            component: text(&self.component),
            contains: text(&self.contains),
            ..Default::default()
        }
    }

    pub fn filtered(&self) -> bool {
        self.filters() != ApplicationLogPruneRequest::default()
    }

    fn query(&self, before_seq: Option<u64>) -> ApplicationLogQuery {
        let filters = self.filters();
        ApplicationLogQuery {
            level: filters.level,
            source: filters.source,
            component: filters.component,
            contains: filters.contains,
            before_seq,
            limit: Some(PAGE_SIZE),
            ..Default::default()
        }
    }

    /// Call after changing a filter.
    pub fn invalidate(&mut self) {
        self.generation += 1;
        self.has_more_before = false;
        self.loading_earlier = false;
        self.history_error = None;
    }

    pub fn start_refresh(&mut self) -> (u64, ApplicationLogQuery) {
        self.generation += 1;
        self.loading = true;
        self.loading_earlier = false;
        self.error = None;
        self.history_error = None;
        (self.generation, self.query(None))
    }

    pub fn finish_refresh(
        &mut self,
        generation: u64,
        result: Result<ApplicationLogQueryResponse, String>,
    ) {
        if generation != self.generation {
            return;
        }
        self.loading = false;
        match result {
            Ok(mut reply) => {
                reply.logs.reverse();
                self.rows = reply.logs;
                self.has_more_before = reply.has_more_before;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// The next older page, unless there is none or one is on its way.
    pub fn start_earlier(&mut self) -> Option<(u64, ApplicationLogQuery)> {
        let before = self.rows.last()?.seq;
        if !self.has_more_before || self.loading || self.loading_earlier {
            return None;
        }
        self.loading_earlier = true;
        self.history_error = None;
        Some((self.generation, self.query(Some(before))))
    }

    pub fn finish_earlier(
        &mut self,
        generation: u64,
        result: Result<ApplicationLogQueryResponse, String>,
    ) {
        if generation != self.generation {
            return;
        }
        self.loading_earlier = false;
        match result {
            Ok(mut reply) => {
                reply.logs.reverse();
                let loaded: HashSet<&str> = self.rows.iter().map(|r| r.id.as_str()).collect();
                reply.logs.retain(|r| !loaded.contains(r.id.as_str()));
                self.rows.append(&mut reply.logs);
                self.has_more_before = reply.has_more_before;
            }
            Err(e) => self.history_error = Some(e),
        }
    }

    /// The components of the loaded records, sorted; the chosen one stays.
    pub fn components(&self) -> Vec<String> {
        let mut all: Vec<String> = self
            .rows
            .iter()
            .map(|r| r.component.clone())
            .chain(text(&self.component))
            .collect();
        all.sort_by_key(|c| (c.to_lowercase(), c.clone()));
        all.dedup();
        all
    }

    pub fn prune_description(&self) -> &'static str {
        if self.filtered() {
            "This removes every stored Nerve application log matching the current filters, including entries that are not loaded. New request logs may appear immediately after pruning."
        } else {
            "This removes every stored Nerve application log, including entries that are not loaded. New request logs may appear immediately after pruning."
        }
    }
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
