// Signs the browser in, then loads and starts the client. Sign-in is plain
// HTML: it shows before the large download, works with screen readers and
// phone keyboards, and does not need graphics.

const status = document.getElementById("status");
const form = document.getElementById("sign-in");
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
async function api(path, body) {
  const reply = await fetch(`/api/access/${path}`, {
    method: body ? "POST" : "GET",
    headers: body && { "content-type": "application/json" },
    body: body && JSON.stringify(body),
  });
  const json = await reply.json().catch(() => undefined);
  if (reply.ok) return json;
  const error = new Error(
    json?.error?.message ?? `The server answered ${reply.status}.`,
  );
  error.status = reply.status;
  throw error;
}

/** The session, once the daemon answers: it may still be starting. */
async function session() {
  for (;;) {
    try {
      return await api("session");
    } catch (error) {
      if (error.status !== 503) throw error;
      show("Waiting for Nerve to start…");
      await new Promise((resolve) => setTimeout(resolve, 1000));
    }
  }
}

/** The code of a `#pair=CODE` link, removed from the address and history. */
function takeLinkCode() {
  const code = new URLSearchParams(location.hash.slice(1)).get("pair");
  if (code) history.replaceState(null, "", location.pathname + location.search);
  return code;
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

const pair = (code) =>
  api("pair", {
    code: code.trim().toUpperCase(),
    deviceName: deviceName(),
    kind: /Android|iPhone|iPad/.test(navigator.userAgent)
      ? "mobile"
      : "browser",
    delivery: "cookie",
  });

/** Shows the form until a code is accepted. */
function askForCode(problem) {
  const message = document.getElementById("problem");
  const { code } = form.elements;
  const button = form.querySelector("button");
  message.textContent = problem ?? "";
  status.hidden = true;
  form.hidden = false;
  code.focus();
  return new Promise((resolve) => {
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      button.disabled = true;
      try {
        await pair(code.value);
        form.hidden = true;
        resolve();
      } catch (error) {
        message.textContent = error.message;
        code.select();
      } finally {
        button.disabled = false;
      }
    });
  });
}

async function signIn() {
  const linkCode = takeLinkCode();
  const current = await session();
  if (current.authenticated) return;
  if (!current.pairingAvailable) {
    throw new Error("signing in needs HTTPS. Open Nerve over HTTPS instead.");
  }
  let problem;
  if (linkCode) {
    try {
      return await pair(linkCode);
    } catch (error) {
      problem = error.message;
    }
  }
  await askForCode(problem);
}

try {
  await signIn();
  show("Loading Nerve…");
  const { default: init, start } = await import("./nerve_web.js");
  await init();
  start(webgpu);
} catch (error) {
  console.error(error);
  show(`Nerve could not start: ${error.message ?? error}`);
}
