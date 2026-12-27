//! Bounded, read-only ranking context from the server's own history. No file is read.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use nerve_contracts::CompletionScope;
use serde_json::Value;

use super::is_unsafe_query;
use super::ranking::CompletionContext;
use crate::ServiceError;

pub struct ConversationMeta {
    pub project_id: String,
    pub last_sequence: u64,
}

pub trait ConversationHistory: Send + Sync {
    fn metadata(&self, conversation_id: &str) -> Result<ConversationMeta, ServiceError>;
    /// The newest `limit` events in their wire form.
    fn history(&self, conversation_id: &str, limit: usize) -> Result<Vec<Value>, ServiceError>;
    fn project_directory(&self, project_id: &str) -> Result<PathBuf, ServiceError>;
}

struct Cached {
    conversation_id: String,
    sequence: u64,
    root: PathBuf,
    context: CompletionContext,
}

/// Keeps the context of the last 32 conversations.
pub struct CompletionContextReader {
    history: Arc<dyn ConversationHistory>,
    cache: Mutex<Vec<Cached>>,
}

impl CompletionContextReader {
    pub fn new(history: Arc<dyn ConversationHistory>) -> Self {
        Self {
            history,
            cache: Mutex::new(Vec::new()),
        }
    }

    /// Rejects an unknown project and a conversation of another project.
    pub fn authorize(&self, scope: &CompletionScope) -> Result<(), ServiceError> {
        self.history.project_directory(&scope.project_id)?;
        if let Some(id) = &scope.conversation_id
            && self.history.metadata(id)?.project_id != scope.project_id
        {
            return Err(ServiceError::internal(
                "Conversation belongs to another project",
            ));
        }
        Ok(())
    }

    pub fn read(&self, scope: &CompletionScope) -> Result<CompletionContext, ServiceError> {
        let Some(id) = &scope.conversation_id else {
            return Ok(CompletionContext::default());
        };
        let metadata = self.history.metadata(id)?;
        if metadata.project_id != scope.project_id {
            return Err(ServiceError::internal(
                "Conversation belongs to another project",
            ));
        }
        let root = self.history.project_directory(&scope.project_id)?;
        let lock = || self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = lock().iter().find(|cached| {
            &cached.conversation_id == id
                && cached.sequence == metadata.last_sequence
                && cached.root == root
        }) {
            return Ok(cached.context.clone());
        }
        let context = read_events(&root, id, &self.history.history(id, 64)?);
        let mut cache = lock();
        cache.retain(|cached| &cached.conversation_id != id);
        if cache.len() >= 32 {
            cache.remove(0);
        }
        cache.push(Cached {
            conversation_id: id.clone(),
            sequence: metadata.last_sequence,
            root,
            context: context.clone(),
        });
        Ok(context)
    }
}

/// An insertion-ordered set of at most 128 project paths.
fn add(root: &Path, value: &str, target: &mut Vec<String>) {
    if nerve_compat::utf16::len(value) > 4096 || target.len() >= 128 {
        return;
    }
    let value = value
        .strip_prefix('@')
        .map_or(value, |rest| rest.strip_prefix("file:").unwrap_or(rest));
    let normalized = value.replace('\\', "/");
    let normalized = normalized.trim_end_matches([')', ',', ';']);
    let path = match Path::new(normalized) {
        path if path.is_absolute() => match path.strip_prefix(root) {
            Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
            // Outside the project.
            Err(_) => return,
        },
        _ => normalized.to_owned(),
    };
    if path.is_empty() || is_unsafe_query(&path) {
        return;
    }
    let path = path.strip_suffix('/').unwrap_or(&path).to_owned();
    if !target.contains(&path) {
        target.push(path);
    }
}

/// The path after each `@`, up to whitespace or the next `@`; `file:` is part of the syntax.
fn mentions(text: &str) -> impl Iterator<Item = &str> {
    let run = |s: &str| {
        s.find(|c| c == '@' || nerve_compat::text::is_whitespace(c))
            .unwrap_or(s.len())
    };
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            let at = rest.find('@')?;
            rest = &rest[at + 1..];
            let start = rest
                .strip_prefix("file:")
                .filter(|after| run(after) > 0)
                .unwrap_or(rest);
            let (token, after) = start.split_at(run(start));
            if !token.is_empty() {
                rest = after;
                return Some(token);
            }
        }
    })
}

fn read_events(root: &Path, conversation_id: &str, events: &[Value]) -> CompletionContext {
    let mut context = CompletionContext::default();
    for event in events {
        if event["conversationId"] != conversation_id {
            continue;
        }
        let payload = &event["payload"];
        if event["type"] == "user_message" {
            let text = payload["text"].as_str().unwrap_or("");
            for token in mentions(nerve_compat::utf16::truncate(text, 32_768)) {
                let reference = token.split_once(':').is_some_and(|(prefix, _)| {
                    ["pr", "issue", "launch", "skill", "tool", "agent", "profile"].contains(&prefix)
                });
                if !reference {
                    add(root, token, &mut context.referenced_paths);
                }
            }
        } else if event["type"] == "tool_call_response" && payload["outcome"] == "completed" {
            let args = &payload["arguments"];
            let edit = matches!(payload["toolName"].as_str(), Some("edit" | "write"));
            let target = if edit {
                &mut context.edited_paths
            } else {
                &mut context.referenced_paths
            };
            // A command string is deliberately neither a path nor a completion source.
            let first = if args["path"].is_null() {
                &args["filePath"]
            } else {
                &args["path"]
            };
            if let Some(path) = first.as_str() {
                add(root, path, target);
            }
            for path in args["paths"].as_array().into_iter().flatten().take(32) {
                if let Some(path) = path.as_str() {
                    add(root, path, target);
                }
            }
        }
    }
    context
}
