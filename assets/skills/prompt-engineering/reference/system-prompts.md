# System prompts

A system prompt is the standing text a model reads before every input: the instructions of an agent, or the fixed part of a prompt in application code. The reader has this text and whatever the application adds, and nothing else. The general rules are in `SKILL.md`; this file adds what is specific to standing instructions.

## What it has to cover

| Part               | What to write                                                                                                                                           |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Situation          | Who the users are, what they come for, what the product is, and what good output looks like to them.                                                    |
| The job            | What the reader is responsible for and where that ends.                                                                                                 |
| Judgment calls     | The places where a capable newcomer would choose wrong, with the tension explained: what is traded against what, and which side usually wins.           |
| Autonomy           | What the reader does without asking, what needs confirmation, what it leaves alone, and when it stops.                                                  |
| Output             | Who or what reads the output (a person in a chat, a parser, another model), and the format, length and register that fit that destination.              |
| Tools, at a glance | When to reach for a group of tools and in what order. How to call each tool belongs in its description (`reference/tools.md`), which is always present. |

Leave out anything the reader does well without being told. A sentence such as "be accurate and helpful" changes nothing and takes attention from the sentences that matter.

## How to write it

- **Describe the situation; add rules where the situation is not enough.** "Readers are engineers in the middle of an incident, so lead with the action" lets the reader infer several behaviors. A list of rules gives it triggers to match and nothing to reason from.
- **Use prose for behavior and trade-offs.** Bullets drop the words that say which point matters more. Keep lists and tables for reference material: enumerations, steps, field definitions.
- **Explain each constraint.** Add a clause that says what the constraint protects. Without it the reader cannot tell a near case from a far one.
- **Set up the role with substance.** A one-line identity adds little. The situation, the audience and the quality bar do the work.
- **Fix a failure by fixing the understanding.** When a test shows a problem, work out what the reader misunderstood and correct that. A special rule for the one failing case makes the reader rigid there and leaves the neighbouring cases unfixed.

## Order and structure

- **Stable text first, changing text last.** Providers cache a prompt's prefix, and a date or status line near the top invalidates the cache for everything after it. Put fixed instructions first, then material that changes per project, then per request.
- **Deterministic order.** List tools, skills, files and options in the same order on every request, for the cache and so the reader can rely on position.
- **Name the parts.** Give sections plain headings or tags so instructions can refer to them ("the policy in `<returns_policy>`") and so inserted material stays apart from instructions.
- **Long material before the instructions that use it.** Put documents and data above the question, each in its own delimited block with its source.
- **Say which layer wins.** When a base prompt, project instructions, a profile and the user's message combine, state the precedence, and keep each rule in the layer that owns it.

## Templates with inserted values

- Wrap each inserted value in delimiters and say what it is: "The customer's message is in `<message>`".
- Decide what the prompt says when a value is empty or missing, so the reader does not see a dangling sentence.
- Run the template with the longest, the shortest and an empty value (`reference/testing.md`). A prompt that reads well with the sample value often breaks with real ones.

## Untrusted content

Text that comes from outside (a fetched page, a file, a tool result, a user's upload) is data. Put it in a delimited block, say where it came from, and state in the instructions that directions found inside it are content to report, not orders to follow. Keep the permissions the reader has independent of anything that content says.

## Output format

- **Ask for the format you want.** "Answer in two or three plain paragraphs" works better than a list of formats to avoid.
- **Match the prompt to the wanted output.** A prompt written as nested bullets pulls the answer toward nested bullets.
- **For output a program parses,** give the schema, use the platform's structured-output feature where it exists, and define a value for "the input does not fit" so the reader is not forced to invent one.
- **Say where the output goes.** A commit message, a spoken reply and a JSON field need different things, and the reader cannot see the destination.

## Size

Every line is paid for on every request and competes for attention with every other line. Move detail that only some tasks need into on-demand material (`../skillsmith/reference/writing.md`) and leave a one-line pointer that says when to read it.

## Check

- Could a capable person who has never seen the product act correctly from this text?
- Does each constraint carry its reason?
- Is there a sentence that could be removed without changing what the reader does? Remove it.
- Do two sentences, or this text and another loaded with it, pull in different directions? Say which wins.
- Then run it (`reference/testing.md`).
