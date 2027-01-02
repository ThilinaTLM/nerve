# Testing and debugging

A prompt, a skill or a tool description is a guess about what a reader will do with it. Rereading shows what the text says; only a run shows what the reader does. Use this file before shipping new text and when existing text misbehaves. The general rules are in `SKILL.md`.

## Procedure

1. **Write down what good looks like** before running anything: what the output must contain, what it must leave out, and which actions are acceptable. Criteria written after reading the output bend to fit it.
2. **Collect inputs.** Five to ten are enough to start:
   - typical requests;
   - edge cases: an empty value, a very long one, an ambiguous request;
   - cases where two instructions pull against each other;
   - outside content that contains instructions, if the reader handles untrusted text;
   - for a skill or a tool, requests that should trigger it and nearby requests that should not.
3. **Run it for real.** Use the model, tools and surrounding instructions of production, in a fresh context that knows nothing of your intent. A test in the conversation where you wrote the text proves little, because that context already holds the answer.
4. **Read the whole output or trace.** Look at what the reader did, not only at the final answer: which files and tools it used, in what order, and where it hesitated or repeated itself.
5. **Find the cause** with the table below, and say in one sentence why the text produced the behavior.
6. **Fix the cause in general terms.** A rule added for the one failing input makes the reader rigid there and leaves neighbouring cases broken. Change the understanding that produced the failure: add the missing context, the reason or the boundary.
7. **Run the whole set again,** each input more than once. A fix for one case can break another, and output varies from run to run.

Keep the inputs and the criteria beside the text, so the next editor can run them.

## Symptoms and causes

| Symptom                                             | Likely cause                                                              | Fix                                                                                    |
| --------------------------------------------------- | ------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| Applies a rule rigidly, also where it does not fit  | Emphatic wording, or a rule without its reason                            | Calm wording, with the reason and the boundary                                         |
| Output echoes an example                            | A single example                                                          | Several varied examples, or the qualities described in prose                           |
| Ignores a rule                                      | The rule is buried, contradicted elsewhere, or looks arbitrary            | Move it to where it applies, resolve the conflict, give the reason                     |
| Generic, safe output                                | The situation is missing: audience, purpose, quality bar                  | Describe who reads the output and what it is for                                       |
| Does the thing it was told not to                   | The instruction names the unwanted behavior                               | State the wanted behavior                                                              |
| Asks about things it could decide, or stops early   | Autonomy and the done criterion are not stated                            | Say what it decides alone and when it is finished                                      |
| Does more than asked                                | Scope is not stated                                                       | Name what is in scope and what stays untouched                                         |
| Solves an easier problem and reports success        | The hard part was not named                                               | Say what makes the task hard and which approach is wrong                               |
| States guesses as facts, or reports success falsely | No allowed way to say "unknown" or "failed"                               | Define those answers; ask for verified facts apart from inferences                     |
| Format drifts                                       | The format is described by what to avoid, or the prompt's style fights it | State the format positively; write the prompt in the style you want back               |
| Picks the wrong tool, or wavers between two         | Tools overlap; descriptions do not say when to use each                   | Merge the tools or state the split in both descriptions (`reference/tools.md`)         |
| Malformed tool calls                                | The schema permits them; ambiguous parameter names                        | Enums, clearer names, a flatter structure                                              |
| Repeats a call or pages through output              | Results hide their state, or are long without a way to narrow             | Clear result states; short by default with a pointer to the rest                       |
| Skill never loads, or loads for the wrong tasks     | The description names the contents, not the trigger                       | Rewrite the description as "Use when …" and name the neighbour (`../skillsmith/reference/writing.md`) |
| Reads many files to answer one question             | Detail is split by topic, not by task; pointers lack a "when"             | Regroup by task; say when to read each file                                            |
| Works alone, fails in production                    | Another text in the context conflicts, or real values differ from samples | Test with the full context and real values; say which text wins                        |

When a symptom has several possible causes, change one thing and run again. Several changes at once hide which one worked.

## When you cannot run it

Say so in your report, since an untested prompt is a draft. Then do what remains possible:

- Read the text as its reader, with only what that reader will have, and note every place you would have to guess.
- Hand over the inputs and criteria from steps 1 and 2, so the owner can run them.
