// The browser's side of Web Push, for the client's settings
// (`nerve-app/src/browser/push.rs` calls `window.nervePush`).

const FROM_DAEMON = !!document.querySelector(
  'meta[name="nerve-server"][content="daemon"]',
);

async function scopeName(server) {
  const bytes = new TextEncoder().encode(server);
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(hash).slice(0, 8), (byte) =>
    byte.toString(16).padStart(2, "0"),
  ).join("");
}

/** The worker that gets `server`'s pushes, once it is active. A daemon's own
 * page has one for the whole site, as the old web app had; a page that uses
 * several servers has one per server, because each has its own push key. */
export async function registration(server) {
  const worker = FROM_DAEMON
    ? await navigator.serviceWorker.register("/sw.js", { scope: "/" })
    : await navigator.serviceWorker.register(
        `./sw.js?server=${encodeURIComponent(server)}`,
        { scope: `./push/${await scopeName(server)}/` },
      );
  if (worker.active) return worker;
  const installing = worker.installing ?? worker.waiting;
  await new Promise((resolve, reject) => {
    const check = () => {
      if (installing.state === "activated") resolve();
      if (installing.state === "redundant")
        reject(new Error("The service worker did not start."));
    };
    installing.addEventListener("statechange", check);
    check();
  });
  return worker;
}

const apis = () =>
  "serviceWorker" in navigator &&
  "PushManager" in window &&
  "Notification" in window;

window.nervePush = {
  environment: () => ({
    apis: apis(),
    ios:
      /iPhone|iPad|iPod/.test(navigator.userAgent) ||
      (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1),
    standalone:
      matchMedia("(display-mode: standalone)").matches ||
      navigator.standalone === true,
    permission: "Notification" in window ? Notification.permission : "",
  }),

  /** Must run from a tap: the permission prompt needs a gesture. Gives the
   * subscription as JSON, or nothing when the user refused. */
  async subscribe(server, publicKey) {
    if ((await Notification.requestPermission()) !== "granted") return "";
    const worker = await registration(server);
    const subscription =
      (await worker.pushManager.getSubscription()) ??
      (await worker.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: publicKey,
      }));
    const { endpoint, expirationTime, keys } = subscription.toJSON();
    return JSON.stringify({ endpoint, expirationTime, keys });
  },

  async unsubscribe(server) {
    const worker = await registration(server);
    await (await worker.pushManager.getSubscription())?.unsubscribe();
  },
};
