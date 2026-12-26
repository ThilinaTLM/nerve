// Connects to a Nerve server, then loads and starts the client. The page to
// choose a server is plain HTML: it shows before the large download, works with
// screen readers and phone keyboards, and does not need graphics.

import { registration } from "./push.js";

const element = (id) => document.getElementById(id);
const status = element("status");
const progress = element("progress");
let fading;
const show = (text) => {
  clearTimeout(fading);
  status.classList.remove("leaving", "stopped");
  element("reload").hidden = true;
  element("status-text").textContent = text;
  status.hidden = false;
};
/** A message the user can only leave by loading the page again, which an
 * installed app has no other control for. */
const showStopped = (text) => {
  show(text);
  status.classList.add("stopped");
  element("reload").hidden = false;
};
/** Uncovers the client. */
const fadeOut = () => {
  status.classList.add("leaving");
  fading = setTimeout(() => (status.hidden = true), 200);
};
/** The colour of a phone's status bar, which continues what is below it:
 * `--background` or `--chrome` of `index.html`, as sRGB. */
const BACKGROUND = "#2a241b";
const CHROME = "#221d14";
const colourStatusBar = (colour) => {
  document.querySelector("meta[name=theme-color]").content = colour;
};
element("reload").addEventListener("click", () => location.reload());

// WebGL2 on Linux: Chrome there can lose the WebGPU device at the first
// frame (seen with an NVIDIA GPU, on a page without GPUI too), and GPUI
// then leaves the canvas black. `?renderer=webgpu|webgl` overrides.
const FALLBACK = "nerve.gpui.webgl";
const asked = new URLSearchParams(location.search).get("renderer");
const linux =
  /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);
const webgl2 = !!document.createElement("canvas").getContext("webgl2");
const webgpu =
  asked === "webgpu" ||
  (asked !== "webgl" &&
    !(webgl2 && (linux || sessionStorage.getItem(FALLBACK))));

// GPUI stops drawing when it loses the graphics device.
const lost = (what, detail) => {
  console.error(`${what} was lost: ${detail}`);
  if (what === "WebGPU" && webgl2 && asked !== "webgpu") {
    sessionStorage.setItem(FALLBACK, "1");
    location.reload();
    return;
  }
  showStopped("The browser stopped drawing Nerve.");
};
if (webgpu && globalThis.GPUAdapter) {
  const { requestDevice } = GPUAdapter.prototype;
  GPUAdapter.prototype.requestDevice = async function (...args) {
    const device = await requestDevice.apply(this, args);
    device.lost.then(({ reason, message }) => {
      if (reason !== "destroyed") lost("WebGPU", message);
    });
    return device;
  };
}
addEventListener(
  "webglcontextlost",
  (event) => lost("WebGL", event.statusMessage),
  true,
);

// A browser only lets sound start from a gesture: the first one makes the
// page's audio context (`nerve-app/src/browser/context.rs` uses it).
function unlockAudio() {
  window.nerveAudio ??= new AudioContext();
  window.nerveAudio.resume();
}
for (const type of ["pointerdown", "keydown"]) {
  addEventListener(type, unlockAudio, { capture: true, once: true });
}

new MutationObserver((_, observer) => {
  // GPUI's own message when no graphics backend starts, which `status` covers.
  const failed = document.querySelector("body > p");
  if (failed) {
    observer.disconnect();
    failed.hidden = true;
    showStopped(failed.textContent);
  } else if (document.querySelector("canvas") && !fading) {
    colourStatusBar(CHROME);
    fadeOut();
  }
}).observe(document.body, { childList: true });

// Written into `index.html` by a daemon that serves the page: its own origin
// is then the only server.
const FROM_DAEMON = !!document.querySelector(
  'meta[name="nerve-server"][content="daemon"]',
);

// The server this page last used, and the credential it holds for each server
// (`nerve-client/src/web.rs` reads and replaces those).
const SERVER = "nerve.server";
const CREDENTIAL = "nerve.credential ";
// A page opened from another device has no Nerve server on its own machine.
const DEFAULT_SERVER = /^(localhost|127\.0\.0\.1|\[::1\])$/.test(
  location.hostname,
)
  ? "http://127.0.0.1:3747"
  : "";

/** How long a server may take to answer. One that is asleep or behind a
 * disconnected Tailscale does not refuse, it stays silent. */
