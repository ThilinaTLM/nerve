---
title: Nerve Protocol v1 reference
description: Navigate the implemented Protocol v1 envelopes, sessions, RPC, streams, recovery, and extension rules.
sidebar:
  order: 1
---

This directory documents the implemented Nerve Protocol v1. The wire envelopes, event catalog, and operation catalog in `crates/nerve-contracts`, `crates/nerve-contracts`, and `crates/nerve-contracts` and `crates/nerve-contracts`, together with the sessions in `crates/nerve-protocol`, are authoritative.

Protocol v1 connects the workbench app (`ui`) with the server (`workbench_server`). The schema also reserves `desktop_shell` and `cli` wire roles for catalog targeting and future clients, but the current desktop shell manages daemon lifecycle outside the Protocol v1 session and no CLI client is implemented.

The link uses a strict envelope, catalog-validated RPC, subscription-based stream recovery, unsequenced notifications, snapshots, and bounded delivery behavior. HTTP and WebSocket requests share the same operation catalog.

## Contents

- [Overview](overview.md)
- [Envelope](message-envelope.md)
- [Session lifecycle](session-lifecycle.md)
- [Events](event-stream.md), [subscriptions and recovery](subscription-and-recovery.md), and [backpressure](backpressure.md)
- [HTTP mapping](http-mapping.md)
- [Errors and security](errors-and-security.md)
- [Extensions](extension-model.md)
- [Examples](examples.md)
- [Implementation guide](implementation-guide.md), [status](implementation-status.md), and [coverage](feature-coverage.md)

The operation and event catalogs are exported by `@nervekit/contracts`; applications must not invent method aliases, event types, delivery classes, or stream routing.
