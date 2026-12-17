//! Connects to a running daemon and exercises the read path:
//! `cargo run -p nerve-client --example smoke -- <nerve-home> [--all]`.
//! With `--all`, decodes every conversation's snapshot and full history and
//! reports failures by kind, which catches drift between the generated types
//! and real data.

use std::collections::BTreeMap;
use std::num::NonZeroU64;

use futures::StreamExt;
use nerve_client::contracts::operations::{
    ConversationGetHistory, ConversationGetSnapshot, ConversationList, ProjectList,
};
use nerve_client::contracts::{
    ConversationGetHistoryParams, ConversationGetSnapshotParams, ConversationListParams,
    ProjectListParams,
};
use nerve_client::{Channel, Client, ClientError, ClientEvent, DaemonTarget, default_home};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let home = args.next().map(Into::into).unwrap_or_else(default_home);
    let rest: Vec<String> = args.collect();
    let all = rest.iter().any(|arg| arg == "--all");
    let only = rest
        .iter()
        .position(|arg| arg == "--conversation")
        .and_then(|i| rest.get(i + 1).cloned());
    let (client, mut events) = Client::connect(DaemonTarget::new(home), Channel::Conversations);
    futures::executor::block_on(async move {
        while let Some(event) = events.next().await {
            match event {
                ClientEvent::Connected { session_id } => {
                    println!("connected: {session_id}");
                    break;
                }
                ClientEvent::Disconnected { reason, .. } => anyhow::bail!("disconnected: {reason}"),
                _ => {}
            }
        }
        let projects = client
            .request::<ProjectList>(&ProjectListParams::default())
            .await?;
        println!("{} projects", projects.len());
        let mut failures: BTreeMap<String, (usize, String)> = BTreeMap::new();
        let mut record = |error: ClientError, conversation: &str| {
            let message = error.to_string();
            // Group by the message with array indices removed.
            let key = message
                .split(['[', ']'])
                .enumerate()
                .filter(|(i, _)| i % 2 == 0)
                .map(|(_, part)| part)
                .collect::<String>();
            let entry = failures.entry(key).or_insert((0, conversation.to_string()));
            entry.0 += 1;
        };
        let (mut conversations_seen, mut events_seen) = (0, 0);
        for project in projects.iter() {
            let conversations = client
                .request::<ConversationList>(&ConversationListParams {
                    project_id: project.id.clone(),
                    parent_conversation_id: None,
                })
                .await?;
            println!("  {} — {} conversations", project.name, conversations.len());
            let take = if all || only.is_some() { usize::MAX } else { 3 };
            for conversation in conversations.iter().take(take) {
                if only.as_ref().is_some_and(|id| *id != conversation.id) {
                    continue;
                }
                conversations_seen += 1;
                let started = std::time::Instant::now();
                if let Err(e) = client
                    .request::<ConversationGetSnapshot>(&ConversationGetSnapshotParams {
                        conversation_id: conversation.id.clone(),
                    })
                    .await
                {
                    record(e, &conversation.id);
                }
                if only.is_some() {
                    println!("    snapshot in {:?}", started.elapsed());
                }
                let mut before = None;
                loop {
                    let page = client
                        .request::<ConversationGetHistory>(&ConversationGetHistoryParams {
                            conversation_id: conversation.id.clone(),
                            before_event_id: before.clone(),
                            limit: NonZeroU64::new(1000).unwrap(),
                        })
                        .await;
                    match page {
                        Ok(page) if !page.is_empty() => {
                            events_seen += page.len();
                            before = page.last().map(event_id);
                            if page.len() < 1000 || !all {
                                break;
                            }
                        }
                        Ok(_) => break,
                        Err(e) => {
                            record(e, &conversation.id);
                            break;
                        }
                    }
                }
            }
        }
        println!("decoded {conversations_seen} conversations, {events_seen} events");
        for (message, (count, example)) in &failures {
            println!("FAIL ×{count} (e.g. {example}): {message}");
        }
        if !failures.is_empty() {
            anyhow::bail!("{} kinds of decode failures", failures.len());
        }
        anyhow::Ok(())
    })
}

fn event_id(event: &nerve_client::contracts::ConversationEvent) -> String {
    serde_json::to_value(event)
        .ok()
        .and_then(|v| v.get("id").and_then(|id| id.as_str()).map(str::to_string))
        .unwrap_or_default()
}
