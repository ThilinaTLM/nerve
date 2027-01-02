# Writing a skill

A skill is a set of instructions an agent loads on demand. The agent always sees the skill's name and description, reads the main file when a task matches, and reads supporting files when the main file sends it there. The same design applies to any instructions loaded on demand, such as doc topics of a tool. Rules for wording any text a model reads are in `../prompt-engineering/SKILL.md` ("Rules of thumb"); read them first. This file adds what is specific to on-demand instructions.

For a skill in Nerve, the file format and locations are in `reference/nerve-format.md`. Other products define their own; follow their documentation.

## The description decides everything

The agent chooses from the description alone, among the descriptions of every other skill, usually without the user naming the skill.

- **Describe the trigger.** Say when to use the skill, in the words a user would type: "Use when writing or updating release notes". A summary of the contents ("Release notes guidelines") does not tell the agent when to load it.
- **Name the neighbour.** When another skill or tool covers nearby ground, say which cases go there.
- **Keep it short.** Every description is read on every request.
- **Test it.** Write five requests that should load the skill and five nearby ones that should not. If the description alone does not settle each one, revise it.

## The main file

The agent arrives with a task and wants to act. Give it, in this order:

1. **What the skill achieves** and how to approach the work, in a few sentences.
2. **Routing.** A table of cases and the file to read for each, when there are supporting files.
3. **The procedure.** Numbered steps with their decision points: what to ask the user, what to decide alone, and how to verify the result.
4. **Done.** What must be true before the work counts as finished.

Leave out background the agent does not need in order to act. Give the reason for each rule that is not obvious, so the agent can handle cases the skill does not list.

## Supporting files

- **Say when to read each one.** List every file in the main file with its trigger: "Accounts: `reference/accounts.md`". A file the main file does not mention is never read.
- **One read answers the question.** Put a decision table before the details, give exact paths instead of "see the examples", and put each limit next to the option it limits.
- **Each file stands alone.** A reader may open it without having read the main file, so define its terms or link to them.
- **One level deep.** The main file routes to a file that answers. A chain of files costs a read per hop, and agents stop following it.
- **Split by task.** Group what one task needs into one file, so a task loads one or two files and not the whole set.

## Scripts and templates

- Put work that must be done the same way every time into a script. A script is more reliable than steps the agent re-derives on each run, and it costs no context until it is run.
- For each script, give the command line, what the output means and what the exit codes mean.
- Keep templates and long examples in files. Say whether an example is a pattern to adapt or text to copy exactly.

## Fit with what exists

- Read the instruction files and neighbouring skills first. Link to a rule that already exists.
- A skill that describes commands, tools or formats changes when they change. Point at the schema or declaration where you can, so there is less text to keep in step.
- Before replacing an existing skill, read it and keep what works.

## Check

- From the description alone, would the agent load the skill at the right time and leave it alone otherwise?
- From the main file alone, could the agent act without guessing?
- Does each supporting file answer its question in one read?
- Then run a real task with the skill (`../prompt-engineering/reference/testing.md`) and watch which files the agent opens and in what order.
