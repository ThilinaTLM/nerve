# Build a panel

A panel extension is a folder with an `index.ts`. It adds a panel to Nerve's side dock, made of Nerve's own components, for something the user does by hand: paste a text, press a button, read an answer. Nerve runs the TypeScript directly, so there is no package, install or build.

It can keep state, react to clicks and ask the user's models. It cannot yet run commands, read or write files, use the network, use timers, save data, or add something the agent can call. When the request needs one of those, say so before you write anything, and offer what does work: a skill or a prompt suggestion that has the agent do it in a conversation, a launch for a long-running command, or an SDK extension (`reference/extensions/build.md`) for agent access to a web service over HTTPS. No kind of extension can run commands or reach local programs and sockets, such as Docker.

## Procedure

1. **Settle what is open.** One sentence is usually enough ("a panel that fixes my grammar"): choose the layout, labels and id yourself and say what you chose. Ask only when two readings would give the user different tools.
2. **Read `reference/extensions/panel-api.d.ts`** in full. It has every component, property and call. Nerve refuses a property that is not there.
3. **Write `index.ts`** in `<home>/agent/extensions/<id>/`, or `<project>/.nerve/extensions/<id>/` when the user wants it for one project or for the team. The id is the folder name: lowercase letters, digits and single hyphens.
4. **Load it** in `quick_script`, after the write has finished:

   ```ts
   await extensions.reload("<id>"); // reads the folder; does not run it
   return await extensions.status("<id>");
   ```

   Expect `state: "pending_consent"`. `invalid` means the code cannot be read: fix what the diagnostic names and reload.
5. **Read your code once more before handing over.** Nothing has run yet, and every change after the user's approval needs a new approval. Follow each handler: does every `bind` name a key of `state`, does a failed model call reach the user, does `busy` end in every case?
6. **Hand over.** The user reviews and trusts the extension from the notification in the title bar or in Settings → Extensions. Its icon then appears in the right dock. Say that you have not seen it run.
7. **After the user tried it,** `extensions.status("<id>")` lists what failed in `recentErrors`, with file and line. Fix everything you know of in one round.

To change a panel, edit its files and repeat from step 4.

## Example

```ts
// Turns rough notes into a short status update.
type State = { notes: string; length: string; model: object | null; update: string; busy: boolean; error: string };

export default (nerve: any) => {
  nerve.panel("main", {
    title: "Status update",
    icon: "send",
    state: { notes: "", length: "short", model: null, update: "", busy: false, error: "" },
    render: (ui: any, s: State) =>
      ui.column([
        ui.textarea({ bind: "notes", label: "Notes", lines: 8 }),
        ui.segmented({ bind: "length", options: { short: "Short", full: "Full" } }),
        ui.model({ bind: "model", label: "Model" }),
        ui.button({ label: "Write", icon: "send", busy: s.busy, disabled: !s.notes.trim(), onClick: write }),
        s.error && ui.callout({ tone: "destructive", title: "No update", text: s.error }),
        s.update && ui.row([ui.heading("Update"), ui.copy(s.update)]),
        s.update && ui.markdown(s.update),
      ]),
  });

  async function write(s: State) {
    s.busy = true;
    s.error = "";
    try {
      s.update = await nerve.model.complete({
        system: `Write a ${s.length} status update from the user's notes. Return only the update.`,
        prompt: s.notes,
        model: s.model,
      });
    } catch (error) {
      s.error = (error as Error).message;
    } finally {
      s.busy = false;
    }
  }
};
```

The first comment line is the description the user sees in Settings. The panel's title names the tool, so the content needs no heading that repeats it.

## Where it goes wrong

- **`render` only describes.** It runs after every change of the state, so it must not change the state or call a model. Work belongs in handlers.
- **Change the state object the handler gets** (`s.busy = true`). Nerve draws the panel again by itself, also in the middle of an `async` handler.
- **A field shows the state key its `bind` names,** and what the user types is in the state before a handler runs. It takes no `value`.
- **Docks are about 300 px wide.** Stack things in one column and use `row` for two or three small ones.
- **State lives in memory.** It starts over when Nerve restarts or the extension changes. Tell the user when they would expect it to last.
- **The code runs in QuickJS.** It has the JavaScript language and `console`, but no `fetch`, `setTimeout`, `URL`, `Intl`, Node.js or npm packages. Types are removed and not checked, so `enum`, `namespace` and constructor parameter properties do not work.
- **Split code into more files** only when it gets long, and import them with their extension: `import { prompt } from "./prompt.ts"`.
