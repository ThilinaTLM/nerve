// Connects to a Nerve server, then loads and starts the client. The form is
// plain HTML: it shows before the large download, works with screen readers and
// phone keyboards, and does not need graphics.

const status = document.getElementById("status");
const form = document.getElementById("connect");
const show = (text) => {
  status.textContent = text;
  status.hidden = false;
};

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
  show("The browser stopped drawing Nerve. Reload the page to continue.");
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

new MutationObserver((_, observer) => {
  if (!document.querySelector("canvas")) return;
  observer.disconnect();
  status.hidden = true;
}).observe(document.body, { childList: true });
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

/** One `/api/access` request, never with the browser's cookies. */
async function api(server, path, body) {
  const credential = localStorage.getItem(CREDENTIAL + server);
  const headers = {};
  if (credential) headers.authorization = `Bearer ${credential}`;
  if (body) headers["content-type"] = "application/json";
  let reply;
  try {
    reply = await fetch(`${server}/api/access/${path}`, {
      method: body ? "POST" : "GET",
      credentials: "omit",
      headers,
      body: body && JSON.stringify(body),
    });
  } catch {
    // A browser does not say whether the server is down or refused this page.
    throw new Error(
      `Can't reach ${server}. Check the address, that Nerve runs there, and that this device can open it (Tailscale is on).`,
    );
  }
  const rotated = reply.headers.get("x-nerve-credential");
  if (rotated) localStorage.setItem(CREDENTIAL + server, rotated);
  const json = await reply.json().catch(() => undefined);
  if (reply.ok) return json;
  throw new Error(
    json?.error?.message ?? `The server answered ${reply.status}.`,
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
    throw new Error("That is not a server address.");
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

/** Makes `server` ready to use, pairing with `code` if it does not know this
 * browser. */
async function connect(server, code) {
  const session = await api(server, "session");
  if (!session.authenticated) {
    if (!session.pairingAvailable) {
      throw new Error(
        "Pairing needs HTTPS. Use the server's https:// address.",
      );
    }
    if (!code) throw new Error("Type a pairing code for this server.");
    const { credential } = await api(server, "pair", {
      code: code.toUpperCase(),
      deviceName: deviceName(),
      kind: /Android|iPhone|iPad/.test(navigator.userAgent)
        ? "mobile"
        : "browser",
      delivery: "bearer",
    });
    localStorage.setItem(CREDENTIAL + server, credential);
  }
  localStorage.setItem(SERVER, server);
}

/** Shows the form until it leads to a server; returns that server. */
function askForServer({ server, code, problem }) {
  const message = document.getElementById("problem");
  const fields = form.elements;
  const button = form.querySelector("button");
  const known = Object.keys(localStorage)
    .filter((key) => key.startsWith(CREDENTIAL))
    .map((key) => new Option(key.slice(CREDENTIAL.length)));
  document.getElementById("servers").replaceChildren(...known);
  fields.server.value = server;
  fields.code.value = code ?? "";
  message.textContent = problem ?? "";
  // iOS keeps an installed app's storage apart from the browser's.
  document.getElementById("install").hidden =
    !/iPhone|iPad/.test(navigator.userAgent) || navigator.standalone === true;
  status.hidden = true;
  form.hidden = false;
  (code ? button : server ? fields.code : fields.server).focus();
  return new Promise((resolve) => {
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      button.disabled = true;
      message.textContent = "";
      try {
        const origin = serverOrigin(fields.server.value);
        await connect(origin, fields.code.value.trim());
        form.hidden = true;
        resolve(origin);
      } catch (error) {
        message.textContent = error.message;
      } finally {
        button.disabled = false;
      }
    });
  });
}

/** The server to use: the last one, unless the address asks for another. */
async function chooseServer() {
  const last = localStorage.getItem(SERVER);
  const link = new URLSearchParams(location.hash.slice(1));
  history.replaceState(null, "", location.pathname + location.search);
  if (link.has("server") || link.has("connect")) {
    // Only fills in the form: a link must not connect to its author's server.
    return askForServer({
      server: link.get("server") ?? last ?? DEFAULT_SERVER,
      code: link.get("pair"),
    });
  }
  if (!last) return askForServer({ server: DEFAULT_SERVER });
  try {
    await connect(last);
    return last;
  } catch (error) {
    return askForServer({ server: last, problem: error.message });
  }
}

try {
  const server = await chooseServer();
  show("Loading Nerve…");
  const { default: init, start } = await import("./nerve_web.js");
  await init();
  start(server, webgpu);
} catch (error) {
  console.error(error);
  show(`Nerve could not start: ${error.message ?? error}`);
}
