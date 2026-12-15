# Media preview

Video and audio files open in a file tab with a player, and quick_script video/audio artifacts play inline in their tool call. Images keep their own path (`ImageViewer`, base64 up to 5 MiB).

## Transport

Media never travels as base64 JSON: files can be gigabytes, and seeking needs byte ranges.

- `GET /api/filesystem/file` answers a video or audio file with metadata only (`type: "video" | "audio"`, `mimeType`, `size`, `mtimeMs`) and reads no bytes.
- `GET /api/filesystem/media?projectId&path&v` (`domains/filesystem/media-stream.ts`) streams the file with single-range HTTP `Range` support (206, 416, weak `ETag`/304). It resolves paths exactly like the file route and serves only extensions from the shared media map, so it can never serve HTML, SVG or text. `v` is the file's `mtimeMs`, so a rewritten file gets a fresh URL.
- The element loads with `preload="metadata"`: opening a file reads its header, and playback and seeking fetch further ranges. There is no size limit.
- `<video src>` authenticates with the same-origin session cookie, like `/api/assets`.

## Formats

`MEDIA_MIME_BY_EXTENSION` in `@nervekit/contracts/filesystem` is the single list; the server (Content-Type, allow list) and the app (`mediaKind`) both read it. It lists only formats Chromium plays. `.mkv` is best-effort: Matroska plays when its codecs are ones Chromium decodes (H.264, VP8/VP9, AV1 with AAC, Opus or Vorbis), which covers most screen recorders. A file that fails to decode shows "This file can't be played here" with Download; nothing asks `canPlayType` first, because it is unreliable for Matroska.

## Player chrome

`MediaPlayer` (`ui-kit/renderers/media/`) uses the native element only to decode and buffer; it has no `controls` attribute. Native controls look different in each browser, ignore the theme, and cover our own actions in full screen. Player libraries (media-chrome, Vidstack, Plyr) bring their own buttons, tooltips and styling, which would duplicate the [floating toolbars](../ui/floating-toolbars.md).

- **Pane:** the `FloatingLayer` canvas layout of the image viewer, plus a full-width `bottom` anchor for the transport (`MediaTransport`, `MediaTimeline`). The picture is inset by the layer's margin so its edges line up with the bars. While a video plays, the layer's `idle` state fades the chrome.
- **Inline:** a compact bar inside the artifact frame, without a floating layer.
- Only one player plays at a time, and a player pauses when it is destroyed or hidden.
- The timeline and volume are bits-ui sliders, which track drags from `document`. `FloatingToolbar` stops pointer presses from reaching pannable content underneath, except presses on sliders.

## Clipboard

The web Clipboard API is unreliable in Electron: writes resolve without reaching the system clipboard. ui-kit copy actions (code, SVG, images, video frames) write through `setClipboardBackend` in `ui-kit/browser/clipboard.ts`. The desktop app installs the shell's IPC (`desktop.clipboard.writeText`, `desktop.clipboard.writeImage`) at startup; browsers keep the web API. Image sources are read with `blobFromSource`, which decodes `data:` URLs locally because the app's CSP (`connect-src`) does not allow fetching them.
