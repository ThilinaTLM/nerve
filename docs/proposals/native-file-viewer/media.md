# Audio and video

Part of [Native file viewer, editor and previews](README.md). Controls follow [Floating chrome](floating-chrome.md): a `bottom` transport bar with play/pause, the timeline, time, volume and mute, plus a speed menu.

## Backends

Playback sits behind two traits in `nerve-app/src/media/`, so platforms and build targets can swap the engine:

- `AudioSource`: decoded PCM for `rodio`.
- `VideoSource`: probe, frames at a time, seek.

| Backend                  | Used for                                                                                        | Build                            |
| ------------------------ | ----------------------------------------------------------------------------------------------- | -------------------------------- |
| `symphonia` (in-process) | Audio files: MP3, WAV, FLAC, Ogg Vorbis, AAC/M4A                                                | always                           |
| ffmpeg process           | Video, and Opus audio (`.opus`, `.weba`, Opus in `.ogg`/`.oga`), which `symphonia` can't decode | desktop, when an ffmpeg is found |
| Browser decoder (future) | Video and audio in a wasm build                                                                 | `wasm32` only                    |

Audio output is `rodio` (cpal) everywhere. cpal has a WebAudio backend, so the in-process audio path also works in a wasm build.

## Audio

- Streams from `/api/filesystem/media` with Range. Seeking issues a new Range request when the container allows it, and otherwise decodes forward.
- The transport is never auto-hidden, because audio has no picture under it.
- A tab that loses visibility keeps playing until it is closed or paused, as the web's `<audio>` does.

## Video

gpui 0.3 has no cross-platform video surface; `surface()` takes a macOS `CVPixelBuffer` only. ffmpeg therefore decodes in a child process, and raw frames are painted through `img()` with a `RenderImage` per frame. A process boundary keeps ffmpeg's LGPL/GPL build out of our binary, whichever build the user has.

### Finding ffmpeg

`nerve-app/src/media/ffmpeg.rs` resolves `ffmpeg` and `ffprobe` (expected side by side). It checks these locations in order and uses the first one that works:

1. **The client setting:** an `ffmpegPath` in the client's `LocalStorage`, either a directory or the `ffmpeg` binary. This is client-only and never sent to the daemon.
2. **A bundled copy,** only in builds with the `ffmpeg-bundled` feature (see below).
3. **`PATH`.**
4. **Well-known install locations**, because GUI apps often don't inherit the shell's `PATH`:
   - **macOS:** `/opt/homebrew/bin`, `/usr/local/bin`, `/opt/local/bin` (MacPorts).
   - **Windows:**
     - `%LOCALAPPDATA%\Microsoft\WinGet\Links`;
     - `%USERPROFILE%\scoop\shims`;
     - `C:\ProgramData\chocolatey\bin`;
     - `C:\ffmpeg\bin`.
   - **Linux:** `/usr/bin`, `/usr/local/bin`, `/snap/bin`, `~/.local/bin`.

A candidate counts only if `ffmpeg -version` and `ffprobe -version` both exit 0 within 2 s. The result (path, version, and whether it can decode H.264/HEVC/VP9/AV1, from `-decoders`) is cached for the session.

### Without ffmpeg

The video tab shows an `EmptyState`: "Video preview needs ffmpeg. Install ffmpeg, or set its location." It has these actions:

- **Retry:** clears the cache and resolves again, so a fresh install works without a restart.
- **Set ffmpeg location:** a `FloatingPanel` with a path field and Browse. It validates with `-version` and saves to `LocalStorage`.
- **Open…:** the default app, or a copy when the daemon is remote.
- **Copy path.**

Opus audio files show the same state, with "Audio preview of Opus needs ffmpeg". The video tab's More menu also offers "ffmpeg location…". There's no client settings page yet. When one lands, the field moves there too.

### Reading the file

ffmpeg runs on the client, but the file is on the daemon's machine, which may be another host. ffmpeg therefore reads `/api/filesystem/media` over HTTP. The daemon's Bearer token must not go on ffmpeg's command line (`-headers`), because process listings show it to other local users.

So the client runs a **loopback relay**:

- It listens on `127.0.0.1` at a random port, started on first use.
- It serves one random 32-byte path per open video and accepts nothing else.
- It forwards `GET`/`HEAD` with `Range` to the daemon through `nerve-client`, adding the token.
- A path stops working when its tab closes, and the relay stops when no paths remain.

The relay works the same with a local or a remote daemon.

### Probe, decode, play

- **Probe:** `ffprobe -v error -print_format json -show_streams -show_format <relay url>` gives duration, size, rotation, frame rate, codecs and the audio stream. Its error text is shown when it fails (no video stream, or a codec this ffmpeg can't decode).
- **Video frames:** `ffmpeg -ss <t> -i <url> -map 0:v:0 -f rawvideo -pix_fmt bgra -vf scale=<w>:<h> pipe:1`, scaled to the view size and never above the source size, to keep the CPU copy small.
- **Audio:** a second process, `ffmpeg -ss <t> -i <url> -map 0:a:0 -f f32le -ac 2 -ar 48000 pipe:1`, feeds `rodio`. Opus audio files use only this one.
- **Clock:** the audio clock is the master. Frames are shown when due and dropped when late. Video without audio uses the wall clock.
- **Pause:** stops reading the pipes, so ffmpeg blocks on backpressure.
- **Picture:** inset by the floating layer's padding (`FLOATING_INSET`, 12px), so its edges line up with the toolbars, as on the web.
- **Seek and resize:** kill and restart both children at the new `-ss`. The last frame stays on screen until the next one arrives.
- **Poster:** the first frame is decoded when the tab opens.
- **Limits:** expect smooth playback up to 720p on this CPU path; 1080p and above may drop frames. A macOS `surface()` path and `-hwaccel auto` are later optimisations.

### Build features

These Cargo features live in `nerve-app` and are passed through by the workspace and the packaging scripts:

| Feature          | Default | Effect                                                                                                                                                                                                                                                        |
| ---------------- | ------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `video-ffmpeg`   | on      | The ffmpeg backend and its detection. Turning it off leaves video as "Open…" only.                                                                                                                                                                            |
| `ffmpeg-bundled` | off     | Packaging puts pinned **LGPL** builds of `ffmpeg`/`ffprobe` in the app's resources, and detection checks there after the user setting. It is still a child process, so the licence boundary is the same. Packagers must add the LGPL notice and source offer. |

A wasm build can't spawn processes, so `ffmpeg-bundled` doesn't help there. The web build would use a browser decoder (WebCodecs, or the platform `<video>` element) behind the same `VideoSource` trait. `ffmpeg.wasm` is possible, but it is about 30 MB, needs cross-origin isolation, and decodes on the CPU in wasm, so it is a last resort. Desktop code depends only on the traits, which keeps this choice open.
