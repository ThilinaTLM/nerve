//! Sends one prompt to a running daemon over the protocol and prints what comes
//! back: `cargo run -p nerve-server --example prompt -- <nerve-home> <project-dir> <text>`.

use std::time::Duration;

use futures::StreamExt;
use nerve_client::{
    Channel, Client, ClientEvent, DaemonTarget, StreamCursor, conversation_stream, create_id,
};
use nerve_contracts::operations::{ConversationCreate, InputSubmit, ProjectCreate};
use serde_json::{Value, json};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let (Some(home), Some(directory), Some(text)) = (args.next(), args.next(), args.next()) else {
        anyhow::bail!("usage: prompt <nerve-home> <project-dir> <text>");
    };
    let (client, mut events) = Client::connect(DaemonTarget::new(home), Channel::Conversations);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        while let Some(event) = events.next().await {
            match event {
                ClientEvent::Connected { .. } => break,
                ClientEvent::Disconnected { reason, .. } => anyhow::bail!("disconnected: {reason}"),
                _ => {}
            }
        }
        let project = create_id("proj");
        let conversation = create_id("conv");
        client
            .request_json::<ProjectCreate>(
                json!({ "id": project, "name": "prompt", "directory": directory }),
            )
            .await?;
        client
            .request_json::<ConversationCreate>(json!({
                "id": conversation, "projectId": project, "title": "Prompt", "config": {},
            }))
            .await?;
        client.subscribe(vec![StreamCursor {
            stream: conversation_stream(&conversation),
            processed_seq: 0,
        }]);
        client
            .request_json::<InputSubmit>(json!({
                "conversationId": conversation, "inputId": create_id("input"), "text": text,
                "source": "user",
            }))
            .await?;
        let (mut deltas, mut busy) = (0, false);
        let wait = async {
            while let Some(event) = events.next().await {
                match event {
                    ClientEvent::StreamEvents { events, .. } => {
                        for event in events {
                            let data = serde_json::to_value(&event.data).unwrap_or(Value::Null);
                            println!("event {} {:.300}", event.seq, data.to_string());
                        }
                    }
                    ClientEvent::Notice { event_type, data } => match event_type.as_str() {
                        "conversation.live" => deltas += 1,
                        "conversation.changed" => {
                            let status = data["summary"]["status"].as_str().unwrap_or_default();
                            println!("status {status}");
                            if status == "running" {
                                busy = true;
                            } else if busy {
                                return;
                            }
                        }
                        _ => {}
                    },
                    ClientEvent::Disconnected { reason, .. } => {
                        println!("disconnected: {reason}");
                        return;
                    }
                    _ => {}
                }
            }
        };
        if tokio::time::timeout(Duration::from_secs(90), wait)
            .await
            .is_err()
        {
            println!("timed out");
        }
        println!("{deltas} live notices");
        Ok(())
    })
}
