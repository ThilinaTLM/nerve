//! Seekable queries over an events file. Blocking.

use std::collections::VecDeque;
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::time::Duration;

use nerve_compat::regex::BoundedRegex;
use nerve_compat::text;
use nerve_contracts::{LaunchLogEvent, LaunchLogEventLevel, LaunchLogQuery, LaunchLogQueryMode};

use super::index::{Snapshot, line_seq, scan_lines, scan_lines_reverse};
use crate::ServiceError;

const REGEX_LIMIT: Duration = Duration::from_secs(1);

/// One page of events, before the launch and its files are attached.
#[derive(Debug, PartialEq)]
pub(crate) struct Page {
    pub events: Vec<LaunchLogEvent>,
    pub next_cursor: u64,
    pub first_seq: Option<u64>,
    pub last_seq: Option<u64>,
    pub has_more_before: bool,
    pub has_more_after: bool,
    pub older_before_seq: Option<u64>,
    pub future_since_seq: Option<u64>,
    pub original_event_count: u64,
    pub displayed_event_count: u64,
    pub omitted_event_count: u64,
}

struct Filter {
    contains: Option<String>,
    regex: Option<BoundedRegex>,
}

impl Filter {
    fn new(query: &LaunchLogQuery) -> Result<Option<Self>, ServiceError> {
        let contains = query
            .contains
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(text::to_lower_case);
        let regex = query
            .regex
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(|pattern| {
                BoundedRegex::new(pattern, "i", REGEX_LIMIT).map_err(|error| {
                    // Worded as `new RegExp` does; the detail is this engine's.
                    let detail = error.to_string();
                    let detail = detail.trim_start_matches("SyntaxError: ");
                    ServiceError::internal(format!(
                        "Invalid regular expression: /{pattern}/i: {detail}"
                    ))
                })
            })
            .transpose()?;
        Ok((contains.is_some() || regex.is_some()).then_some(Self { contains, regex }))
    }

    fn matches(&self, event: &LaunchLogEvent) -> Result<bool, ServiceError> {
        if let Some(contains) = &self.contains
            && !text::to_lower_case(&event.line).contains(contains.as_str())
        {
            return Ok(false);
        }
        match &self.regex {
            Some(regex) => regex
                .is_match(&event.line)
                .map_err(|error| ServiceError::internal(error.to_string())),
            None => Ok(true),
        }
    }
}

struct Context<'a> {
    path: &'a Path,
    snapshot: &'a Snapshot,
    query: &'a LaunchLogQuery,
    mode: &'a LaunchLogQueryMode,
    limit: usize,
}

struct Found {
    events: Vec<LaunchLogEvent>,
    matching: u64,
    has_more_before: bool,
    has_more_after: bool,
}

pub(crate) fn query_events(
    path: &Path,
    snapshot: &Snapshot,
    query: &LaunchLogQuery,
) -> Result<Page, ServiceError> {
    let mode = query.mode.unwrap_or(LaunchLogQueryMode::Recent);
    let limit = query.limit.unwrap_or(100) as usize;
    let filter = Filter::new(query)?;
    let context = Context {
        path,
        snapshot,
        query,
        mode: &mode,
        limit,
    };
    let found = match mode {
        LaunchLogQueryMode::Recent if filter.is_none() => recent(&context)?,
        LaunchLogQueryMode::SinceCursor if filter.is_none() && query.before_seq.is_none() => {
            since(&context)?
        }
        LaunchLogQueryMode::FirstFailure => first_failure(&context, filter.as_ref())?,
        _ => streaming(&context, filter.as_ref())?,
    };
    Ok(page(&context, found))
}

fn parse_event(line: &[u8]) -> Option<LaunchLogEvent> {
    let text = nerve_compat::text::decode_utf8(line);
    serde_json::from_str::<LaunchLogEvent>(&nerve_compat::json::replace_lone_surrogates(&text))
        .ok()
        .filter(|event| event.seq > 0)
}

fn recent(context: &Context<'_>) -> io::Result<Found> {
    let Context {
        path,
        snapshot,
        query,
        limit,
        ..
    } = *context;
    let end = match query.before_seq {
        Some(before) if before <= snapshot.last_seq => {
            offset_of_first_seq_at_least(path, snapshot, before)?
        }
        _ => snapshot.bytes,
    };
    let mut newest = Vec::new();
    if end > 0 {
        scan_lines_reverse(path, end, |line| {
            if let Some(event) = parse_event(line) {
                newest.push(event);
                if newest.len() > limit {
                    return ControlFlow::Break(());
                }
            }
            ControlFlow::Continue(())
        })?;
    }
    let has_more_before = newest.len() > limit;
    newest.truncate(limit);
    newest.reverse();
    let has_more_after = newest
        .last()
        .is_some_and(|event| event.seq < snapshot.last_seq);
    Ok(Found {
        events: newest,
        matching: snapshot.count,
        has_more_before,
        has_more_after,
    })
}

