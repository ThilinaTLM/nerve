import {
  retainConversationStore,
  requestAsyncBashRefresh,
} from "$lib/features/conversations";
async function refreshConversation(id: string) {
  const retained = retainConversationStore(id);
  try {
    await retained.ready;
    await retained.store.recover();
  } finally {
    retained.release();
  }
}
import { refreshFilePane, refreshMermaidPane } from "$lib/features/filesystem";
import { refreshDiffPane, refreshPrPane } from "$lib/features/git";
import { requestLaunchLogRefresh } from "$lib/features/launches";
import { requestLogsRefresh } from "$lib/features/logs";
import { loadSettingsPanel } from "$lib/application/settings";
import { selectCenterTab } from "$lib/application/workspace";
import { createCenterTabRefresh } from "./center-tab-refresh";

export const refreshCenterTab = createCenterTabRefresh({
  refreshConversation: (id) => void refreshConversation(id),
  refreshAsyncBash: requestAsyncBashRefresh,
  refreshLaunch: (id) => {
    void selectCenterTab({ kind: "launch", id });
    requestLaunchLogRefresh(id);
  },
  selectTab: (tab) => void selectCenterTab(tab),
  refreshFile: (id) => void refreshFilePane(id),
  refreshMermaid: (id) => void refreshMermaidPane(id),
  refreshPullRequest: (id) => void refreshPrPane(id),
  refreshDiff: (id) => void refreshDiffPane(id),
  loadSettings: () => void loadSettingsPanel(),
  refreshLogs: requestLogsRefresh,
});