const TIMEOUT_MS = 15_000;
/** How long the start waits for the last server before it offers the others. */
const PATIENCE_MS = 3_000;

const failure = (code, message) => Object.assign(new Error(message), { code });

/** One `/api/access` request, never with the browser's cookies. */
async function api(server, path, body) {
  const credential = localStorage.getItem(CREDENTIAL + server);
  const headers = {};
  if (credential) headers.authorization = `Bearer ${credential}`;
  if (body) headers["content-type"] = "application/json";
  const abort = new AbortController();
  const timer = setTimeout(() => abort.abort(), TIMEOUT_MS);
  let reply;
  try {
    reply = await fetch(`${server}/api/access/${path}`, {
      method: body ? "POST" : "GET",
      credentials: "omit",
      headers,
      body: body && JSON.stringify(body),
      signal: abort.signal,
    });
  } catch {
    // A browser does not say whether the server is down or refused this page.
    throw failure(
      "UNREACHABLE",
      navigator.onLine
        ? "Can't reach this server. Check that Nerve runs there and that this device can open the address (Tailscale is on)."
        : "This device is offline.",
    );
  } finally {
    clearTimeout(timer);
  }
  const rotated = reply.headers.get("x-nerve-credential");
  // Not when the server was removed from the list in the meantime.
  if (rotated && localStorage.getItem(CREDENTIAL + server) !== null)
    localStorage.setItem(CREDENTIAL + server, rotated);
  const json = await reply.json().catch(() => undefined);
  if (reply.ok && json) return json;
  throw failure(
    json?.error?.code,
    json?.error?.message ??
      `Nerve did not answer at this address (status ${reply.status}).`,
  );
}

/** The origin of a typed address. Without a scheme, only this computer gets
 * plain HTTP: a server refuses to pair over it from elsewhere. */
function serverOrigin(text) {
  const address = text.trim();
  const local = /^(localhost|127\.\d+\.\d+\.\d+|\[::1\])(:|\/|$)/i;
  const url = /^https?:\/\//i.test(address)
    ? address
    : `${local.test(address) ? "http" : "https"}://${address}`;
  if (/\s/.test(address) || !URL.canParse(url))
    throw failure("ADDRESS", "That is not a server address.");
  return new URL(url).origin;
}

