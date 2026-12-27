---
title: Platform-specific problems
description: Work around Linux display issues and understand native process behavior.
sidebar:
  order: 5
---

`npx @nervekit/desktop` runs on Linux, macOS and Windows. The macOS and Windows builds are tested far less than the Linux one, and there are no native installers.

## Linux Wayland problems

The desktop app uses Wayland when `WAYLAND_DISPLAY` is set. If it misbehaves there, run it through XWayland by clearing the variable:

```sh
WAYLAND_DISPLAY= npx @nervekit/desktop@latest
```

## Processes do not recover after restart

Nerve does not reattach background processes after daemon restart on any supported OS. Async Bash becomes `lost`; launch instances are memory-only, while saved configurations and log files remain. Inspect output and process identity before starting a replacement. Process-tree termination is platform-specific and can be affected by detached children or security software; see [process recovery](/troubleshooting/tasks-and-recovery/).

## File locking

Windows Defender, indexing, sync clients, and briefly open handles can cause transient `EPERM`, `EACCES`, or `EBUSY`. Nerve retries bounded atomic replacements, but persistent locks still fail. Move a test profile away from aggressively synced directories when diagnosing state writes.

## Window state

The desktop app keeps its layout, theme and unsent drafts in `<NERVE_HOME>/gpui/local-storage.json`; the browser client keeps them in the browser. Removing either resets the window only, not your conversations.

## Next steps

- [Launch recovery](/troubleshooting/tasks-and-recovery/)
- [Storage troubleshooting](/troubleshooting/storage-and-migration/)
- [Platform reliability for contributors](/developers/platform-reliability/)
