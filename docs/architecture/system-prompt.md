# System prompt and tool descriptions

The system prompt gives an agent its working instructions and the context available for a request. The host assembles it from the base prompt, project resources and conversation instructions; tool definitions explain how to use the available capabilities. Keeping the base small lets tools and skills carry capability detail close to its implementation, so the prompt is less likely to drift from the tools.

## Assembly

The host first filters tools and loads the resources available to this conversation, capturing instructions and resolving skill references. The prompt builder then assembles those captured inputs. Normal assembly uses, in order:

1. The default base, or a supplied replacement base.
2. Appended project context.
3. Captured profile and conversation instructions.
4. Applicable project instruction files.
5. Available skills, when the agent has the read tool needed to open them.
6. Available child profiles, when the delegation prompt tool is present.
7. Environment context.

A conversation-local system prompt replaces normal assembly, while captured profile and local instructions still append. Maintainers should preserve this distinction because replacing only the introduction and replacing the assembled context are different operations. [Profiles](conversation-core/delegation.md) explains instruction ownership; [scoped configuration](configuration.md) explains when a new capture takes effect.

Skill references such as `{{skill:<name>}}` resolve to bundled skill paths during resource preparation so instructions can point to workflows without embedding their full text. Tool manuals are not skills: a tool or extension explains itself through its description, `sdk.docs` and its errors.

**Cache stability.** Prompt prefixes stay stable and deterministic: volatile data (dates, environment, status) comes late in assembly, and lists such as tools, skills and profiles keep a stable order. The order above follows this, and new prompt content must too.

## Writing rules

Everything a model reads is product surface and gets the same review as code: the system prompt, tool names, descriptions, schemas, results and errors, skills, `AGENTS.md` files and prompt suggestions. The rules are in the built-in [`prompt-engineering` skill](../../packages/workbench-server/src/builtin-skills/builtin/prompt-engineering/SKILL.md). It ships with Nerve, so agents that write prompts, skills and extensions for users follow the same rules; change them there. The sections below add what applies to Nerve only.

## Tool-writing rules

The general rules for tool sets, names, schemas, results and errors are in the skill's [`reference/tools.md`](../../packages/workbench-server/src/builtin-skills/builtin/prompt-engineering/reference/tools.md). For Nerve's built-in tools:

- Lead with what the tool does and any non-obvious behavior, such as background work or external transfer. Keep units, defaults and format examples; omit what the schema already states and configuration details the agent cannot act on.
- Keep restrictions on mutating tools (for example, act only on explicit user request) in the tool description itself. A skill may not be loaded, so shortening a description must not weaken its safety boundary.
- Move lengthy workflows into skills (or, for `quick_script` namespaces, into `sdk.docs` topics), keeping enough in the description to call the tool correctly and safely.

- Cap outputs by default: tool results and injected context start short and load detail on demand (offsets, files, skills). [Tool-result projection](tool-result-projection.md) owns the mechanics.

## Built-in skills and shipped docs

- **Built-in skills link to each other by sibling path.** They ship as sibling folders, so a skill may point into another with a path from its own directory (`../prompt-engineering/reference/tools.md`). The file is readable whether or not the other skill is enabled, and it is always the built-in, never a user's skill of the same name. Link to the specific file, and keep every reference file readable on its own. [`catalog.test.ts`](../../packages/workbench-server/src/builtin-skills/catalog.test.ts) checks that these paths exist.
- **Shipped docs work from npm.** Skills and docs that ship with Nerve or its npm packages (`configure-nerve`, `@nervekit/extension-sdk`) describe the installed layout (`node_modules/@nervekit/...`, the skill's generated `reference/`), never this repository's source, which users do not have. Local linking for development (`NERVE_EXTENSION_SDK_SPEC`, see `reference/extensions/scripts/lib.mjs` of the skill) stays in maintainer notes.
- **Validate against real use.** Run the affected workflow in a dev instance (`nerve-qa` skill) or review conversation traces (`nerve-debug` skill). Watch for repeated tool calls, misread instructions, ignored rules, output the agent had to page through, and reads of Nerve's source that a user's installation would not have.

## Where it lives

| Concern                                 | Owner                                                                                                                                                                                                              |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Tool filtering and resource preparation | [`scopedTurnResources`](../../packages/workbench-server/src/core-host/resources/scoped-turn-resources.ts)                                                                                                          |
| Assembly and custom-prompt behavior     | [`buildNerveSystemPrompt`](../../packages/workbench-server/src/core-host/resources/nerve-system-prompt.ts) and [prompt tests](../../packages/workbench-server/src/core-host/resources/nerve-system-prompt.test.ts) |
| Skill-reference resolution              | [`resolveSkillPlaceholders`](../../packages/workbench-server/src/builtin-skills/paths.ts) and [bundled skills](../../packages/workbench-server/src/builtin-skills/builtin/)                                        |
| Exact tool descriptions and schemas     | [Tool catalog](../../packages/tools/src/catalog/) and its owning tests                                                                                                                                             |