function deviceName() {
  const agent = navigator.userAgent;
  const find = (names) => names.find(([pattern]) => pattern.test(agent))?.[1];
  const browser = find([
    [/Edg\//, "Edge"],
    [/Firefox\//, "Firefox"],
    [/Chrome\//, "Chrome"],
    [/Safari\//, "Safari"],
  ]);
  const system = find([
    [/Android/, "Android"],
    [/iPhone|iPad/, "iOS"],
    [/Mac OS/, "macOS"],
    [/Windows/, "Windows"],
    [/Linux/, "Linux"],
  ]);
  return `${browser ?? "Browser"}${system ? ` on ${system}` : ""}`;
}

/** Signs in to `server`, pairing with `code` if it does not know this
 * browser. */
async function signIn(server, code) {
  const session = await api(server, "session");
  if (session.authenticated) return;
  if (!session.pairingAvailable) {
    throw failure(
      "ADDRESS",
      "Pairing needs HTTPS. Use the server's https:// address.",
    );
  }
  if (!code) throw failure("CODE", "Enter a pairing code for this server.");
  const { credential } = await api(server, "pair", {
    code: code.toUpperCase(),
    deviceName: deviceName(),
    kind: /Android|iPhone|iPad/.test(navigator.userAgent)
      ? "mobile"
      : "browser",
    delivery: "bearer",
  });
  localStorage.setItem(CREDENTIAL + server, credential);
  if (FROM_DAEMON) await dropCookieSession();
}

/** The old web app signed in with a cookie. Ending that session removes its
 * device and push subscription, or this phone would get each push twice. */
async function dropCookieSession() {
  try {
    // The cookie only: no `authorization` header of this client.
    await fetch("/api/access/logout", {
      method: "POST",
      credentials: "same-origin",
      signal: AbortSignal.timeout(TIMEOUT_MS),
    });
  } catch {
    // It expires by itself.
  }
}

/** The servers this browser is paired with, the last used one first. */
function pairedServers(last) {
  return Object.keys(localStorage)
    .filter((key) => key.startsWith(CREDENTIAL))
    .map((key) => key.slice(CREDENTIAL.length))
    .filter((server) => URL.canParse(server))
    .filter((server) => !FROM_DAEMON || server === location.origin)
    .sort((a, b) => (b === last) - (a === last) || a.localeCompare(b));
}

/** A server's short name, and a line that tells it apart from others. */
function serverNames(server) {
  const { hostname, host } = new URL(server);
  if (/^(localhost|127\.\d+\.\d+\.\d+|\[::1\])$/.test(hostname))
    return { name: host, detail: "On this device" };
  const named = /\.[a-z][^.]*$/i.test(hostname);
  return { name: named ? hostname.split(".")[0] : hostname, detail: host };
}

/** The page to choose a server on. `onChosen` gets the server once this browser
 * is signed in to it. With `opened`, the running client opened the page, and
 * Back returns to it. */
function createChooser({ last, opened, onChosen }) {
  const page = element("connect");
  const form = element("add");
  const { server: address, code } = form.elements;
  const submit = element("submit");
  const rows = new Map();
  // Only the newest attempt to connect may change the page.
  let attempt = 0;
  // Signed in to, while the page goes back to the client's history entry.
  let chosen;
  let leaving;

  // ---- servers in the list ----

  function addRow(server) {
    const item = element("server-row").content.cloneNode(true).children[0];
    const find = (name) => item.querySelector(name);
    const names = serverNames(server);
    const row = {
      set(state, message = "") {
        find(".row").hidden = state === "removed";
        find(".removed").hidden = state !== "removed";
        find(".failure").hidden = state !== "failed";
        find(".failure .problem").textContent = message;
        find(".used").hidden = server !== last || state === "connecting";
        find(".spinner").hidden = state !== "connecting";
        find(".detail").textContent =
          { connecting: "Connecting…", unpaired: "Needs a new pairing code" }[
            state
          ] ?? names.detail;
      },
    };
    find(".name").textContent = names.name;
    find(".remove").setAttribute(
      "aria-label",
      `Remove ${names.name} (${names.detail})`,
    );
    find(".removed span").textContent = `Removed ${names.name}`;
    find(".open").addEventListener("click", () => connect(server));
    find(".retry").addEventListener("click", () => {
      // The button goes away with the message it is part of.
      find(".open").focus();
      connect(server);
    });

    let forgotten;
    find(".remove").addEventListener("click", () => {
      attempt++;
      clearProblems();
      forgotten = {
        credential: localStorage.getItem(CREDENTIAL + server),
        last: localStorage.getItem(SERVER) === server,
      };
      localStorage.removeItem(CREDENTIAL + server);
      if (forgotten.last) localStorage.removeItem(SERVER);
      row.set("removed");
      resetForm();
      showBack();
      find(".undo").focus();
    });
    find(".undo").addEventListener("click", () => {
      if (forgotten.credential !== null)
        localStorage.setItem(CREDENTIAL + server, forgotten.credential);
      if (forgotten.last) localStorage.setItem(SERVER, server);
      row.set("idle");
      showBack();
      find(".open").focus();
    });
    row.set("idle");
    rows.set(server, row);
    element("servers").append(item);
  }

  const isPaired = (server) =>
    localStorage.getItem(CREDENTIAL + server) !== null;

  function clearProblems() {
    problem(address, "");
    problem(code, "");
    for (const [server, row] of rows) if (isPaired(server)) row.set("idle");
  }

  /** Connects to a server without asking for anything. */
  async function connect(server) {
    const mine = ++attempt;
    clearProblems();
    rows.get(server)?.set("connecting");
    try {
      await signIn(server);
      if (mine === attempt) choose(server);
    } catch (error) {
      if (mine !== attempt) return;
      reveal();
      if (error.code === "CODE") askForCode(server);
      else if (rows.has(server)) rows.get(server).set("failed", error.message);
      else {
        address.value = server;
        problem(address, error.message);
      }
    }
  }

  // ---- the form ----

  function problem(field, message) {
    element(`${field.id}-problem`).textContent = message;
    field.setAttribute("aria-invalid", String(message !== ""));
  }

  function describeForm(title, note = "") {
    element("form-title").textContent = title;
    element("form-title").hidden = title === "";
    element("form-note").textContent = note;
    element("form-note").hidden = note === "";
  }

  function askForCode(server) {
    rows.get(server)?.set("unpaired");
    describeForm(
      `Pair with ${serverNames(server).name} again`,
      "This device's pairing expired or was removed on the server. Enter a new code.",
    );
    address.value = server;
    code.value = "";
    code.focus();
    form.scrollIntoView({ block: "nearest" });
  }

  const resetForm = () =>
    describeForm(
      rows.size > 0 ? (FROM_DAEMON ? "Pair again" : "Add a server") : "",
    );

  address.addEventListener("input", () => {
    problem(address, "");
    resetForm();
  });
  code.addEventListener("input", () => problem(code, ""));
  address.addEventListener("keydown", (event) => {
    // The keyboard's Next, instead of sending a form without a code.
    if (event.key !== "Enter" || event.isComposing || code.value) return;
    event.preventDefault();
    code.focus();
  });

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const mine = ++attempt;
    clearProblems();
    submit.disabled = true;
    submit.textContent = "Connecting…";
    try {
      if (!FROM_DAEMON && !address.value.trim())
        throw failure("ADDRESS", "Enter the server's address.");
      const server = FROM_DAEMON
        ? location.origin
        : serverOrigin(address.value);
      await signIn(server, code.value.trim());
      if (mine === attempt) choose(server);
    } catch (error) {
      if (mine !== attempt) return;
      const wrongCode = ["CODE", "PAIRING_CODE_INVALID", "RATE_LIMITED"];
      // A page its daemon serves has no address field.
      const field =
        FROM_DAEMON || wrongCode.includes(error.code) ? code : address;
      problem(field, error.message);
      field.focus();
      field.select();
    } finally {
      submit.disabled = false;
      submit.textContent = "Connect";
    }
  });

  // ---- leaving ----

  function choose(server) {
    localStorage.setItem(SERVER, server);
    show(`Connecting to ${serverNames(server).name}…`);
    colourStatusBar(BACKGROUND);
    page.hidden = true;
    if (!opened) return finish(server);
    chosen = server;
    goBack();
  }

  function finish(server) {
    attempt++;
    page.hidden = true;
    removeEventListener("popstate", onPopState);
    visualViewport?.removeEventListener("resize", fitKeyboard);
    visualViewport?.removeEventListener("scroll", fitKeyboard);
    onChosen(server);
  }

  /** Leaves this page's history entry for the client's, so that Back does not
   * lead here later. */
  function goBack() {
    if (leaving) return;
    // In case the browser dropped the entry.
    leaving = setTimeout(returned, 1_000);
    history.back();
  }

  function onPopState(event) {
    if (!opened) return;
    // The client numbers the entries of its open pages and sheets. They are
    // gone, so go to its first one (`follow_history` in `nerve-app/src/web.rs`).
    const depth = typeof event.state === "number" ? event.state : 0;
    if (depth > 0) history.go(-depth);
    else returned();
  }

  function returned() {
    clearTimeout(leaving);
    leaving = undefined;
    const back = canGoBack();
    opened = false;
    showBack();
    if (chosen) finish(chosen);
    else if (back) start(last);
  }

  const canGoBack = () => opened && last !== null && isPaired(last);

  function showBack() {
    const back = canGoBack();
    element("back").hidden = !back;
    page.classList.toggle("can-go-back", back);
    if (back)
      element("back").setAttribute(
        "aria-label",
        `Back to ${serverNames(last).name}`,
      );
    element("caption").textContent = back
      ? `Current server: ${serverNames(last).name}`
      : "Choose a server or add one";
  }

  element("back").addEventListener("click", goBack);

  // ---- showing ----

  /** Keeps the page, and the field being typed in, above the keyboard. */
  function fitKeyboard() {
    const { height, offsetTop, scale } = visualViewport;
    if (scale > 1.01) return;
    const resized = page.style.height !== `${height}px`;
    page.style.top = `${offsetTop}px`;
    page.style.height = `${height}px`;
    const field = document.activeElement;
    if (resized && field?.matches("#connect input"))
      field.scrollIntoView({ block: "center" });
  }

  function reveal() {
    status.hidden = true;
    page.hidden = false;
    colourStatusBar(first ? BACKGROUND : CHROME);
  }

  /** Connects to `server`, showing the page only when that fails or takes
   * long. */
  async function start(server) {
    show(`Connecting to ${serverNames(server).name}…`);
    colourStatusBar(BACKGROUND);
    page.hidden = true;
    const waiting = setTimeout(reveal, PATIENCE_MS);
    await connect(server);
    clearTimeout(waiting);
  }

  address.closest(".field").hidden = FROM_DAEMON;
  for (const server of pairedServers(last)) addRow(server);
  const first = rows.size === 0;
  page.classList.toggle("first-run", first);
  element("title").textContent = first
    ? "Welcome to Nerve"
    : canGoBack()
      ? "Servers"
      : "Connect to Nerve";
  element("caption").hidden = first;
  element("intro").textContent = first
    ? "Nerve runs on your own computer. Pair this device with it to start."
    : "";
  element("intro").hidden = !first;
  element("paired").hidden = first;
  // iOS keeps an installed app's storage apart from the browser's.
  element("install").hidden =
    !/iPhone|iPad/.test(navigator.userAgent) || navigator.standalone === true;
  resetForm();
  showBack();
  addEventListener("popstate", onPopState);
  visualViewport?.addEventListener("resize", fitKeyboard);
  visualViewport?.addEventListener("scroll", fitKeyboard);

  return {
    start,
    /** Pairs with the code of a link to the daemon that serves the page. */
    pair(pairingCode) {
      code.value = pairingCode;
      reveal();
      form.requestSubmit();
    },
    /** Shows the page with the form filled in. */
    ask({ server, code: pairingCode }) {
      address.value =
        server ?? (rows.has(DEFAULT_SERVER) ? "" : DEFAULT_SERVER);
      code.value = pairingCode ?? "";
      reveal();
      if (server || pairingCode) {
        const next = !address.value ? address : pairingCode ? submit : code;
        next.focus();
        next.scrollIntoView({ block: "nearest" });
      } else if (first && matchMedia("(pointer: fine)").matches) {
        // On a phone, the keyboard would cover the welcome.
        (address.value ? code : address).focus();
      }
    },
  };
}

/** Offers to reload once the web server has another build than this page runs.
 * An installed app can stay open for weeks and has no reload control. The
 * build's directory is named after its contents (`cargo xtask web-build`). */
function watchForUpdates() {
  const build = (text) => /([0-9a-f]{16})\/boot\.js/.exec(text)?.[1];
  const running = build(import.meta.url);
  if (!running) return;
  const EVERY_MS = 30 * 60_000;
  const notice = element("update");
  let checked = Date.now();
  let declined;
  async function check() {
    if (document.hidden || Date.now() - checked < 60_000) return;
    checked = Date.now();
    try {
      const response = await fetch("./", { cache: "no-store" });
      const latest = response.ok ? build(await response.text()) : undefined;
      if (!latest || latest === declined) return;
      notice.dataset.build = latest;
      notice.hidden = latest === running;
    } catch {
      // Offline, or the web server is stopped: the next check may work.
    }
  }
  element("update-reload").addEventListener("click", () => location.reload());
  element("update-later").addEventListener("click", () => {
    declined = notice.dataset.build;
    notice.hidden = true;
  });
  document.addEventListener("visibilitychange", check);
  addEventListener("online", check);
  setInterval(check, EVERY_MS);
}

/** The server to use: the last one, unless the address asks for another. */
function chooseServer() {
  const stored = localStorage.getItem(SERVER);
  const last = FROM_DAEMON
    ? location.origin
    : stored && URL.canParse(stored)
      ? stored
      : null;
  const link = new URLSearchParams(location.hash.slice(1));
  // Set by `change_server` in `nerve-app/src/web.rs`; kept for a reload.
  const opened = history.state === "connect";
  history.replaceState(
    opened ? history.state : null,
    "",
    location.pathname + location.search,
  );
  return new Promise((resolve) => {
    const chooser = createChooser({ last, opened, onChosen: resolve });
    // The link's code pairs with the server that sent the page itself.
    if (FROM_DAEMON && link.get("pair") && !opened)
      chooser.pair(link.get("pair"));
    else if (FROM_DAEMON) {
      const paired = localStorage.getItem(CREDENTIAL + last) !== null;
      if (opened || link.has("connect") || !paired) chooser.ask({});
      else chooser.start(last);
    }
    // Only fills in the form: a link must not connect to its author's server.
    else if (opened || link.has("server") || link.has("connect") || !last)
      chooser.ask({ server: link.get("server"), code: link.get("pair") });
    else chooser.start(last);
  });
}

/** How long loading may take before the page says what it is doing, and before
 * it shows a download that the browser's cache should have saved. */
const QUIET_MS = 400;
const CACHED_MS = 2_500;
/** The build this browser has downloaded. Unpacking it from the cache takes a
 * phone a moment too, and would look like a download. */
const DOWNLOADED = "nerve.downloaded";

/** Loads and compiles the client, and shows how far the download is. */
async function loadClient() {
  let loading = true;
  const cached = localStorage.getItem(DOWNLOADED) === import.meta.url;
  const showDownload = () => {
    if (!loading) return show("Starting Nerve");
    show("Downloading Nerve");
    progress.classList.add("shown");
    progress.removeAttribute("aria-hidden");
  };
  const timers = [
    setTimeout(
      () => (cached ? show("Starting Nerve") : showDownload()),
      QUIET_MS,
    ),
    cached && setTimeout(showDownload, CACHED_MS),
  ];
  // Of the unpacked client: a page cannot see how much of the compressed one
  // has arrived.
  const total = Number(progress.dataset.bytes);
  let received = 0;
  const count = async (body) => {
    const reader = body.getReader();
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      received += value.byteLength;
      const share = Math.min(received / total, 1);
      element("progress-fill").style.transform = `scaleX(${share})`;
      progress.setAttribute("aria-valuenow", Math.round(share * 100));
    }
    loading = false;
    localStorage.setItem(DOWNLOADED, import.meta.url);
    if (!progress.classList.contains("shown")) return;
    progress.classList.add("starting");
    show("Starting Nerve");
  };
  try {
    const [client, response] = await Promise.all([
      import("./nerve_web.js"),
      fetch(new URL("./nerve_web_bg.wasm", import.meta.url)),
    ]);
    // Counts a copy: only the response of `fetch` itself lets the browser
    // compile while it loads and keep the compiled code in its cache.
    // `init` reports a download that fails.
    const counted = response.ok && count(response.clone().body).catch(() => {});
    await client.default({ module_or_path: response });
    // Its last message must not cover the client once that is there.
    await counted;
    return client;
  } catch (error) {
    if (!loading) throw error;
    throw new Error(
      "the download failed. Check the connection and try again.",
      { cause: error },
    );
  } finally {
    timers.forEach(clearTimeout);
  }
}

/** The conversation of a `?open=` link, which leaves the address. */
function takeOpenLink() {
  const url = new URL(location.href);
  const conversationId = url.searchParams.get("open");
  if (!conversationId) return undefined;
  url.searchParams.delete("open");
  history.replaceState(history.state, "", url.pathname + url.search + url.hash);
  return conversationId;
}

/** A tapped notification names a conversation while the client runs. */
function followNotifications(server, client) {
  navigator.serviceWorker?.addEventListener("message", ({ data }) => {
    if (data?.type !== "nerve.open-conversation") return;
    if (!data.server || data.server === server)
      return client.open_conversation(data.conversationId);
    // Another server's: load the client again, connected to it.
    localStorage.setItem(SERVER, data.server);
    location.assign(`./?open=${encodeURIComponent(data.conversationId)}`);
  });
  navigator.serviceWorker?.startMessages();
}

/** A notification tapped with no window open names its server too. */
function takeLinkedServer() {
  const url = new URL(location.href);
  const server = url.searchParams.get("server");
  if (!server) return;
  url.searchParams.delete("server");
  history.replaceState(history.state, "", url.pathname + url.search + url.hash);
  // Only one this browser is paired with: a link must not add one.
  if (localStorage.getItem(CREDENTIAL + server) !== null)
    localStorage.setItem(SERVER, server);
}

try {
  takeLinkedServer();
  // Takes the old web app's place, also before a sign-in.
  if (FROM_DAEMON && "serviceWorker" in navigator)
    registration(location.origin).catch((error) => console.warn(error));
  const server = await chooseServer();
  const client = await loadClient();
  client.start(server, webgpu, FROM_DAEMON, takeOpenLink());
  followNotifications(server, client);
  watchForUpdates();
} catch (error) {
  console.error(error);
  showStopped(`Nerve could not start: ${error.message ?? error}`);
}
