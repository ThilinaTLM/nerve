# Agent preferences (`agent.json`)

`<home>/config/agent.json` and `<project>/.nerve/config/agent.json` hold the default model, thinking level, rule set selection and tool and skill toggles. The user changes them in Settings; edit them only when the user asks for exactly that change. How the layers combine: `SKILL.md`, "Precedence and approval".

The fields are the settings object of agent profiles (`reference/agent-profiles.md`, "Settings object"), wrapped as `{ "schemaVersion": 1, "revision": <n>, "overrides": { ... } }`. Skill toggles: "Skills on and off" below; MCP server toggles: `reference/mcp.md`.

- Keep `revision` as it is.
- The project file also carries a top-level `"version": 2`; keep it.
- `permissionRuleSetId` must name a rule set that exists, or the file is refused.

## Skills on and off

Skills written by the user are on by default. Built-in Nerve skills and Agent Browser and Browser Valet guidance are off by default. Toggles are in `overrides.skills`:

```json
{
  "skills": {
    "file": { "release-notes": false },
    "nerve": { "agentify": true }
  }
}
```

`file` covers skills from files, `nerve` built-in skills, `agentBrowser` Agent Browser guidance, `browserValet` Browser Valet guidance (names start with `bvl-`). `skills.defaults` (`{ "file": true, "nerve": false, "agentBrowser": false, "browserValet": false }`) sets the default per source. A profile can turn single skills on or off but cannot set `defaults`. Users usually toggle skills in Settings → Skills.
