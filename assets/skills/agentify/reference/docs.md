# `docs/`

Docs let a reader understand the implemented system, and judge what a change would cost, without reading all the code. They also keep decisions that the code cannot show. Every agent that reads a page pays for its length, and every sentence can go stale, so a small set that is right beats a complete one.

## Layout

```
docs/README.md       the entry: read first, leads to the rest
docs/glossary.md     only when the project has terms of its own
docs/architecture/   one page per area: how it is built, why, what is risky
docs/business/       rules the product must follow that come from outside the code
docs/runbooks/       procedures that people run, or that are rare
```

Create a folder only when it has a page. A small project may need the README and two pages.

Docs describe what is built, as if it had always been so. Anything not built, including an accepted plan or a requirement that the code does not meet yet, is a proposal (`reference/proposals.md`), and docs do not mention it. A rule from a law or a contract is the exception: it binds before the code exists, so state it and say that nothing enforces it yet. What earlier documents said is not worth a line. Docs never link into `local/`, because that link is broken for everyone else.

## What earns a place

Include a fact only if at least one holds:

- getting it wrong loses data, leaks something, breaks users or other systems, or forces a costly migration;
- the code does not show it: a reason, a rejected alternative, an outside constraint, a business or legal rule;
- it applies across the code, and every change must follow it (layers, error model, concurrency);
- it saves the reader from opening many files: which part owns what, and how a request or a record travels through the parts;
- it is a known debt that someone could take for intent.

Leave the rest to the code: lists of fields, endpoints or functions, exact constants that are not a contract, step-by-step narration. Name the module or test that holds the detail instead. Leave out status, dates, test counts and history.

**Write only reasons you have evidence for:** a document, a comment, a commit, the user. A plausible invented reason is worse than none, because later agents decide by it. When a rule has no known reason, ask the user, or write "reason not recorded".

## `docs/README.md`

In this order, and only what applies:

1. What the system is, in one paragraph, with the platforms and the maturity it really has.
2. Page map: page, and when to read it.
3. Components: what each owns and must not contain.
4. Principles, in order of priority, each with its reason.
5. Change risk: area, risk (high, medium, low), why, and the care it needs. Say plainly which areas are easy to change.
6. Settled directions: what was decided against and should not come back without a new reason.

Typical high risk: stored data and its format, public or external contracts, security and secrets, money, native or vendored code.

## Architecture pages

One page per area where a wrong change is expensive, or that has about five lasting rules. Choose the areas from this project. Candidates: data and migrations, runtime and concurrency, integrations, API contracts, security, UI and design system, platform code, build and deployment.

```markdown
# <Area>

<What this covers and where its code is, in one to three lines>

## Rules

## Design

## Gotchas

## Change risk
```

Leave out sections that have nothing to say. Use a Mermaid diagram only for ownership or a flow that is hard to say in text.

**Strength of a rule.** Mark what is fixed, so that the reader knows what is open:

- **MUST**: an invariant. Changing it needs the user's decision. Always give the reason, and keep them few, because a page full of them blocks good changes.
- **Default**: the convention today. Deviate with a stated reason.
- Unmarked: how it works now, free to change.

**Decisions** go on the page of their area: what was decided, why, and what was rejected if it is likely to come up again. A separate decision log would state the same facts twice.

**Debt** stays documented, because it is how the system works, but is marked. Mark it only after the user agreed that it is debt:

```markdown
> **Known debt:** <what is wrong and what it causes>. Do not extend this pattern. Intended fix: <one line>.
```

**A design system** gets its own page when the UI has tokens or shared components. Give enough to build a screen without reading the theme code: the hard rules, the tokens by group and what each is for, the components and when to use which, states, accessibility, and how to add a token or component. Say which file is authoritative for the values.

## Business pages

The rules that a product owner, a contract or a law sets and a developer could not guess: who may do what, how prices and limits work, which states an order can pass through, what must be kept or deleted. State each rule once, with its reason or source if known, and the module that enforces it. Cover implemented behaviour only. If you infer a rule from code alone, say so and ask the user to confirm it.

## Runbooks

For procedures that people run, or that are rare: restoring a backup, rotating a key, handling an outage. Say when to use it, what you need, the steps with the expected result of each, and how to undo it. A job that agents do often becomes a project skill instead (`reference/project-skills.md`). Keep the steps in one of the two, and link if the other needs them.

## Glossary

An alphabetical table: term, meaning here, not to be confused with. Include project terms and acronyms, ordinary words with a special meaning here, pairs that look alike but differ, and code names that mislead. Leave out general industry terms. Use the terms in all docs exactly as defined.

## Length

Aim for under 800 words in `docs/README.md` and under 1,500 on a page. Over that, look first for what the code already says, duplicates, history, and two subjects on one page. Keep useful rules and reasons even if the page stays long; `<!-- size: reviewed -->` then silences the checker.
