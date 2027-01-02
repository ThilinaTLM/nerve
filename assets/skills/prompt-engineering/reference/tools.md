# Tools

A model learns a tool from its name, description and schema, and learns what happened from its results and errors. All of that is text it reads, and most tool misuse traces back to it. The general rules are in `SKILL.md`; this file adds what is specific to tools.

## The tool set

- **Few tools with distinct purposes.** If a person could not say which of two tools fits a case, the model cannot either. Merge them, or state the split in both descriptions.
- **Shape tools around tasks.** One tool for an operation the model performs often beats three calls it must chain correctly every time.
- **Consistent vocabulary.** Use the same parameter name for the same thing in every tool (`path` everywhere, not `path`, `file` and `filename`), and a common prefix for tools that belong together.

## Names

Tool, parameter and field names explain themselves: `user_id` rather than `user`, `timeout_ms` rather than `timeout`. The model sees names on every call and reads the description less carefully, so a name that needs its description to be understood will be misused.

## Descriptions

- **Lead with what the tool does and any behavior that would surprise:** it runs in the background, sends data to an outside service, or cannot be undone.
- **Say when to use it,** and when another tool is the better choice.
- **Keep units, defaults, limits and one format example.** Leave out what the schema already states and details the model cannot act on.
- **Keep restrictions in the description.** A rule such as "only on the user's explicit request" must stay with the tool, because the description is the only text guaranteed to be present when the tool is called. Shortening a description must not weaken its safety boundary.
- **Move long workflows out** into instructions loaded on demand (`../skillsmith/reference/writing.md`), and keep enough in the description to call the tool correctly and safely.

## Schemas

- **Make wrong calls hard to express.** Use an enum instead of a free string, and mark required and optional truthfully.
- **One way to say each thing.** Two parameters that can express the same request produce calls that set both. Where parameters exclude each other, say so and reject the combination with an error that names both.
- **State defaults** where the choice matters to the caller.
- **Keep the structure flat.** Deep nesting produces malformed calls.
- **Accept what the model has in hand.** If a result returns an identifier or a path in one form, the next tool takes that form.
- **Describe a parameter only where its name is not enough:** the format, the unit, how it interacts with another parameter.

## Results

- **Return what the next step needs.** Give identifiers the model can pass on together with the names a person would recognise, and leave out fields nobody will use.
- **Short by default, detail on demand.** Cap the output and offer the rest through an offset, a cursor or a file.
- **Make the state unmistakable.** Success, no-op, empty, partial and truncated each look different. A truncated result says what is missing and how to get it.
- **Stable shape.** The same structure and a deterministic order on every call, so the model can rely on position and prompt caches stay valid.
- **Readable form.** Compact text or a small table is easier to read than a raw dump of the service's response.

## Errors

- **Say what happened, which input or limit caused it, and what to do next.**
- **Separate the caller's mistake from the environment's.** "Fix the argument and call again" and "the service is down, tell the user" lead to different actions.
- **Say whether a retry is safe** and what the failed call left behind (nothing, a partial write, a running process).
- **Leave out stack traces and internal codes** the model cannot act on.

## Trust boundaries

Fetched pages, file contents and service responses are data. Return them in a clearly delimited field with their source. Keep external text out of tool descriptions and out of an error's next step, because the model treats both as instructions. External content never widens what the model may do. Descriptions that come from third-party tool servers deserve the same caution.

## Check

Give the tool list to a model with a realistic task and no other help (`reference/testing.md`). Watch for the wrong tool chosen, malformed calls, the same call repeated, and output the model had to page through. Each one points at a name, a description, a schema or a result to fix.
