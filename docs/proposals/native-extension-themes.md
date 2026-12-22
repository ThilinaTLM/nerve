# Extension themes in the GPUI client

**Status:** Proposed · **Labels:** feature, extensions, theming, native, desktop-gpui

> Colour themes that extensions contribute, listed and applied in the GPUI client (`packages/desktop-gpui`) like the built-in ones. The daemon already serves them as data. No daemon or database change.

## Problem

A theme from an installed extension shows in the web app's Appearance page and nowhere in the native client.

## Current state

- **Theme data:** `extensions.ui.themes` returns `{ id: "ext:<extension>/<theme>", label, kind, tokens }` for enabled user extensions whose theme passed validation, including contrast rules. A theme is 8 colour inputs and 9 syntax colours, each a hex value or an `rgb`, `hsl`, `hwb`, `lab`, `lch`, `oklab` or `oklch` function (`packages/contracts/src/domains/extensions/theme-file.ts`).
- **Web:** `workbench-app/src/lib/platform/appearance/extension-themes.svelte.ts` injects the tokens as CSS, caches the chosen theme so it paints before the daemon answers, and falls back to the default when the theme is gone. It reloads on `extensions.changed`.
- **Native:** `nerve-ui/src/theme.rs` has a closed `ThemeId` enum and derives every other colour from the inputs, toning syntax colours down by a fixed factor. The choice is stored client-local (`settings/appearance.rs`, `main.rs`). `extensions.changed` is exported; `extensions.ui.themes` is not.

## Goals

1. Extension themes appear as cards in Settings › Appearance with the extension's name, and apply at once.
2. The chosen theme is used from the first frame, and survives a daemon that is not there yet.
3. A removed or disabled theme falls back to the default with no broken colours.

## Non-goals

- Themes from anywhere but installed extensions; editing themes.
- Extension tuning of the surface steps and mixes (the contract forbids it).

## Design

- **`Theme` from inputs:** `theme.rs` builds a theme from `(inputs, syntax, dark)`; the built-ins pass their constants and extension themes pass parsed values with the default steps and mixes of their `kind`. `ThemeId` stays for the built-ins, inside a `ThemeChoice` that is either one of them or an extension id.
- **Colour parsing:** `csscolorparser` 0.9.2 (MIT or Apache-2.0, Rust 1.85, release list updated 2026-11-19; checked on crates.io 2026-12-23) covers every function the contract allows. Whether it accepts `none` components and all angle units is not verified; the tests use the contract's cases. A theme with a colour that does not parse is left out and logged.
- **Cache:** `LocalStorage` keeps the chosen extension theme's id, kind and tokens next to `theme`, rewritten when the daemon's list changes.
- **Loading:** after connecting and on `extensions.changed`. An unreachable daemon keeps the cache; a list without the chosen theme selects the default.
- `--theme` also accepts an `ext:` id once it is cached.

## Contract additions

Export only: the `extensions.ui.themes` operation.

## Work breakdown

1. `Theme` from inputs, with tests that the built-ins are unchanged.
2. Parser, export, loading and cache.
3. Appearance cards, with an empty state that says where themes come from.

## Acceptance

- The same test extension theme looks the same in both clients (surfaces, status colours, code).
- Restarting the client shows the extension theme from the first frame.
- Disabling the extension switches to the default theme.

## Open questions

1. **Tone extension syntax colours down too?** Built-ins are toned down natively. **Recommendation:** yes, the same factor, so code reads alike under every theme.
