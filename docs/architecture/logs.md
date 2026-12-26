# Log output and the log viewer

Launch runs and background commands (`async_bash`) show line-oriented output through one viewer and one paging model.

| Concern                          | Code                                                                                  |
| -------------------------------- | ------------------------------------------------------------------------------------- |
| Paging rules                     | [`log_window.rs`](../../crates/nerve-ui/src/components/log_window.rs)                 |
| Loading, catch-up and polling    | [`window.rs`](../../crates/nerve-app/src/views/log_view/window.rs)                    |
| View                             | [`log_view/`](../../crates/nerve-app/src/views/log_view/mod.rs)                       |
| Launch source                    | [`launch_output/source.rs`](../../crates/nerve-app/src/launch_output/source.rs)       |
| Background command source        | [`command_output/source.rs`](../../crates/nerve-app/src/command_output/source.rs)     |
| Launch log storage               | [`launches/logs/`](../../crates/nerve-workspace/src/launches/logs/mod.rs)             |

## Window and sources

A `LogSource` gives the newest lines and the lines before or after a cursor. Cursors are opaque, so sequence numbers and byte offsets both fit. Line keys are stable; a line returned again under the same key replaces the loaded one (an unterminated last line that grew).

The window holds a bounded number of lines and drops answers of older reloads. It follows new output only while the reader is at the end; paging far back stops following until "jump to latest". A source that pushes is refreshed by its owner, others are polled while live, backing off when nothing arrives.

- **Launches** page by event sequence over `launch.logs` and are told of new output.
- **Background commands** page by byte offset into the single output file over `asyncBash.logs`, and are polled.

## Launch output storage

Each run has a folder with the raw stdout and stderr, a combined file and an events file with one line per event and a gapless `seq`. The events file answers queries.

- Raw bytes are written before their event line, so an event never points at bytes that are missing. Files are synced when a run ends, not per chunk.
- Queries use a sparse in-memory index from `seq` to byte offset ([`index.rs`](../../crates/nerve-workspace/src/launches/logs/index.rs)), so reads cost what they return; filtered queries stream.
- A run keeps all of its output.
- Launch records live in memory, so the server removes the folders of earlier daemon runs in the background.

Changing the events format or write order affects the index, the cursors and old folders.
