---
title: Architecture checks and validation
description: Understand Nerve's automated boundaries and validation workflow.
---

Nerve treats architecture rules as executable policy where practical.

## Enforced architecture

`cargo xtask check policies` checks:

- the allowed dependencies between crates;
- that unit tests sit in `tests/` beside their source file;
- that released versions match the workspace version;
- source and extension naming, and that retired folders stay gone.

`cargo xtask check` adds formatting, Clippy and the type checks of the JavaScript.

## Behavioral validation

For code changes, run:

```sh
cargo xtask fix --base HEAD && cargo xtask check --base HEAD
cargo xtask test --base HEAD
```

Fix failures and rerun. Docs-only changes need diff, path and command review, not code validation. CI runs the full suites.

## Next steps

- [Development setup](/developers/development/)
- [Contributing](/developers/contributing/)
