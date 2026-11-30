<script lang="ts">
import {
  createLogWindow,
  host,
  LogView,
  type LogAfterPage,
  type LogPage,
  type LogSource,
} from "@nervekit/extension-sdk/ui";

// The source calls the backend's `tail`, `before` and `after` (src/backend/logs.ts). The viewer
// never reads a cursor, so whatever the backend returns goes through as is.
const call = async <T>(
  name: string,
  args: { cursor?: string; limit: number },
) => (await host.backend.call(`demoLog.${name}`, args)) as T;

const source: LogSource = {
  tail: (limit) => call<LogPage>("tail", { limit }),
  before: (cursor, limit) => call<LogPage>("before", { cursor, limit }),
  after: (cursor, limit) => call<LogAfterPage>("after", { cursor, limit }),
  // No `subscribe`: a frame has no push channel, so the window polls while the frame is visible.
  live: () => true,
};

const logs = createLogWindow(source, { pageSize: 200, pollMs: 2000 });
$effect(() => () => logs.dispose());
</script>

<LogView {logs} scopeKey="log-viewer:demo" ariaLabel="Demo log" />