fn offset_of_first_seq_at_least(path: &Path, snapshot: &Snapshot, seq: u64) -> io::Result<u64> {
    let (from, _) = snapshot.seek(seq, false);
    let mut found = snapshot.bytes;
    scan_lines(path, from, snapshot.bytes, |line, start, _| {
        if line_seq(line).is_some_and(|value| value >= seq) {
            found = start;
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    })?;
    Ok(found)
}

fn since(context: &Context<'_>) -> io::Result<Found> {
    let Context {
        path,
        snapshot,
        query,
        limit,
        ..
    } = *context;
    let since_seq = query.since_seq.unwrap_or(0);
    let mut events = Vec::new();
    let mut first_ordinal = 0;
    if since_seq < snapshot.last_seq {
        let (offset, mut ordinal) = snapshot.seek(since_seq, true);
        scan_lines(path, offset, snapshot.bytes, |line, _, _| {
            let Some(seq) = line_seq(line) else {
                return ControlFlow::Continue(());
            };
            ordinal += 1;
            if seq <= since_seq {
                return ControlFlow::Continue(());
            }
            let Some(event) = parse_event(line) else {
                return ControlFlow::Continue(());
            };
            if events.is_empty() {
                first_ordinal = ordinal - 1;
            }
            events.push(event);
            if events.len() < limit {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            }
        })?;
    }
    let matching = if events.is_empty() {
        0
    } else {
        snapshot.count - first_ordinal
    };
    let has_more_after = events
        .last()
        .is_some_and(|event| event.seq < snapshot.last_seq);
    Ok(Found {
        events,
        matching,
        has_more_before: false,
        has_more_after,
    })
}

fn streaming(context: &Context<'_>, filter: Option<&Filter>) -> Result<Found, ServiceError> {
    let Context {
        path,
        snapshot,
        query,
        mode,
        limit,
    } = *context;
    let forward = *mode == LaunchLogQueryMode::SinceCursor;
    let since_seq = query.since_seq.unwrap_or(0);
    let from = if forward {
        snapshot.seek(since_seq, true).0
    } else {
        0
    };
    let mut kept: VecDeque<LaunchLogEvent> = VecDeque::new();
    let mut matching = 0_u64;
    let mut candidates = 0_u64;
    let mut failure = None;
    scan_lines(path, from, snapshot.bytes, |line, _, _| {
        let Some(event) = parse_event(line) else {
            return ControlFlow::Continue(());
        };
        let skipped = (forward && event.seq <= since_seq)
            || (*mode == LaunchLogQueryMode::Errors && event.level != LaunchLogEventLevel::Error)
            || (*mode == LaunchLogQueryMode::Warnings && event.level != LaunchLogEventLevel::Warn);
        if skipped {
            return ControlFlow::Continue(());
        }
        match filter.map_or(Ok(true), |filter| filter.matches(&event)) {
            Ok(true) => {}
            Ok(false) => return ControlFlow::Continue(()),
            Err(error) => {
                failure = Some(error);
                return ControlFlow::Break(());
            }
        }
        matching += 1;
        if query.before_seq.is_some_and(|before| event.seq >= before) {
            return ControlFlow::Continue(());
        }
        candidates += 1;
        if forward {
            if kept.len() < limit {
                kept.push_back(event);
            }
        } else {
            kept.push_back(event);
            if kept.len() > limit {
                kept.pop_front();
            }
        }
        ControlFlow::Continue(())
    })?;
    if let Some(error) = failure {
        return Err(error);
    }
    let events: Vec<_> = kept.into();
    let shown = events.len() as u64;
    Ok(Found {
        has_more_before: !forward && candidates > shown,
        has_more_after: if forward {
            matching > shown
        } else {
            matching > candidates
        },
        events,
        matching,
    })
}

fn first_failure(context: &Context<'_>, filter: Option<&Filter>) -> Result<Found, ServiceError> {
    let Context {
        path,
        snapshot,
        query,
        ..
    } = *context;
    let context_lines = query.context_lines.unwrap_or(2) as usize;
    let mut before: VecDeque<LaunchLogEvent> = VecDeque::new();
    let mut window = Vec::new();
    let mut remaining: Option<usize> = None;
    scan_lines(path, 0, snapshot.bytes, |line, _, _| {
        let Some(event) = parse_event(line) else {
            return ControlFlow::Continue(());
        };
        match &mut remaining {
            None => {
                if event.level != LaunchLogEventLevel::Error {
                    before.push_back(event);
                    if before.len() > context_lines {
                        before.pop_front();
                    }
                    return ControlFlow::Continue(());
                }
                window.extend(before.drain(..));
                window.push(event);
                remaining = Some(context_lines);
            }
            Some(left) => {
                window.push(event);
                *left = left.saturating_sub(1);
            }
        }
        if remaining == Some(0) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })?;
    let mut matching = Vec::with_capacity(window.len());
    for event in window {
        if filter.map_or(Ok(true), |filter| filter.matches(&event))? {
            matching.push(event);
        }
    }
    let events: Vec<_> = matching
        .iter()
        .filter(|event| query.before_seq.is_none_or(|before| event.seq < before))
        .cloned()
        .collect();
    let has_more_before = events
        .first()
        .is_some_and(|first| matching.iter().any(|event| event.seq < first.seq));
    let has_more_after = events
        .last()
        .is_some_and(|last| matching.iter().any(|event| event.seq > last.seq));
    Ok(Found {
        events,
        matching: matching.len() as u64,
        has_more_before,
        has_more_after,
    })
}

fn page(context: &Context<'_>, found: Found) -> Page {
    let Found {
        events,
        matching,
        has_more_before,
        has_more_after,
    } = found;
    let first_seq = events.first().map(|event| event.seq);
    let last_seq = events.last().map(|event| event.seq);
    let last = context.snapshot.last_seq;
    let next_cursor = if *context.mode == LaunchLogQueryMode::SinceCursor {
        last_seq.or(context.query.since_seq).unwrap_or(last)
    } else {
        last
    };
    let displayed = events.len() as u64;
    Page {
        events,
        next_cursor,
        first_seq,
        last_seq,
        has_more_before,
        has_more_after,
        older_before_seq: first_seq.filter(|_| has_more_before),
        future_since_seq: last_seq,
        original_event_count: matching,
        displayed_event_count: displayed,
        omitted_event_count: matching.saturating_sub(displayed),
    }
}
