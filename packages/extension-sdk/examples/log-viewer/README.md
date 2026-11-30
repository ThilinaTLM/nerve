# Log viewer

A panel that shows a log with the shared viewer (`LogView`). `src/backend/logs.ts` is the source:
plain namespace methods `tail`, `before` and `after` that return pages of lines and string cursors.
The log is synthetic and stateless (line `n` exists `n` seconds after a fixed start), so it grows
while you watch. `src/panels/log/Log.svelte` wraps the methods in a `LogSource` over
`host.backend.call` and renders `<LogView>`; the window polls while the frame is visible. The
same methods work in `quick_script` as `demoLog.tail({ limit: 20 })`.
