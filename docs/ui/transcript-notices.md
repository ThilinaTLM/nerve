# Transcript notices

A notice is a system event in the transcript: a background task or launch, a run retry or failure, compaction, a sub-agent update, a check-in on overdue work, a fork, or another system event. It uses the same card as a tool call.

- `crates/nerve-app/src/transcript/notice` turns the event into plain data (`NoticeKind`, tone, glyph, chips, sections, action). It has no GPUI code and is unit tested.
- `crates/nerve-app/src/views/transcript/notices.rs` draws it with `ToolCard`.

A new notice is a mapper in the first place and nothing new to draw.

- The glyph family (bells, compaction, branch, sub-agent, check-in, system) is what tells a notice from a tool call.
- Chips add facts (`exit 0`, a retry count); they do not repeat the event name.
- Actions are few: open a conversation, a file or a task, or cancel a pending compaction.
