# Discover and the guided tour in the GPUI client

**Status:** Proposed · **Labels:** feature, onboarding, native, desktop-gpui

> The web app's Discover page (release news, setup guides, tips) in the GPUI client (`packages/desktop-gpui`), from the same content files, and later the guided tour. No daemon or database change.

## Problem

A native user is not told what a release added or what is still to set up, and there is no walkthrough of the workspace.

## Current state

Under `packages/workbench-app/src/lib/app/discover/` (about 3,000 lines with tests):

- **Content as data:** `content/news.ts`, `tips.ts`, `resources.ts`. Entries carry a release, a content version and an optional action: a settings page and section, a guide, or a link (`content/entries.ts`). `scripts/release/prepare-release.ts` stamps unreleased news.
- **Rules:** `policy.ts` groups by release, counts unread entries, drives the title-bar badge and opens the page on its own a limited number of times after an upgrade. Read state is in `localStorage` (`progress.ts`).
- **Guides:** `guides/catalog.ts` and `setup-content.ts` (setup steps with completion signals), `tour-content.ts` (21 steps anchored by `data-tour-id`), `components/GuideOverlay.svelte`.
- **Native:** nothing; no Discover tab, button or tour.

## Goals

1. The same news, tips and setup guides, without a second copy of the text.
2. The same unread and auto-open behaviour.
3. Actions that lead to the native page or control.

## Non-goals

- The web's artwork (`DiscoverNewsArtwork.svelte`).
- News about things only the web or mobile client has.
- Sharing read state between clients; it is client-local on the web too.

## Design

- **One source:** a build step like the contracts export writes news, tips, resources and setup guides to JSON, which `nerve-app` embeds. The content files import only types, so `tsx` can load them (not run).
- **Client filter:** entries gain an optional `clients` field; without it they show in both. Actions naming a settings section the native client lacks fail a test.
- **Page:** a centre tab with release groups, a "Get set up" list with completion from the same signals, tips and links. The title-bar button carries the web's badge. `policy.ts` and `progress.ts` are ported with their tests; state lives in `LocalStorage`.
- **Tour (second step):** views register the bounds of named anchors; an overlay draws the card beside one and uses the step's fallback text when the anchor is not on screen. Steps for missing features are skipped.

## Contract additions

None. The content export is a build input, not a wire contract.

## Work breakdown

1. Content export and client filter.
2. Discover tab, badge, unread and auto-open.
3. Setup guides.
4. Guided tour, only if wanted.

## Acceptance

- A news entry added to `news.ts` appears in both clients after a build.
- Unread counts clear when read, and the page opens on its own as often as the web's.
- Every action opens an existing native page.

## Open questions

1. **Is the tour worth its cost?** It needs anchors throughout the workspace and upkeep with every layout change. **Recommendation:** ship steps 1–3 and decide later.
2. **Auto-open in an experimental client?** **Recommendation:** badge only until the client is a release track of its own.
