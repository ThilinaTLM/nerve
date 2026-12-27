// The service worker: Web Push only. It caches nothing, and replaces the worker
// of the old web app, deleting what that one had cached and keeping the
// browser's push subscription.

/** The server whose pushes this worker gets, when the page may use several
 * (`push.js`); a daemon's own page needs none. */
const SERVER = new URL(self.location.href).searchParams.get("server");

self.addEventListener("install", () => self.skipWaiting());

self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      for (const name of await caches.keys()) await caches.delete(name);
      await self.clients.claim();
    })(),
  );
});

const INPUT_TEXT = {
  approval: "Approval needed",
  user_input: "Question for you",
  plan_review: "Plan ready for review",
  configuration_blocked: "Setup needed",
};

const RESULT_TEXT = {
  finished: "Agent finished",
  failed: "Agent failed",
  interrupted: "Agent interrupted",
};

const ATTENTION_REASONS = new Set([
  "input",
  "finished",
  "failed",
  "interrupted",
]);

/** A light shape check; the daemon is the only sender. */
function parsePayload(data) {
  let value;
  try {
    value = data?.json();
  } catch {
    return undefined;
  }
  if (!value || typeof value !== "object") return undefined;
  if (value.type === "test") return { type: "test" };
  if (
    value.type === "attention" &&
    typeof value.conversationId === "string" &&
    typeof value.openConversationId === "string" &&
    typeof value.conversationTitle === "string" &&
    ATTENTION_REASONS.has(value.reason)
  )
    return value;
  return undefined;
}

/** The notification of a payload, which holds no transcript text. */
function notificationContent(payload) {
  if (payload.type === "test") {
    return {
      title: "Nerve notifications work",
      body: "You will be notified when an agent needs you.",
      tag: "nerve-test",
    };
  }
  const text =
    payload.reason === "input"
      ? INPUT_TEXT[payload.inputKind ?? "approval"]
      : RESULT_TEXT[payload.reason];
  return {
    title: payload.subAgentTitle
      ? `${payload.subAgentTitle} · ${text.charAt(0).toLowerCase()}${text.slice(1)}`
      : text,
    body: [payload.projectName, payload.conversationTitle]
      .filter(Boolean)
      .join(" · "),
    // One notification per conversation; a newer one replaces the older.
    tag: payload.conversationId,
    openConversationId: payload.openConversationId,
  };
}

self.addEventListener("push", (event) => {
  const payload = parsePayload(event.data);
  if (!payload) return;
  const content = notificationContent(payload);
  event.waitUntil(
    self.registration.showNotification(content.title, {
      body: content.body,
      tag: content.tag,
      renotify: true,
      icon: "./pwa-192x192.png",
      data: { conversationId: content.openConversationId },
    }),
  );
});

/** Where a tap leads with no window open. */
function openUrl(conversationId) {
  if (!conversationId) return "./";
  const query = new URLSearchParams({ open: conversationId });
  if (SERVER) query.set("server", SERVER);
  return `./?${query}`;
}

async function openApp(conversationId) {
  const windows = await self.clients.matchAll({
    type: "window",
    includeUncontrolled: true,
  });
  const existing = windows.find((client) => "focus" in client);
  if (existing) {
    await existing.focus();
    if (conversationId) {
      existing.postMessage({
        type: "nerve.open-conversation",
        conversationId,
        server: SERVER,
      });
    }
    return;
  }
  await self.clients.openWindow(openUrl(conversationId));
}

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  event.waitUntil(openApp(event.notification.data?.conversationId));
});
