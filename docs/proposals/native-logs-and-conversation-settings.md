# Application logs, conversation settings and external editors (GPUI client)

**Status:** Proposed · **Labels:** feature, logs, composer, files, native, desktop-gpui

> Three smaller web features the GPUI client (`packages/desktop-gpui`) lacks: the Nerve application logs tab, per-conversation compaction and instructions, and opening a project path in VS Code, Zed or a terminal. No daemon or database change.

## Problem

Settings › Advanced can turn application logging on, but the logs cannot be read here. A conversation cannot get its own compaction setting or instructions. A file or folder cannot be sent to an editor or terminal.

## Current state

- **Logs:** web `features/logs/` and `presentation/logs/` (`GET /api/logs` with level, source, component and text filters; `applicationLog.prune`), opened from a title-bar button that shows only when the daemon reports `capabilities.applicationLogs`. Native has a seekable log window for launches and commands (`views/log_view/`), but no route or tab for application logs.
- **Conversation settings:** web `features/conversations/context/` (two buttons by the context badge, dialogs "Compaction for this conversation" and "Instructions for this conversation"; compaction goes through `agentConfiguration.save`, instructions through `conversation.configure`). Native `views/composer/context.rs` shows usage, the system prompt and tool definitions; `conversation.configure` is not exported.
- **External apps:** web Files context menu (`presentation/brand/external-launch-menu.ts`) calls `project.openEditor` and `project.openTerminal`, which run on the daemon's machine. Neither is exported; the native menu (`panels/files/menu.rs`) has "Open in default app" and "Show in file manager".

## Goals

1. Read, filter and prune application logs in a centre tab.
2. See and change a conversation's compaction and instructions, with the profile's lock respected.
3. The web's external-app entries in the native Files menu.

## Non-goals

- Client-side logs of the native app.
- Editing the system prompt or working directory.
- Choosing other editors than the daemon supports.

## Design

- **Logs tab:** a title-bar button under the web's condition. The tab reuses the log window's list and find, adds the three filters, "load earlier" and Prune with the web's confirmation. Rows expand to context and error. `log-entry.ts` formatting is ported with tests.
- **Conversation settings:** two rows in the context popover, each with a dot when the conversation overrides the value, opening the web's dialogs. Compaction can be reset to inherited.
- **External apps:** an "Open in" submenu in the Files menu (VS Code, Zed, Terminal), also on the project root.

## Contract additions

Export `applicationLog.prune`, `conversation.configure`, `project.openEditor`, `project.openTerminal` and the log query and response schemas. `GET /api/logs` goes to `nerve-client/src/http.rs`.

## Work breakdown

Each step stands alone: external apps, conversation settings, logs tab.

## Acceptance

- With logging on, the same filters show the same records in both clients; with it off there is no button.
- An override set here shows in the web app, and reset returns to the inherited value.
- "Open in › Zed" on a folder opens it.

## Open questions

None.
