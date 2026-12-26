---
title: Browser Valet skills
description: Load optional guidance for driving your own Chrome with the Browser Valet CLI (bvl).
sidebar:
  order: 5.5
---

[Browser Valet](https://github.com/ThilinaTLM/browser-valet) lets agents use your real Chrome, with your logins, cookies and open tabs, through a CLI named `bvl`. Its commands mirror Agent Browser's. Agents only touch tabs they opened or tabs you approve.

Install `bvl` and set up its browser extension by following the [Browser Valet quick start](https://github.com/ThilinaTLM/browser-valet#quick-start), then restart Nerve. At startup Nerve runs `bvl skills list` on the workbench daemon host and stages each skill (`bvl skills get <name> --full`). The skills appear in **Settings → Skills** under **Browser Valet**, named with a `bvl-` prefix (`bvl-core`, `bvl-dogfood`, `bvl-derive-client`) so they don't collide with Agent Browser's skills of the same name. You don't need `bvl skills install` for Nerve.

Browser Valet skills are off by default. Enabled ones follow normal skill toggling and cannot override same-named file or Built-in Nerve skills. In profiles and `agent.json` their source key is `browserValet`.

:::note[Important distinction]
This integration is prompt guidance, not a native Nerve browser tool. The agent runs `bvl` through its permitted command execution, in the browser where you switched the extension on.
:::

Because `bvl` acts in your logged-in browser, keep the agent's permissions supervised for sites where an action can send, buy, post or delete.

## Next steps

- [Agent Browser skills](/integrations/agent-browser/)
- [Skills and resources](/guides/skills-and-resources/)
- [Resource precedence](/reference/resources/)
