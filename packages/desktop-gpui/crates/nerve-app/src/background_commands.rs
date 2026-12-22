//! Background commands seen in snapshots and notices, by id, for opening
//! and following their output tabs.

use std::collections::HashMap;

use gpui::Context;
use nerve_client::contracts::AsyncBash;

#[derive(Default)]
pub struct BackgroundCommands {
    by_id: HashMap<String, AsyncBash>,
}

impl BackgroundCommands {
    pub fn get(&self, id: &str) -> Option<&AsyncBash> {
        self.by_id.get(id)
    }

    /// Adds or updates commands, keeping the others.
    pub fn merge(&mut self, commands: &[AsyncBash], cx: &mut Context<Self>) {
        let mut changed = false;
        for command in commands {
            if self.by_id.get(&command.id) != Some(command) {
                self.by_id.insert(command.id.clone(), command.clone());
                changed = true;
            }
        }
        if changed {
            cx.notify();
        }
    }

    /// Replaces a conversation's commands with those of a fresh snapshot.
    pub fn replace(
        &mut self,
        conversation_id: &str,
        commands: &[AsyncBash],
        cx: &mut Context<Self>,
    ) {
        self.retain(
            |c| c.conversation_id != conversation_id || commands.iter().any(|n| n.id == c.id),
            cx,
        );
        self.merge(commands, cx);
    }

    pub fn retain(&mut self, keep: impl Fn(&AsyncBash) -> bool, cx: &mut Context<Self>) {
        let before = self.by_id.len();
        self.by_id.retain(|_, command| keep(command));
        if self.by_id.len() != before {
            cx.notify();
        }
    }
}
