# Media preview

Video and audio files open in a file tab with a player. The browser build has no media player.

## Transport

Media never travels as base64 JSON: files can be gigabytes and seeking needs byte ranges. The file route answers only the facts of a media file, and `GET /api/filesystem/media` streams its bytes with `Range` support, for the known media extensions only ([`routes.rs`](../../crates/nerve-server/src/files_git/routes.rs), [`media.rs`](../../crates/nerve-workspace/src/files/media.rs)).

## Playback

The client decodes, so a remote daemon works the same ([`media/`](../../crates/nerve-app/src/media/mod.rs)):

- **Audio** (MP3, WAV, FLAC, Ogg Vorbis, AAC) decodes in the app.
- **Video and Opus audio** need `ffmpeg` and `ffprobe`, run as child processes. They are taken from the client setting, a bundled copy, `PATH` or well-known folders ([`ffmpeg.rs`](../../crates/nerve-app/src/media/ffmpeg.rs)).
- `ffmpeg` reads through a loopback relay, so the daemon's token never appears on a command line ([`relay.rs`](../../crates/nerve-app/src/media/relay.rs)).
- Seeking and resizing restart the processes at the current time.

The transport is a [floating toolbar](../ui/design-system.md).
