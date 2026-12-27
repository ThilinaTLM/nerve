# System prompt and tool descriptions

## Assembly

`crates/nerve-config/src/prompt` builds the system prompt. In order:

1. The default base.
2. The project's `.nerve/APPEND_SYSTEM.md`.
3. Profile and conversation instructions.
4. The project's `AGENTS.md` files, from the project directory down to the working directory.
5. Available skills, when the agent has the `read` tool.
6. Available sub-agent profiles, when it has `subagent_prompt`.
7. Environment: operating system and the shell of `bash`, date and working directory.

A conversation's own system prompt replaces all of this; only the profile and conversation instructions are still appended.

The prompt is a cached prefix, so it must stay deterministic: changing data comes last and lists keep a stable order. Keep the base small; capability detail belongs to tool descriptions and skills.

A `{{skill:<name>}}` reference in instructions resolves to the built-in skill's path.

## Writing text a model reads

The system prompt, tool names, descriptions, schemas, results and errors, skills, `AGENTS.md` files and prompt suggestions follow the built-in [`prompt-engineering` skill](../../assets/skills/prompt-engineering/SKILL.md), with [its tool rules](../../assets/skills/prompt-engineering/reference/tools.md). It ships with Nerve, so change general rules there. Nerve adds:

- Lead a tool description with what the tool does and anything not obvious, such as background work or data leaving the machine. Keep units, defaults and format examples.
- Keep a mutating tool's restrictions in its description. A skill may not be loaded.
- Move long workflows into a skill, or for `quick_script` namespaces into `sdk.docs` topics.
- Cap output by default and load detail on demand ([tool-result projection](tool-result-projection.md)).

Built-in tools and their descriptions are in `crates/nerve-tools/src/catalog`.

## Built-in skills

- They ship as sibling folders in `assets/skills` and link to each other by relative path (`../prompt-engineering/reference/tools.md`). `crates/nerve-config/src/skills/tests/builtin.rs` checks the paths.
- A shipped skill or package doc describes what a user has installed, never this repository's source.
- Validate a new or restructured prompt, tool or skill with a real run (`cargo xtask qa serve --live`, `nerve-qa` skill) or a review of conversation traces (`nerve-debug` skill).
