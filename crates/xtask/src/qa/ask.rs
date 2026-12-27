//! `xtask qa ask`: one prompt, and what the agent did until it rests.

use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::transcript::Printer;
use super::{USAGE, connect, flag, option, request, running, runtime};
use crate::scenario::client::{Connection, Inbox};
use crate::slot::Slot;

const OPERATIONS: [&str; 5] = [
    "project.list",
    "conversation.create",
    "conversation.getSnapshot",
    "conversation.getEventsSince",
    "input.submit",
];
/// How long a conversation rests before it counts as finished: the report of a
/// sub-agent wakes its lead a moment after the sub-agent itself ended.
const REST: Duration = Duration::from_millis(400);

struct Prompt {
    text: String,
    conversation: Option<String>,
    rules: Option<String>,
    timeout: Duration,
    full: bool,
}

pub fn run(mut args: Vec<String>) -> Result<ExitCode, String> {
    let conversation = option(&mut args, "--conversation")?;
    let rules = option(&mut args, "--rules")?;
    let timeout = match option(&mut args, "--timeout")? {
        Some(text) => text.parse().map_err(|_| "--timeout takes seconds")?,
        None => 180,
    };
    let full = flag(&mut args, "--full");
    let slot = running(&mut args)?;
    let [text] = args.as_slice() else {
        return Err(USAGE.to_owned());
    };
    if conversation.is_some() && rules.is_some() {
        return Err("--rules is for a new conversation".to_owned());
    }
    let prompt = Prompt {
        text: text.clone(),
        conversation,
        rules,
        timeout: Duration::from_secs(timeout),
        full,
    };
    runtime()?.block_on(ask(&slot, &prompt))
}

/// A new ID; the prefix is what the server's own IDs have.
fn id(prefix: &str) -> String {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis());
    format!("{prefix}_qa{time}{}", std::process::id())
}

async fn create(connection: &Connection, prompt: &Prompt) -> Result<String, String> {
    let projects = request(connection, "project.list", json!({})).await?;
    let project = projects
        .as_array()
        .or(projects["projects"].as_array())
        .and_then(|list| list.iter().find(|p| p["name"] == "QA").or(list.first()))
        .and_then(|project| project["id"].as_str())
        .ok_or("the slot has no project; add one first")?;
    let conversation = id("conv");
    let mut overrides = json!({});
    if let Some(rules) = &prompt.rules {
        overrides["permissionRuleSetId"] = json!(rules);
    }
    let title: String = prompt.text.chars().take(60).collect();
    let params = json!({ "id": conversation, "projectId": project, "title": title,
        "config": {}, "overrides": overrides });
    request(connection, "conversation.create", params).await?;
    Ok(conversation)
}

async fn snapshot(connection: &Connection, conversation: &str) -> Result<Value, String> {
    let params = json!({ "conversationId": conversation });
    request(connection, "conversation.getSnapshot", params).await
}

async fn ask(slot: &Slot, prompt: &Prompt) -> Result<ExitCode, String> {
    let connection = connect(slot, "conversations", &OPERATIONS, &Inbox::default()).await?;
    let conversation = match &prompt.conversation {
        Some(conversation) => conversation.clone(),
        None => create(&connection, prompt).await?,
    };
    println!("conversation {conversation} on slot {}", slot.number);
    let before = snapshot(&connection, &conversation).await?;
    let mut sequence = before["lastSequence"].as_u64().unwrap_or(0);
    let input = id("input");
    let submit = json!({ "conversationId": conversation, "inputId": input,
        "text": prompt.text, "source": "user" });
    request(&connection, "input.submit", submit).await?;

    let started = Instant::now();
    let printer = Printer::new(prompt.full);
    let (mut delivered, mut resting) = (false, None::<Instant>);
    loop {
        let params = json!({ "conversationId": conversation, "sequence": sequence });
        let events = request(&connection, "conversation.getEventsSince", params).await?;
        for event in events.as_array().into_iter().flatten() {
            sequence = sequence.max(event["sequence"].as_u64().unwrap_or(0));
            delivered |= event["inputId"] == input.as_str();
            printer.event(event);
        }
        let now = snapshot(&connection, &conversation).await?;
        let state = State::of(&now);
        let behind = now["lastSequence"].as_u64().unwrap_or(0) > sequence;
        if delivered && !behind && state != State::Busy {
            let since = *resting.get_or_insert_with(Instant::now);
            if since.elapsed() >= REST {
                let seconds = (started.elapsed() - REST).as_secs_f32();
                return Ok(finish(slot, &now, &state, seconds));
            }
        } else {
            resting = None;
        }
        if started.elapsed() > prompt.timeout {
            return Err(format!(
                "still running after {:?}; it goes on. Inspect it with\n  \
                 python3 .nerve/skills/nerve-debug/scripts/nerve_debug.py --home {} overview {conversation}",
                prompt.timeout,
                slot.home.display()
            ));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[derive(Debug, PartialEq)]
enum State {
    Busy,
    /// It needs an answer, or one of its sub-agents does.
    Waiting,
    Ended(String),
}

impl State {
    fn of(snapshot: &Value) -> Self {
        let status = |value: &Value| value["status"].as_str().unwrap_or_default().to_owned();
        let own = status(&snapshot["conversation"]);
        let children: Vec<String> = snapshot["children"]
            .as_array()
            .into_iter()
            .flatten()
            .map(status)
            .collect();
        let queued = snapshot["queue"].as_array().is_some_and(|q| !q.is_empty());
        if own == "waiting" || children.iter().any(|child| child == "waiting") {
            State::Waiting
        } else if own == "running" || queued || children.iter().any(|child| child == "running") {
            State::Busy
        } else {
            State::Ended(own)
        }
    }
}

/// Says how it ended: 0 idle, 1 failed or interrupted, 3 waiting for an answer.
fn finish(slot: &Slot, snapshot: &Value, state: &State, seconds: f32) -> ExitCode {
    let running = snapshot["asyncBash"].as_array().into_iter().flatten();
    for command in running.filter(|command| command["status"] == "running") {
        println!("background  still running: {}", command["command"]);
    }
    match state {
        State::Ended(status) => {
            println!("{status} after {seconds:.1} s");
            if status == "idle" {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        _ => {
            println!("waiting after {seconds:.1} s");
            for call in snapshot["toolCalls"].as_array().into_iter().flatten() {
                let kind = call["interaction"]["kind"].as_str().unwrap_or("nothing");
                println!(
                    "  {} {} waits for {kind}",
                    call["toolName"].as_str().unwrap_or("?"),
                    call["arguments"]
                );
                if kind == "approval" {
                    for decision in ["approve", "deny"] {
                        let answer = json!({ "toolCallId": call["id"],
                            "resolutionRequestId": id("resolve"),
                            "resolution": { "kind": "approval", "decision": decision } });
                        println!(
                            "  {decision}: cargo xtask qa rpc --slot {} interaction.resolve '{answer}'",
                            slot.number
                        );
                    }
                }
            }
            ExitCode::from(3)
        }
    }
}

#[cfg(test)]
#[path = "tests/ask.rs"]
mod tests;
