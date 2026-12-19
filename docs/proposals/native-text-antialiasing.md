# Native text antialiasing (GPUI client)

**Status:** Proposed · **Labels:** native, desktop-gpui, typography, settings

> Make the GPUI client's text antialiasing follow the operating system, with a client setting to override it once the native client has a settings screen. Today the client always draws grayscale text at gamma 1.0. Nothing here changes the daemon, the protocol or the database.

## Problem

Glyph antialiasing decides how heavy and how sharp text looks. Users pick it at the OS level (GNOME, KDE, fontconfig, Windows ClearType), and other apps, including the Electron client, follow that choice. The GPUI client used to ignore it and is now hardcoded instead:

- **Before** (`gpui` defaults on Linux): subpixel (LCD) antialiasing whenever the GPU supports dual-source blending, at gamma 1.8. On a system set to grayscale this gave every glyph colour fringes and about 12% more ink than Chromium drew for the same text.
- **Now** (`nerve-ui/src/assets.rs`: `load_fonts` and `init_text_rendering_env`): always grayscale, at gamma 1.0 unless `GPUI_FONTS_GAMMA` is set. This matches the Electron client on grayscale systems, but takes subpixel text away from users who chose it, for example on a 1× LCD or with ClearType on Windows.

## Background

| Mode               | Strengths                                                                                                                  | Weaknesses                                                                                                                                                                                                                       |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Grayscale          | Looks the same on every panel type, orientation, scale and background. No colour fringes in screenshots or screen sharing. | Slightly softer small text on low-DPI LCDs.                                                                                                                                                                                      |
| Subpixel (RGB/BGR) | Three times the horizontal edge resolution on a striped LCD at about 1× scale.                                             | Needs the panel's stripe order. Fringes on OLED layouts (pentile, WOLED, QD-OLED), rotated panels and translucent surfaces, and in scaled copies of the screen. Adds almost nothing at 2× and above (macOS dropped it in 10.14). |

Measured on Outfit 15px, `#e0ded5` on `#2a241b`, the line "A hard break starts a new one.":

| Renderer                                                     | Ink (summed coverage) | Fully solid pixels |
| ------------------------------------------------------------ | --------------------- | ------------------ |
| Chromium, system grayscale, no hinting (the Electron client) | 538                   | 21%                |
| GPUI, subpixel, gamma 1.8 (old default)                      | 602                   | 8.5%               |
| GPUI, grayscale, gamma 1.8                                   | 606                   | 18%                |
| GPUI, grayscale, gamma 1.0 (current)                         | 536                   | 18%                |

Gamma decides how heavy text looks. The antialiasing mode decides whether it has colour fringes. GPUI also always hints glyphs (`gpui_renderer_wgpu` `cosmic_text_system.rs`: `.hint(true)`), so its edges are slightly softer than Chromium's with hinting off. That cannot be changed without patching gpui.

## Current state

- **gpui exposes:**
  - `App::set_text_rendering_mode(TextRenderingMode::{PlatformDefault, Subpixel, Grayscale})`, applied per glyph at paint time, so it can change at runtime.
  - `PlatformWindow::is_subpixel_rendering_supported()`. On Linux it checks GPU dual-source blending, and Wayland reads the output's `wl_output` subpixel layout to pick RGB or BGR.
  - The renderer reads `GPUI_FONTS_GAMMA` (1.0–2.2) and `GPUI_FONTS_GRAYSCALE_ENHANCED_CONTRAST` once, when it is created.
- **The client** sets `Grayscale` in `nerve_ui::load_fonts` and defaults `GPUI_FONTS_GAMMA` to 1.0 at the top of `main` (`nerve_ui::init_text_rendering_env`).
- **The client has no settings screen yet.** Client-local preferences such as theme and dock layout live in `LocalStorage` (`$NERVE_HOME/gpui/local-storage.json`).

## Goals

1. By default, the client draws text the way the OS asks, so it matches the Electron client and other apps on the same machine.
2. A client setting overrides that choice, shown in the native settings screen once one exists.
3. Gamma stays where the measurements put it (1.0) unless the user or an environment variable changes it.

## Non-goals

- Changing glyph hinting. It is hardcoded in `gpui_renderer_wgpu`; revisit only if gpui exposes it upstream.
- A daemon-side or synced setting. Antialiasing belongs to the display a client runs on, not to the user's Nerve home, so it stays client-local.
- The Electron client, which already follows the OS through Chromium.

## Design

### Setting

`text.antialiasing`, stored in `LocalStorage`:

- `system` (default): follow the OS (below).
- `grayscale`.
- `subpixel`: used only where gpui reports subpixel support. Elsewhere it falls back to grayscale.

Contrast (gamma) stays an advanced option, `text.gamma` (1.0–2.2, default 1.0). The renderer reads it only at startup, so changing it takes effect after a restart, and the setting says so. `GPUI_FONTS_GAMMA` still overrides both, for debugging.

### Resolving `system`

Read once at startup, then again when the OS reports a change, where it does:

- **Linux GNOME and other GTK desktops:** `org.gnome.desktop.interface font-antialiasing` (`none` | `grayscale` | `rgba`), through the settings portal (`org.freedesktop.portal.Settings`), which also emits changes. Fall back to fontconfig's `rgba` for the default pattern (`fc-match`, or the fontconfig library), which also covers KDE's `XftSubPixel`.
- **Windows:** ClearType on (`SPI_GETFONTSMOOTHINGTYPE` = `FE_FONTSMOOTHINGCLEARTYPE`) means subpixel; otherwise grayscale. Check whether gpui's Windows `PlatformDefault` already does this; if so, `system` can map to `PlatformDefault` there.
- **macOS:** grayscale (the OS has no subpixel mode since 10.14).

`rgba` or ClearType maps to `TextRenderingMode::Subpixel`, and gpui then decides per window whether it can draw it, and in which stripe order. Everything else maps to `Grayscale`. `none` (antialiasing off) also maps to `Grayscale`, since gpui has no aliased mode.

### Code

- `nerve-ui`: a small `text_rendering` module that owns the setting type, the system probe and `apply(cx)`. `load_fonts` calls `apply` instead of hardcoding `Grayscale`.
- `nerve-app`: reads the setting from `LocalStorage` at startup, before the renderer exists, so `text.gamma` can set `GPUI_FONTS_GAMMA`. It writes the setting from the future settings screen, then calls `apply` and refreshes windows. Gamma changes ask for a restart.

## Work packages

1. **System probe and default:** the `system` mode on Linux (portal, then fontconfig), Windows and macOS, with unit tests for the value mapping. Until the settings screen exists, an environment variable `NERVE_GPUI_TEXT_AA=system|grayscale|subpixel` overrides it, for QA.
2. **Setting storage:** `text.antialiasing` and `text.gamma` in `LocalStorage`, read at startup.
3. **Settings screen:** add both to the native settings screen under Appearance, with a live preview line. Depends on the settings screen existing.

## Verification

- Unit tests: mapping of each system value, and env var and setting precedence.
- GPUI QA (`gpui-qa` skill) under Xvfb: screenshots of the same Markdown sample in each mode. Check colour fringes and ink against the table above. Xvfb has no portal, so also check the fontconfig fallback with `FONTCONFIG_FILE` pointing at configs with `rgba` `none` and `rgb`.
- Manual check on a Wayland desktop with the GNOME setting toggled between grayscale and subpixel.

## Open questions

- Should `subpixel` be offered at all when the window reports no support, or should the setting be disabled with a hint?
- Does the portal emit `font-antialiasing` changes on KDE, or only on GNOME? This decides whether we also watch fontconfig files.
