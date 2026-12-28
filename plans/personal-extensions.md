---
status: active
area: extensions, native, protocol
---

# Personal extensions: one TypeScript file, no build, native panels

An extension becomes a TypeScript file that the user's own agent writes and Nerve loads directly. It can run commands, read files, call models and show a panel drawn with Nerve's own components. This replaces the npm SDK, whose design assumed extensions written by strangers and a web client.

## Problem

- **No UI.** The Rust client shows no extension panels, pages, previews or themes. The manifest still accepts them. The two real extensions we know of (`grammar-fixer`, `aws-ecs`) both centre on a panel.
- **Heavy build.** A scaffolded extension on the published SDK 0.44.2 installed 358 packages (422 MB, 38 s) before its first build. The next SDK is smaller, without the Svelte tooling, but still needs npm.
- **Too little access.** There are no commands and only files authorized per call. `aws-ecs` has about 730 lines of sign-in and request signing that the user's `aws` CLI already does.
- **No agent events, slash commands or schedules.**

## Decisions

1. **TypeScript in QuickJS, no build step.** It reuses the engine in `crates/nerve-sandbox`, and the agent can write a file and reload. Rejected: a Node process (a permanent Node dependency), Rust compiled to WASM (a toolchain and a compile per edit), native plugins (no stable ABI, no browser client).
2. **Panels use Nerve's own components.** The extension returns data and the client draws it, so one extension works on desktop, browser and remote servers. No custom HTML or drawing.
3. **Approval stays as it is for skills and extensions:** any change to the content asks the user again ([trust](../docs/architecture/trust.md)). Only the digest changes, from the built files to every file in the folder.
4. **The first extension is a rephraser:** it takes a text and fixes its grammar and writing. A panel comes first; a composer action that rewrites the draft in place comes later.
5. **Approving the code covers what it does outside a conversation.** Buttons, event handlers and schedules run without further prompts, because no rule set applies there and any change to the code asks again. A call by the agent is still checked against the tool's declared risk, and a tool that declares none counts as destructive ([permission follow-ups](permission-followups.md), item 2).

## What QuickJS limits

Measured with rquickjs 0.14 in a release build, on the development machine:

| Check                                                                                     | Result               |
| ----------------------------------------------------------------------------------------- | -------------------- |
| Load a two-file TypeScript extension: new runtime, strip types, resolve imports, register | 0.3 to 1.2 ms        |
| Render a panel of 200 rows to JSON                                                        | 0.4 to 1.1 ms, 13 KB |
| A loop of 10 million steps                                                                | 520 ms (Node: 21 ms) |

| Missing in the engine                                     | Answer                                                                                                                                            |
| --------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `fetch`, timers, files, processes                         | Host functions in Rust: `nerve.fetch`, `nerve.sleep`, `nerve.every`, `nerve.files`, `nerve.exec`                                                  |
| `URL`, `TextEncoder`, `atob`, `crypto`, `structuredClone` | Small polyfills or host functions; some exist for `quick_script` and today's extensions                                                           |
| `Intl`                                                    | Not available; the host formats dates and numbers                                                                                                 |
| npm packages                                              | A library in plain JavaScript can be copied into the folder and imported. One that needs Node or native code runs through `nerve.exec("node", …)` |
| Speed of a JIT                                            | Heavy computing goes to `nerve.exec`                                                                                                              |
| `enum`, `namespace`, constructor parameter properties     | Not supported, because types are only stripped; the load error names the line                                                                     |

## Shape

`<Nerve home>/agent/extensions/<id>/index.ts`, or `.nerve/extensions/<id>/index.ts` in a project. Other files are optional.

```ts
export default (nerve) => {
  nerve.panel("rephrase", {
    title: "Rephrase",
    icon: "sparkles",
    state: { text: "", tone: "keep", result: "", busy: false, error: "" },
    render: (ui, s) =>
      ui.column([
        ui.textarea({
          bind: "text",
          placeholder: "Paste or type your text",
          lines: 8,
        }),
        ui.segmented({
          bind: "tone",
          options: { keep: "Keep tone", formal: "Formal", casual: "Casual" },
        }),
        ui.button({
          label: "Rephrase",
          busy: s.busy,
          disabled: !s.text,
          onClick: rephrase,
        }),
        s.error && ui.callout({ tone: "destructive", title: s.error }),
        s.result && ui.markdown({ text: s.result, copy: true }),
      ]),
  });

  async function rephrase(s) {
    s.busy = true;
    s.error = "";
    try {
      s.result = await nerve.model.complete({
        system: `Fix grammar and writing issues. Tone: ${s.tone}. Return only the text.`,
        prompt: s.text,
      });
    } catch (error) {
      s.error = error.message;
    } finally {
      s.busy = false;
    }
  }
};
```

| Call                                                                   | Purpose                                                       |
| ---------------------------------------------------------------------- | ------------------------------------------------------------- |
| `nerve.panel`                                                          | A dock panel                                                  |
| `nerve.tool`                                                           | Something the agent can call, directly or from `quick_script` |
| `nerve.on`                                                             | React to agent events, and block or change a tool call        |
| `nerve.command`                                                        | A slash command                                               |
| `nerve.every`                                                          | Repeated work while the server runs                           |
| `nerve.exec`, `files`, `fetch`, `model`, `store`, `settings`, `notify` | What handlers can use                                         |

Accounts keep today's rule that extension code never sees a secret stored in Nerve.

## Components

