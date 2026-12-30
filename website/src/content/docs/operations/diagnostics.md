---
title: Logs and diagnostics
description: Inspect server and desktop log files, crash reports, and storage cleanup.
sidebar:
  order: 7
---

## Log files

The server and the desktop app write their warnings and errors as JSON lines to `<NERVE_HOME>/logs`: `application-YYYY-MM-DD.jsonl` for the server and `desktop-YYYY-MM-DD.jsonl` for the desktop app. This is always on. To open the folder, click the server status in the status bar and choose **Logs**.

The **Diagnostic retention** period under **Settings → Advanced → Diagnostics** sets how long these files are kept. Older ones are deleted when the server starts, and so are the performance samples that earlier versions wrote.

Launch tabs have separate streaming/backfilled terminal output and retention/truncation indicators.

If the desktop app cannot start or reach the server, its window says why and what to do. It does not use a server of another Nerve version: quit that server, then start the new version again.

## Crash diagnostics

Crash reports are under `<NERVE_HOME>/crashes`. The same retention period prunes old reports at daemon startup, and **Settings → Storage → Clean up** can remove all retained reports on demand.

The daemon writes a report for a fatal error. When a run did not end cleanly, the next start can add one.

There is no dedicated in-app crash-report list/download route. Inspect the directory directly and redact before sharing. Automatic retention is age-based; cache and temporary tool artifacts remain explicit manual cleanup targets to avoid disrupting linked or active work.

## Proxy diagnostics

Run with `NERVE_DEBUG_PROXY=1` for redacted proxy configuration diagnostics. Redaction reduces obvious credential exposure but does not make complete logs safe to publish.

## Collecting a report

Record Nerve version, operating system, launch command with tokens removed, relevant timestamps, current daemon mode, and the smallest log excerpt that shows the failure. Never include provider keys, OAuth codes, daemon tokens, private source, or token-bearing LAN URLs.

:::caution
Tool output, paths, command arguments, prompts, and crash state can reveal source or environment details. Review every artifact before attaching it to an issue.
:::

## Next steps

- [Troubleshooting index](/troubleshooting/)
- [Storage and cleanup](/operations/storage-migration/)