Names on the left are what an extension writes. All exist in `crates/nerve-ui/src/components` unless noted.

| Extension API                   | Component                                                                                                                                                       | First version              |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------- |
| `column`, `row`                 | `v_flex`, `h_flex`                                                                                                                                              | Yes                        |
| `text`, `heading`               | `Label` with a text role and tone                                                                                                                               | Yes                        |
| `markdown`                      | `MarkdownDoc` in `nerve-app`; also covers tables and code                                                                                                       | Yes                        |
| `button`, `iconButton`          | `Button`, `IconButton`                                                                                                                                          | Yes                        |
| `input`, `textarea`             | `TextInput` over `TextArea`                                                                                                                                     | Yes                        |
| `select`, `segmented`, `switch` | `Select`, `SegmentedControl`, `Switch`                                                                                                                          | Yes                        |
| `model`                         | The model picker of the composer with its reasoning levels (`views/model_field.rs`). `models: "scoped"` offers the project's scoped models, `"all"` every model | Yes                        |
| `callout`, `empty`, `spinner`   | `Callout`, `EmptyState`, `Spinner`                                                                                                                              | Yes                        |
| `copy`                          | `CopyButton`                                                                                                                                                    | Yes                        |
| `list`, `item`                  | `DetailRow`, `PageList` and `PageItem`                                                                                                                          | Second                     |
| `section`                       | `PanelSections`                                                                                                                                                 | Second                     |
| `badge`, `dot`, `progress`      | `Badge`, `StatusDot`, `ProgressRing`                                                                                                                            | Second                     |
| `search`, `menu`, `confirm`     | `SearchField`, `ContextMenu`, `ConfirmButton`                                                                                                                   | Second                     |
| `radio`, `choices`              | `RadioGroup`, `ChoiceCards`                                                                                                                                     | Second                     |
| `code`, `diff`                  | `CodeBlock`, `DiffStat`                                                                                                                                         | Second                     |
| `log`                           | `log_window` and `views/log_view` in `nerve-app`                                                                                                                | Third, for `aws-ecs`       |
| `tree`                          | `tree::TreeView`                                                                                                                                                | When an extension needs it |
| `table` with sorting            | Does not exist; Markdown tables until then                                                                                                                      | When an extension needs it |

Icons are the ones bundled in `assets/icons`, not all of Lucide; an unknown name fails at load with a hint. The shell adds `PanelHeader` and the scroll body itself. Not exposed: `Popover`, `Modal`, floating toolbars, `Picker`, `Tab`, `Slider`, scrollbars, `Region`, cached views and width probes. They are parts of other components or belong to the shell. Settings rows are not exposed either, because Nerve draws an extension's settings from their declaration.

## How a panel works

1. The client opens the panel. The server starts the extension's runtime, calls `render` and sends the tree.
2. Typing stays in the client, so it is never delayed. An event sends the node's key, the event and the values of all bound fields.
3. The server writes the bound values into the state, runs the handler, and sends a new tree when the state changes, also during a long handler.
4. The client matches nodes by key, so focus, cursor and scroll position survive an update.

What must change:

- Runtimes are freed one second after their last call today. They must live while a panel is open or an event handler or schedule is registered. Each has its own thread, so their number stays limited.
- `Panel::ID` in `crates/nerve-app/src/shell/panel.rs` and the ids in `dock.rs` are `&'static str`, and `Panel::ICON` is a constant. Panels from extensions need both at run time, and can appear and disappear.
- New protocol operations replace `extensions.ui.contributions` and `extensions.ui.themes`, which return nothing today.

No database change: approvals use the existing `trusted_resource` rows, and `nerve.store` keeps its files.

## Risks

- **A prompt-injected agent writes a harmful extension.** This is the main risk, since the author is the user's own agent. The approval must show the source or its diff. A list of permissions is not enough, because `nerve.exec` can do anything.
- **An event handler slows or blocks the agent.** Each has a short time limit; a handler that fails is skipped and reported, except one that guards tool calls, which must block.
- **Errors in a panel.** The panel shows the message and a reload button; the rest of the app is not affected.

## Tasks

- [x] Load `index.ts` with its imports from an extension folder, with approval over the folder's content and errors that name file and line. Done when: a changed file is not run before the user approves it.
- [x] Runtimes that stay alive, and the panel protocol. Done when: a scenario opens a panel, sends an event and receives the new tree.
- [x] Draw the first-version components and register panels at run time. Done when: the rephraser works on desktop and in the browser, and typing keeps focus during an update.
- [ ] `nerve.tool`, `exec`, `files`, `fetch`, `store` and `settings`. Done when: a tool that lists ECS tasks through the `aws` CLI works from a conversation.
- [ ] Show extension panels in the phone layout, whose project page has a fixed set of tiles (`shell/workspace/phone.rs`). Done when: the rephraser opens on a phone.
- [ ] Second-version components.
- [ ] A composer action, used by the rephraser to rewrite the draft in place.
- [ ] `nerve.on`, `nerve.command` and `nerve.every`.
- [x] Rewrite the extension part of the `configure-nerve` skill, with the API types beside it. It covers panels; each task that adds to the API extends it. Done when: a live model builds the rephraser from one sentence.
- [ ] `log`, and `aws-ecs` rewritten as proof.
- [ ] Move the built-in extensions to this API, with no compatibility layer for old installed extensions (they are listed as needing a rewrite), then delete `packages/extension-api`, `packages/extension-sdk`, the manifest and the old loader. Update `docs/architecture/extension-platform.md` and the website.
