#!/usr/bin/env python3
"""Nerve GPUI driver: inspect and operate the native client like a browser driver.

Linux only. Every session runs in a private Xvfb with a private session D-Bus
and a private AT-SPI accessibility bus, with HOME and XDG directories in a
temporary folder. It never inherits or captures the user's display or buses.

GPUI exposes its UI through AccessKit. With an accessibility bus enabled, the
app's roles, accessible names, states and bounds become an AT-SPI tree that
this driver reads (the same tree a screen reader sees). Input is real X11
input through xdotool, and screenshots come from ImageMagick `import`.

Library use:

    from uidriver import Session
    s = Session.start(home="data/storage-3", size=(1280, 800))
    s.resize(1024, 640); s.settle()
    print(audit(s.snapshot(), profile="small"))
    s.click("button:Send"); s.screenshot("out.png"); s.stop()

CLI: see `uidriver.py --help` and the gpui-qa skill (SKILL.md beside this folder).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import perftrace  # noqa: E402

def _repo_root() -> Path:
    """The Nerve checkout: the first ancestor of this file or the working
    directory that contains packages/nerve-gpui."""
    for start in (Path(__file__).resolve(), Path.cwd().resolve()):
        for candidate in (start, *start.parents):
            if (candidate / "packages" / "nerve-gpui").is_dir():
                return candidate
    return Path.cwd()


ROOT = _repo_root()
GPUI_ROOT = ROOT / "packages" / "nerve-gpui"
STATE_DIR = GPUI_ROOT / "target" / "ui-driver"
DEFAULT_BINARY = GPUI_ROOT / "target" / "debug" / "nerve-gpui"
# `cargo build --profile profiling -p nerve-desktop --features perf`: release
# speed, line tables for `perf cpu`, and the app's performance trace.
PERF_BINARY = GPUI_ROOT / "target" / "profiling" / "nerve-gpui"
LAB_BINARY = GPUI_ROOT / "target" / "debug" / "nerve-lab"
PERF_BUILD = "cd packages/nerve-gpui && cargo build --profile profiling -p nerve-desktop --features perf"
# The app flushes its trace every 250 ms (nerve_ui::perf::FLUSH_INTERVAL).
PERF_FLUSH = 0.35
# The app's window title (nerve-app desktop.rs). The private display holds only
# this app, so the title alone identifies its window.
WINDOW_TITLE = "Nerve"
THEMES = ("nerve-dark", "nerve-light", "melange-dark", "melange-light", "graphite", "indigo")
SCREEN = "3840x2400x24"

# AT-SPI role names treated as things a user can operate.
INTERACTIVE_ROLES = {
    "button", "push button", "toggle button", "check box", "radio button",
    "page tab", "entry", "password text", "combo box", "menu item",
    "check menu item", "radio menu item", "link", "slider", "spin button",
    "switch", "list item",
}
# Containers that move focus among their items with arrow keys (roving focus):
# an item inside a focusable one is reachable without being focusable itself.
COMPOSITE_ROLES = {"page tab list", "list", "list box", "menu", "menu bar", "radio group", "tree", "table", "grid"}
# Button hosts draw their focus ring outside the face (2 px ring + 2 px gap),
# so neighbouring hosts legitimately overlap by up to this much per side.
RING_INSET = 4

# Window profiles: logical size and the minimum target size there. The client
# is desktop-only with pointer input, so every profile uses the 24 px minimum
# (ui-kit's icon-action size). `compact` is the app's minimum window size.
PROFILES = {
    "compact": {"size": (720, 480), "min_target": 24, "input": "pointer"},
    "small": {"size": (1024, 640), "min_target": 24, "input": "pointer"},
    "laptop": {"size": (1280, 800), "min_target": 24, "input": "pointer"},
    "desktop": {"size": (1440, 900), "min_target": 24, "input": "pointer"},
    "wide": {"size": (1920, 1080), "min_target": 24, "input": "pointer"},
}


# Replaces the system's ALSA configuration, so a session never opens the user's
# sound cards: the only output is a PipeWire in the session's XDG_RUNTIME_DIR.
ALSA_CONFIG = "pcm.!default { type pipewire }\nctl.!default { type pipewire }\n"


class DriverError(RuntimeError):
    """A failure the caller can act on; the CLI prints it without a traceback."""


# ── Geometry and tree model (pure; unit tested) ──────────────────────────────


@dataclass(frozen=True)
class Rect:
    x: float
    y: float
    w: float
    h: float

    @property
    def right(self) -> float:
        return self.x + self.w

    @property
    def bottom(self) -> float:
        return self.y + self.h

    @property
    def empty(self) -> bool:
        return self.w <= 0 or self.h <= 0

    def intersect(self, other: "Rect") -> "Rect":
        x, y = max(self.x, other.x), max(self.y, other.y)
        r, b = min(self.right, other.right), min(self.bottom, other.bottom)
        return Rect(x, y, max(0.0, r - x), max(0.0, b - y))

    def inset(self, d: float) -> "Rect":
        return Rect(self.x + d, self.y + d, max(0.0, self.w - 2 * d), max(0.0, self.h - 2 * d))

    def center(self) -> tuple[int, int]:
        return int(self.x + self.w / 2), int(self.y + self.h / 2)

    def as_list(self) -> list[float]:
        return [round(self.x, 1), round(self.y, 1), round(self.w, 1), round(self.h, 1)]


@dataclass
class Node:
    ref: str
    role: str
    name: str
    bounds: Rect | None
    states: set[str]
    path: tuple
    depth: int
    parent: "Node | None" = None
    children: list["Node"] = field(default_factory=list)
    # Bounds after clipping by every ancestor and the window; None if unknown.
    visible: Rect | None = None

    @property
    def interactive(self) -> bool:
        return self.role in INTERACTIVE_ROLES

    def ancestors(self):
        node = self.parent
        while node is not None:
            yield node
            node = node.parent

    def to_json(self) -> dict:
        out = {"ref": self.ref, "role": self.role, "name": self.name}
        if self.bounds:
            out["bounds"] = self.bounds.as_list()
        if self.visible is not None:
            out["visible"] = None if self.visible.empty else self.visible.as_list()
        if self.states:
            out["states"] = sorted(self.states)
        return out


@dataclass
class Snapshot:
    viewport: Rect
    scale: float
    nodes: list[Node]

    def find(self, selector: str) -> list[Node]:
        match = parse_selector(selector)
        return [n for n in self.nodes if match(n)]

    def by_ref(self, ref: str) -> Node | None:
        ref = ref.lstrip("@")
        return next((n for n in self.nodes if n.ref == ref), None)

    def signature(self) -> str:
        parts = [
            (n.role, n.name, n.bounds.as_list() if n.bounds else None, sorted(n.states))
            for n in self.nodes
        ]
        return hashlib.sha1(json.dumps([self.viewport.as_list(), parts]).encode()).hexdigest()


def build_tree(raw: dict, viewport: Rect, scale: float = 1.0) -> Snapshot:
    """Turn a raw nested dict (role, name, bounds, states, children) into a Snapshot.

    Refs are e1..eN in depth-first order. `path` identifies a node across
    snapshots by role, name and its index among same-role/name siblings.
    """
    nodes: list[Node] = []

    def visit(item, parent, depth, path):
        b = item.get("bounds")
        bounds = Rect(*b) if b and b[2] >= 0 and b[3] >= 0 and b[0] > -1e6 else None
        node = Node(
            ref=f"e{len(nodes) + 1}", role=item.get("role", ""), name=item.get("name") or "",
            bounds=bounds, states=set(item.get("states", ())), path=path, depth=depth,
            parent=parent,
        )
        clip = viewport
        for anc in node.ancestors():
            if anc.bounds is not None and not anc.bounds.empty:
                clip = clip.intersect(anc.bounds)
        node.visible = bounds.intersect(clip) if bounds is not None else None
        nodes.append(node)
        if parent is not None:
            parent.children.append(node)
        seen: dict[tuple, int] = {}
        for child in item.get("children", ()):
            key = (child.get("role", ""), child.get("name") or "")
            index = seen.get(key, 0)
            seen[key] = index + 1
            visit(child, node, depth + 1, path + (key + (index,),))

    for top in raw.get("children", ()):
        visit(top, None, 0, ((top.get("role", ""), top.get("name") or "", 0),))
    return Snapshot(viewport=viewport, scale=scale, nodes=nodes)


_SELECTOR = re.compile(r"^(?P<role>[a-z ]*)(?:(?P<op>[:=~])(?P<name>.*))?$")


def parse_selector(selector: str):
    """`role`, `role:name` (case-insensitive substring), `role=name` (exact),
    `role~regex`; an empty role matches any role, e.g. `:Settings`."""
    m = _SELECTOR.match(selector.strip())
    if not m:
        raise DriverError(f"bad selector {selector!r}: use role, role:name, role=name or role~regex")
    role, op, name = m.group("role").strip(), m.group("op"), m.group("name")

    def match(node: Node) -> bool:
        if role and node.role != role:
            return False
        if op is None:
            return True
        if op == ":":
            return name.lower() in node.name.lower()
        if op == "=":
            return node.name == name
        return re.search(name, node.name) is not None

    return match


def format_tree(snap: Snapshot, interactive_only: bool = False) -> str:
    lines = [f"viewport {int(snap.viewport.w)}x{int(snap.viewport.h)} scale {snap.scale:g}"]
    for n in snap.nodes:
        if interactive_only and not n.interactive:
            continue
        flags = []
        if n.visible is not None and n.visible.empty:
            flags.append("hidden")
        for s in ("focused", "selected", "checked", "expanded"):
            if s in n.states:
                flags.append(s)
        if n.interactive and "focusable" not in n.states:
            flags.append("not-focusable")
        b = n.bounds.as_list() if n.bounds else "-"
        indent = "" if interactive_only else "  " * n.depth
        lines.append(f"{indent}{n.ref} {n.role} {n.name!r} {b}" + (f" [{' '.join(flags)}]" if flags else ""))
    return "\n".join(lines)


def audit(snap: Snapshot, profile: str = "desktop", min_target: float | None = None) -> list[dict]:
    """Layout findings for one snapshot. Sizes are compared in logical pixels."""
    spec = PROFILES.get(profile, PROFILES["desktop"])
    minimum = spec["min_target"] if min_target is None else min_target
    scale = snap.scale or 1.0
    vp = snap.viewport
    findings: list[dict] = []

    def add(rule, node, detail, other=None):
        item = {"rule": rule, "ref": node.ref, "role": node.role, "name": node.name, "detail": detail}
        if node.bounds:
            item["bounds"] = node.bounds.as_list()
        if other is not None:
            item["other"] = {"ref": other.ref, "role": other.role, "name": other.name}
        findings.append(item)

    shown = [n for n in snap.nodes if n.bounds is not None and n.visible is not None and not n.visible.empty]
    for n in snap.nodes:
        if n.interactive and not n.name.strip():
            add("unlabeled", n, "interactive element has no accessible name")
        elif n.role in COMPOSITE_ROLES and not n.name.strip() and any(c.interactive for c in n.children):
            add("unlabeled", n, "group of controls has no accessible name")
    for n in shown:
        # Content cut by the window's side edges rather than by a scroll
        # container. Vertical overflow is normal page scrolling, and a scroll
        # view without a role is invisible here, so only the x axis is checked.
        clip = None
        for anc in n.ancestors():
            if anc.bounds is not None and not anc.bounds.empty:
                clip = anc.bounds if clip is None else clip.intersect(anc.bounds)
        inner = n.bounds if clip is None else n.bounds.intersect(clip)
        if inner.x < vp.x - 1 or inner.right > vp.right + 1:
            add("cut-off", n, "extends past the window's side edge (not clipped by a container)")
        if n.interactive:
            # Full bounds: a target half-scrolled out of view is not too small.
            w, h = n.bounds.w / scale, n.bounds.h / scale
            if min(w, h) < minimum:
                add("small-target", n, f"target {w:.0f}x{h:.0f} < {minimum} (profile {profile})")
    targets = [n for n in shown if n.interactive]
    for i, a in enumerate(targets):
        anc_a = set(map(id, a.ancestors()))
        for b in targets[i + 1:]:
            if id(b) in anc_a or id(a) in set(map(id, b.ancestors())):
                continue
            overlap = a.visible.inset(RING_INSET).intersect(b.visible.inset(RING_INSET))
            if overlap.w >= 2 and overlap.h >= 2:
                add("overlap", a, f"overlaps by {overlap.w:.0f}x{overlap.h:.0f}", other=b)
    return findings


# ── Session processes ────────────────────────────────────────────────────────


def _fit_output_to_screen(env: dict) -> None:
    """Newer Xvfb builds give the screen a RandR output in a 1280x1024 mode,
    which confines the pointer to that corner: a centred window larger than it
    gets no mouse input. Switch the output to a mode covering the screen."""
    if not shutil.which("xrandr"):
        return
    query = subprocess.run(["xrandr"], env=env, capture_output=True, text=True)
    match = re.search(r"^(\S+) connected (\d+)x(\d+)", query.stdout, re.M)
    width, height = SCREEN.split("x")[:2]
    if not match or (match.group(2), match.group(3)) == (width, height):
        return
    output, mode = match.group(1), f"{width}x{height}"
    w, h = width, height
    for args in (["--newmode", mode, "0", w, w, w, w, h, h, h, h],
                 ["--addmode", output, mode],
                 ["--output", output, "--mode", mode]):
        subprocess.run(["xrandr", *args], env=env, capture_output=True)


def _require(*tools: str) -> None:
    missing = [t for t in tools if shutil.which(t) is None]
    if missing:
        raise DriverError(f"missing tools: {', '.join(missing)} (need Xvfb, xdotool, ImageMagick, dbus-daemon, gdbus, at-spi2-core)")


def _find_atspi(name: str) -> str:
    for d in ("/usr/lib", "/usr/libexec", "/usr/lib/at-spi2-core", "/usr/lib/x86_64-linux-gnu/at-spi2-core"):
        p = Path(d) / name
        if p.exists():
            return str(p)
    raise DriverError(f"{name} not found; install at-spi2-core")


def _kill_group(pid: int) -> None:
    try:
        os.killpg(pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        return
    for _ in range(20):
        try:
            os.killpg(pid, 0)
        except ProcessLookupError:
            return
        time.sleep(0.05)
    try:
        os.killpg(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def _alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    # A zombie child counts as gone.
    try:
        return Path(f"/proc/{pid}/stat").read_text().split()[2] != "Z"
    except OSError:
        return False


def _wait(predicate, timeout: float, what: str, interval: float = 0.05):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(interval)
    raise DriverError(f"timed out after {timeout:g}s waiting for {what}")


class Session:
    """One isolated app session. Persisted to target/ui-driver/<name>.json."""

    def __init__(self, name: str, info: dict):
        self.name = name
        self.info = info
        self._atspi = None
        self._saved_refs: dict | None = None

    # Lifecycle ---------------------------------------------------------------

    @staticmethod
    def path(name: str) -> Path:
        if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,31}", name):
            raise DriverError("session names are 1-32 lowercase letters, digits or hyphens")
        return STATE_DIR / f"{name}.json"

    @classmethod
    def load(cls, name: str = "default") -> "Session":
        p = cls.path(name)
        if not p.exists():
            raise DriverError(f"no session {name!r}; run `uidriver.py start` first")
        s = cls(name, json.loads(p.read_text()))
        if not _alive(s.info["pids"]["app"]):
            log = Path(s.info["home"]) / "app.log"
            tail = log.read_text(errors="replace")[-1500:] if log.exists() else ""
            raise DriverError(f"session {name!r}: the app process exited. Run `stop` then `start`.\n{tail}")
        return s

    @classmethod
    def start(cls, home: str | Path, size=(1280, 800), theme: str = "nerve-dark", scale: float = 1.0,
              name: str = "default", binary: Path = DEFAULT_BINARY, extra_args=(),
              perf: bool = False, a11y: bool = True, lab: str | None = None) -> "Session":
        """`home` is the Nerve home of a running daemon (`data/storage-N` for
        `pnpm dev --slot N`); the app connects to it over loopback. With `lab`
        (a mock's name) the mock lab runs instead: it needs no daemon, `home`
        is unused, and `extra_args` choose its size and theme."""
        if sys.platform != "linux":
            raise DriverError("the UI driver is Linux only (Xvfb + AT-SPI)")
        if theme not in THEMES:
            raise DriverError(f"unknown theme {theme!r}; use one of {', '.join(THEMES)}")
        _require("Xvfb", "xdotool", "import", "dbus-daemon", "gdbus")
        if lab:
            build_lab(lab)
        binary = LAB_BINARY if lab else Path(binary)
        if not binary.exists():
            raise DriverError(f"{binary} missing; build it with `"
                              + (PERF_BUILD if perf else "cd packages/nerve-gpui && cargo build -p nerve-desktop") + "`")
        daemon_home = f"mock {lab}" if lab else Path(home).resolve()
        if not lab and not (daemon_home / "daemon.json").exists():
            raise DriverError(f"no daemon is running for {daemon_home} (no daemon.json); start one with "
                              "`pnpm dev --slot N` and pass --slot N")
        p = cls.path(name)
        if p.exists():
            try:
                cls.load(name).stop()
            except DriverError:
                cls(name, json.loads(p.read_text())).stop()
        STATE_DIR.mkdir(parents=True, exist_ok=True)
        tmp = Path(tempfile.mkdtemp(prefix=f"nerve-gpui-qa-{name}-"))
        tmp.chmod(0o700)
        env = {k: v for k, v in os.environ.items() if k in ("PATH", "LANG", "LC_ALL", "TERM", "RUST_LOG", "RUST_BACKTRACE", "WGPU_VALIDATION")
               or k.startswith(("NERVE_GPUI_", "GPUI_FONTS_"))}
        (tmp / "asound.conf").write_text(ALSA_CONFIG)
        env.update(ALSA_CONFIG_PATH=str(tmp / "asound.conf"))
        env.update(HOME=str(tmp), XDG_CONFIG_HOME=str(tmp / "config"), XDG_CACHE_HOME=str(tmp / "cache"),
                   XDG_DATA_HOME=str(tmp / "data"), XDG_RUNTIME_DIR=str(tmp), XDG_SESSION_TYPE="x11",
                   # The client's local storage (layout, drafts, theme) lives in the Nerve home; keep each
                   # session's private unless the caller passes a file to reuse (e.g. to test a restart).
                   NERVE_GPUI_STORAGE=os.environ.get("NERVE_GPUI_STORAGE") or str(tmp / "local-storage.json"),
                   # Software Vulkan keeps Xvfb rendering independent of the host GPU when present.
                   **({"VK_DRIVER_FILES": os.environ["NERVE_GPUI_QA_VULKAN_ICD"]}
                      if os.environ.get("NERVE_GPUI_QA_VULKAN_ICD") else {}))
        perf_file = None
        if perf:
            # Outside the temporary HOME, so the trace survives `stop`.
            perf_file = STATE_DIR / "perf" / f"{name}-{time.strftime('%Y%m%d-%H%M%S')}.jsonl"
            perf_file.parent.mkdir(parents=True, exist_ok=True)
            env["NERVE_GPUI_PERF"] = str(perf_file)
        pids: dict[str, int] = {}
        # --attach: the session never starts a daemon of its own.
        args = [str(binary), "--theme", theme] if lab else [
            str(binary), "--home", str(daemon_home), "--attach", "--size", f"{size[0]}x{size[1]}", "--theme", theme]
        args += list(extra_args)
        info = {"home": str(tmp), "daemon_home": str(daemon_home), "theme": theme, "env": env, "pids": pids,
                "scale": scale, "binary": str(binary), "args": args, "a11y": a11y,
                **({"perf": {"file": str(perf_file), "offset": 0, "at": time.time()}} if perf_file else {})}
        session = cls(name, info)
        try:
            session._spawn_stack(tmp, env, pids, scale)
            session.launch()
        except BaseException:
            session.stop()
            raise
        return session

    def launch(self) -> None:
        """Start the app in this session's display, replacing a running one
        (UI state resets; the window opens at the start size)."""
        pids, home = self.info["pids"], Path(self.info["home"])
        if "app" in pids:
            _kill_group(pids.pop("app"))
            _wait(lambda: self._find_window() is None, 10, "the previous app window to close")
        log = open(home / "app.log", "ab")
        pids["app"] = subprocess.Popen(self.info["args"], env=self.env, stdout=log,
                                       stderr=log, stdin=subprocess.DEVNULL, start_new_session=True).pid

        def opened():
            if not _alive(pids["app"]):
                tail = (home / "app.log").read_text(errors="replace")[-1500:]
                raise DriverError(f"the app exited before it opened a window\n{tail}")
            return self._find_window()

        self.info["window"] = self.info["main_window"] = _wait(opened, 20, "the app window")
        self.path(self.name).write_text(json.dumps(self.info, indent=2))
        # There is no window manager, so nothing focuses the window. GPUI caps
        # an inactive window at 30 fps, which halves animation frame rates.
        self.focus_window()
        try:
            if self.a11y:
                _wait(lambda: self._atspi_app() is not None, 15, "the accessibility tree")
        except DriverError as error:
            log = home / "app.log"
            tail = log.read_text(errors="replace")[-1500:] if log.exists() else ""
            raise DriverError(f"{error}\n{tail}" if tail.strip() else str(error)) from None
        self.settle(timeout=10)

    def _spawn_stack(self, home: Path, env: dict, pids: dict, scale: float) -> None:
        def spawn(key, args, **kw):
            pids[key] = subprocess.Popen(args, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                         stderr=subprocess.DEVNULL, start_new_session=True, **kw).pid

        r, w = os.pipe()
        spawn("xvfb", ["Xvfb", "-displayfd", str(w), "-screen", "0", SCREEN, "-nolisten", "tcp",
                       "-nolisten", "unix", "-ac", "-noreset"], pass_fds=(w,))
        os.close(w)
        display = b""
        deadline = time.monotonic() + 10
        while not display.endswith(b"\n") and time.monotonic() < deadline:
            chunk = os.read(r, 16)
            if not chunk:
                break
            display += chunk
        os.close(r)
        number = display.strip().decode()
        if not number.isdigit() or number == "0":
            raise DriverError(f"Xvfb did not allocate a private display (got {number!r})")
        env["DISPLAY"] = f":{number}"
        _fit_output_to_screen(env)
        # Always pin the DPI: without Xft.dpi GPUI derives the scale from the
        # output's physical size, which the mode above does not match.
        if shutil.which("xrdb") or scale != 1.0:
            _require("xrdb")
            subprocess.run(["xrdb", "-merge"], input=f"Xft.dpi: {int(96 * scale)}\n", text=True, env=env, check=True)
        # A minimal bus config: no service activation, so no host services
        # (portals, secret stores) start inside the sandbox.
        conf = home / "session-bus.conf"
        bus = home / "bus"
        conf.write_text(
            "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN\" "
            "\"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\n"
            f"<busconfig><type>session</type><listen>unix:path={bus}</listen><auth>EXTERNAL</auth>"
            "<policy context=\"default\"><allow send_destination=\"*\" eavesdrop=\"true\"/>"
            "<allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>\n")
        spawn("dbus", ["dbus-daemon", "--nofork", f"--config-file={conf}"])
        _wait(bus.exists, 5, "the private session bus")
        env["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={bus}"
        spawn("atspi_bus", [_find_atspi("at-spi-bus-launcher"), "--launch-immediately"])

        def a11y_address():
            out = subprocess.run(["gdbus", "call", "--session", "--dest", "org.a11y.Bus", "--object-path",
                                  "/org/a11y/bus", "--method", "org.a11y.Bus.GetAddress"],
                                 env=env, capture_output=True, text=True)
            m = re.search(r"'([^']+)'", out.stdout)
            return m.group(1) if out.returncode == 0 and m else None

        env["AT_SPI_BUS_ADDRESS"] = _wait(a11y_address, 10, "the accessibility bus")
        spawn("atspi_registry", [_find_atspi("at-spi2-registryd"), "--use-gnome-session=false"])
        if not self.a11y:
            return
        # AccessKit activates when the bus reports accessibility as enabled.
        subprocess.run(["gdbus", "call", "--session", "--dest", "org.a11y.Bus", "--object-path", "/org/a11y/bus",
                        "--method", "org.freedesktop.DBus.Properties.Set", "org.a11y.Status", "IsEnabled",
                        "<true>"], env=env, capture_output=True, check=True)

    def stop(self) -> None:
        pids = self.info.get("pids", {})
        recording = self.info.get("recording")
        if recording:
            self.stop_recording()
        for key in ("app", "atspi_registry", "atspi_bus", "dbus", "xvfb"):
            if key in pids:
                _kill_group(pids[key])
        home = self.info.get("home")
        if home and Path(home).name.startswith("nerve-gpui-qa-"):
            shutil.rmtree(home, ignore_errors=True)
        try:
            self.path(self.name).unlink()
        except FileNotFoundError:
            pass

    # Low-level helpers -------------------------------------------------------

    @property
    def env(self) -> dict:
        return self.info["env"]

    def _x(self, *args: str, check=True) -> str:
        out = subprocess.run(["xdotool", *args], env=self.env, capture_output=True, text=True, timeout=10)
        if check and out.returncode != 0:
            raise DriverError(f"xdotool {' '.join(args)} failed: {out.stderr.strip()}")
        return out.stdout

    def _find_window(self):
        out = self._x("search", "--name", WINDOW_TITLE, check=False).split()
        if not out:
            return None
        wid = out[0]
        if wid not in self._x("search", "--onlyvisible", "--name", WINDOW_TITLE, check=False).split():
            # Without a window manager a window can stay unmapped; map it ourselves.
            self._x("windowmap", "--sync", wid, check=False)
        return wid

    @property
    def window(self) -> str:
        """The active window: where tree, input, shot and record go."""
        return self.info["window"]

    def windows(self) -> list[tuple[str, str]]:
        """Visible windows on the private display as (id, title); the display
        holds only the app, so every window there is one of its windows."""
        out = []
        for wid in self._x("search", "--onlyvisible", "--name", ".", check=False).split():
            title = self._x("getwindowname", wid, check=False).strip()
            if title:
                out.append((wid, title))
        return out

    def title(self, wid: str | None = None) -> str:
        return self._x("getwindowname", wid or self.window).strip()

    def use_window(self, selector: str) -> tuple[str, str]:
        """Make a window active by id, `main`, or a case-insensitive title substring."""
        found = self.windows()
        if selector == "main":
            matches = [w for w in found if w[0] == self.info.get("main_window")]
        else:
            matches = [w for w in found if w[0] == selector or selector.lower() in w[1].lower()]
        if len(matches) != 1:
            listing = "; ".join(f"{wid} {title!r}" for wid, title in found)
            raise DriverError(f"{selector!r} matched {len(matches)} window(s). Windows: {listing}")
        self.info["window"] = matches[0][0]
        self._x("windowraise", matches[0][0], check=False)
        self.focus_window()
        self._save()
        return matches[0]

    def _ensure_window(self) -> str | None:
        """Fall back to the main window when the active one closed; returns a note."""
        ids = {wid for wid, _ in self.windows()}
        if self.window in ids:
            return None
        main = self.info.get("main_window")
        if main not in ids:
            raise DriverError("no app window is open any more; run `stop` then `start`")
        self.info["window"] = main
        self.focus_window()
        self._save()
        return f"the active window closed; now on the main window {self.title()!r}"

    def geometry(self) -> tuple[int, int]:
        out = self._x("getwindowgeometry", "--shell", self.window)
        vals = dict(line.split("=", 1) for line in out.split() if "=" in line)
        return int(vals["WIDTH"]), int(vals["HEIGHT"])

    @property
    def a11y(self) -> bool:
        return self.info.get("a11y", True)

    def _atspi_mod(self):
        if self._atspi is None:
            # Atspi binds to the buses named in the environment at first use.
            for key in ("DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "AT_SPI_BUS_ADDRESS"):
                current = os.environ.get(key)
                if current is not None and current != self.env[key] and "gi.repository.Atspi" in sys.modules:
                    raise DriverError("one process can drive one session at a time")
                os.environ[key] = self.env[key]
            try:
                import gi
                gi.require_version("Atspi", "2.0")
                from gi.repository import Atspi
            except (ImportError, ValueError) as error:
                raise DriverError(f"python3-gi with Atspi 2.0 is required ({error}); "
                                  "on Ubuntu: apt install python3-gi gir1.2-atspi-2.0") from error
            try:
                from gi.repository import GLib
                # libatspi warns about AccessKit's AddAccessible signature; harmless noise.
                GLib.log_set_handler("atspi", GLib.LogLevelFlags.LEVEL_WARNING, lambda *_: None)
            except Exception:
                pass
            self._atspi = Atspi
        return self._atspi

    def _atspi_app(self):
        Atspi = self._atspi_mod()
        desktop = Atspi.get_desktop(0)
        for i in range(desktop.get_child_count()):
            app = desktop.get_child_at_index(i)
            try:
                if app is not None and app.get_process_id() == self.info["pids"]["app"]:
                    for j in range(app.get_child_count()):
                        frame = app.get_child_at_index(j)
                        if frame is not None and frame.get_child_count() > 0:
                            return app
            except Exception:  # A dying app can raise mid-read; treat as absent.
                continue
        return None

    def _raw_tree(self) -> dict:
        if not self.a11y:
            raise DriverError("this session runs with --no-a11y: it has no accessibility tree; "
                              "act on X,Y targets and check with `shot`")
        Atspi = self._atspi_mod()
        app = self._atspi_app()
        if app is None:
            raise DriverError("the app is not on the accessibility bus")
        states = {s: getattr(Atspi.StateType, s.upper()) for s in
                  ("focused", "focusable", "selected", "checked", "expanded", "enabled", "pressed")}

        def read(acc, depth=0):
            if acc is None:  # The child went away while we were reading.
                return None
            item = {"role": acc.get_role_name(), "name": acc.get_name() or ""}
            try:
                e = acc.get_extents(Atspi.CoordType.WINDOW)
                item["bounds"] = [e.x, e.y, e.width, e.height]
            except Exception:
                pass
            st = acc.get_state_set()
            item["states"] = [k for k, v in states.items() if st.contains(v)]

            if depth < 64:
                children = (read(acc.get_child_at_index(i), depth + 1) for i in range(acc.get_child_count()))
                item["children"] = [c for c in children if c is not None]
            return item

        # AccessKit names each window's root frame after the window title.
        title = self.title()
        # The tree can change under us mid-read; retry a few times.
        error = None
        for _ in range(5):
            try:
                frames = [app.get_child_at_index(i) for i in range(app.get_child_count())]
                frame = next((f for f in frames if f is not None and (f.get_name() or "") == title), None)
                if frame is None:
                    names = [f.get_name() for f in frames if f is not None]
                    raise DriverError(f"no accessibility frame for window {title!r}; frames: {names}")
                # Frames have no bounds of their own; their children are the content.
                return {"children": read(frame).get("children", [])}
            except DriverError:
                raise
            except Exception as e:  # GLib.Error from a node that disappeared.
                error = e
                time.sleep(0.05)
        raise DriverError(f"the accessibility tree kept changing while being read: {error}")

    # Observation ---------------------------------------------------------------

    def snapshot(self, save_refs: bool = False) -> Snapshot:
        """Read the tree. `save_refs` makes its refs usable by later CLI calls."""
        w, h = self.geometry()
        snap = build_tree(self._raw_tree(), Rect(0, 0, w, h), float(self.info.get("scale", 1.0)))
        if save_refs:
            self._saved_refs = {n.ref: [list(p) for p in n.path] for n in snap.nodes}
            (STATE_DIR / f"{self.name}.refs.json").write_text(json.dumps(self._saved_refs))
        return snap

    def resolve(self, target: str, nth: int = 0) -> Node:
        """A ref (`e12`), or a selector; refs are re-found by path in a fresh tree."""
        t = target.lstrip("@")
        if re.fullmatch(r"e\d+", t):
            # Refs name elements in the last saved tree; find the same path now.
            if self._saved_refs is None:
                self._load_saved_refs()
            saved = self._saved_refs.get(t)
            snap = self.snapshot()
            if saved is None:
                raise DriverError(f"unknown ref {t}; take a new `tree`")
            path = tuple(tuple(p) for p in saved)
            node = next((n for n in snap.nodes if n.path == path), None)
            if node is None:
                raise DriverError(f"stale ref {t}: that element is gone; take a new `tree`")
            return node
        matches = self.snapshot().find(target)
        if not matches:
            raise DriverError(f"no element matches {target!r}")
        if nth >= len(matches):
            raise DriverError(f"{target!r} matched {len(matches)} element(s); --nth {nth} is out of range")
        return matches[nth]

    def _load_saved_refs(self) -> None:
        refs_file = STATE_DIR / f"{self.name}.refs.json"
        self._saved_refs = json.loads(refs_file.read_text()) if refs_file.exists() else {}

    def capture_bytes(self) -> bytes:
        out = subprocess.run(["import", "-silent", "-window", self.window, "-depth", "8", "PNG32:-"],
                             env=self.env, capture_output=True, timeout=20)
        if out.returncode != 0:
            raise DriverError(f"screenshot failed: {out.stderr.decode(errors='replace').strip()}")
        return out.stdout

    def screenshot(self, path: str | Path, annotate: bool = False, snap: Snapshot | None = None) -> Path:
        path = Path(path)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(self.capture_bytes())
        if annotate:
            annotate_image(path, snap or self.snapshot())
        return path

    def settle(self, quiet: float = 0.4, timeout: float = 5.0, pixels: bool = True) -> str:
        """Wait for the tree to stop changing for `quiet` seconds, then for pixels.

        Returns "settled", "animating" (tree stable, pixels still moving, e.g. a
        spinner) or "unsettled" (the tree kept changing until `timeout`).
        """
        def stable(read, until):
            last, since = None, time.monotonic()
            while time.monotonic() < until:
                try:
                    sig = read()
                except DriverError:
                    sig = None
                now = time.monotonic()
                if sig is not None and sig == last:
                    if now - since >= quiet:
                        return True
                else:
                    last, since = sig, now
                time.sleep(0.05)
            return False

        start = time.monotonic()
        if self.a11y and not stable(lambda: self.snapshot().signature(), start + timeout):
            return "unsettled"
        if not pixels:
            return "settled"
        pixel_budget = min(1.5, max(0.5, start + timeout - time.monotonic()))
        ok = stable(lambda: hashlib.sha1(self.capture_bytes()).hexdigest(), time.monotonic() + pixel_budget)
        return "settled" if ok else "animating"

    def wait_for(self, selector: str, gone: bool = False, timeout: float = 10.0) -> Node | None:
        def check():
            found = self.snapshot().find(selector)
            return (True if not found else None) if gone else (found[0] if found else None)
        result = _wait(check, timeout, f"{selector!r} to {'disappear' if gone else 'appear'}", 0.1)
        return None if gone else result

    # Input ---------------------------------------------------------------------

    def _point(self, target: str, nth: int = 0) -> tuple[int, int]:
        m = re.fullmatch(r"(\d+),(\d+)", target)
        if m:
            return int(m.group(1)), int(m.group(2))
        node = self.resolve(target, nth)
        if node.visible is None or node.visible.empty:
            node = self.scroll_into_view(node)
        return node.visible.center()

    def scroll_into_view(self, node: Node, max_steps: int = 40) -> Node:
        scroller = next((a for a in node.ancestors() if a.role in ("scroll pane", "panel", "viewport")
                         and a.bounds and not a.bounds.empty), None)
        if scroller is None or node.bounds is None:
            raise DriverError(f"{node.ref} {node.role} {node.name!r} is not visible and has no scroll container")
        path = node.path
        for _ in range(max_steps):
            fresh = next((n for n in self.snapshot().nodes if n.path == path), None)
            if fresh is None:
                raise DriverError("element disappeared while scrolling")
            if fresh.visible is not None and not fresh.visible.empty and fresh.visible.h >= min(fresh.bounds.h, 8):
                if fresh.visible.w * fresh.visible.h >= 0.5 * fresh.bounds.w * fresh.bounds.h:
                    return fresh
            sx, sy = scroller.visible.center() if scroller.visible else scroller.bounds.center()
            button = "5" if fresh.bounds.y > scroller.bounds.y else "4"
            if fresh.bounds.right > scroller.bounds.right:
                button = "7"
            elif fresh.bounds.x < scroller.bounds.x:
                button = "6"
            self._x("mousemove", "--window", self.window, str(sx), str(sy), "click", button)
            time.sleep(0.05)
        raise DriverError(f"could not scroll {node.ref} into view")

    def move(self, target: str, nth: int = 0) -> tuple[int, int]:
        x, y = self._point(target, nth)
        self._x("windowraise", self.window, check=False)
        self._x("mousemove", "--window", self.window, str(x), str(y))
        return x, y

    def click(self, target: str, nth: int = 0, button: int = 1, count: int = 1) -> tuple[int, int]:
        x, y = self._point(target, nth)
        self._x("windowraise", self.window, check=False)
        self._x("mousemove", "--window", self.window, str(x), str(y), "click", "--repeat", str(count),
                str(button))
        return x, y

    def drag(self, source: str, target: str, steps: int = 12, hold: float = 0.0) -> tuple[tuple[int, int], tuple[int, int]]:
        """Press on `source`, move to `target` in steps (so drag thresholds and
        drag-over styles fire), release. Either end is a ref, selector or X,Y."""
        (x0, y0), (x1, y1) = self._point(source), self._point(target)
        self._x("windowraise", self.window, check=False)
        self._x("mousemove", "--window", self.window, str(x0), str(y0), "mousedown", "1")
        for i in range(1, steps + 1):
            x = x0 + (x1 - x0) * i // steps
            y = y0 + (y1 - y0) * i // steps
            self._x("mousemove", "--window", self.window, str(x), str(y))
            time.sleep(0.02)
        time.sleep(0.1 + hold)
        self._x("mouseup", "1")
        return (x0, y0), (x1, y1)

    # Performance trace ---------------------------------------------------------

    def _perf(self) -> dict:
        perf = self.info.get("perf")
        if not perf:
            raise DriverError("this session has no performance trace; restart it with `start --perf`")
        return perf

    def perf_mark(self) -> None:
        """Start a measurement window: later reports cover only what follows."""
        perf = self._perf()
        time.sleep(PERF_FLUSH)  # let work before the mark reach the file
        perf["offset"] = Path(perf["file"]).stat().st_size
        perf["at"] = time.time()
        self.path(self.name).write_text(json.dumps(self.info, indent=2))

    def perf_window(self) -> tuple[list[dict], float]:
        """Records since the last mark (or the start) and the window length."""
        perf = self._perf()
        time.sleep(PERF_FLUSH)
        records = perftrace.read(Path(perf["file"]), perf["offset"])
        return records, time.time() - perf["at"]

    def park_pointer(self) -> None:
        """Move the pointer to the screen's far corner, outside every app window,
        so nothing shows hover."""
        width, height = (int(v) for v in SCREEN.split("x")[:2])
        self._x("mousemove", str(width - 1), str(height - 1))

    def scroll(self, target: str | None, dy: int = 0, dx: int = 0) -> None:
        x, y = self._point(target) if target else (self.geometry()[0] // 2, self.geometry()[1] // 2)
        self._x("mousemove", "--window", self.window, str(x), str(y))
        for amount, neg, pos in ((dy, "4", "5"), (dx, "6", "7")):
            if amount:
                self._x("click", "--repeat", str(abs(amount)), "--delay", "16", pos if amount > 0 else neg)

    def focus_window(self) -> None:
        self._x("windowfocus", "--sync", self.window, check=False)

    def key(self, *keys: str) -> None:
        self.focus_window()
        self._x("key", "--clearmodifiers", "--delay", "40", *keys)

    def type(self, text: str) -> None:
        self.focus_window()
        self._x("type", "--clearmodifiers", "--delay", "25", "--", text)

    # Recording -----------------------------------------------------------------

    def _save(self) -> None:
        self.path(self.name).write_text(json.dumps(self.info, indent=2))

    def start_recording(self, path: str | Path, fps: int = 30) -> Path:
        """Record the window to an MP4 until `stop_recording`.

        The capture size is fixed when recording starts; a later resize to a
        larger size is cropped, so resize first or record each size separately.
        """
        _require("ffmpeg")
        if self.info.get("recording"):
            raise DriverError("already recording; run `record stop` first")
        path = Path(path).resolve()
        path.parent.mkdir(parents=True, exist_ok=True)
        log = Path(self.info["home"]) / "ffmpeg.log"
        args = ["ffmpeg", "-y", "-hide_banner", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "1",
                "-framerate", str(fps), "-window_id", str(int(self.window)), "-i", self.env["DISPLAY"],
                "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
                # Even dimensions are required by yuv420p.
                "-vf", "crop=trunc(iw/2)*2:trunc(ih/2)*2", str(path)]
        with open(log, "wb") as out:
            pid = subprocess.Popen(args, env=self.env, stdin=subprocess.DEVNULL, stdout=out, stderr=out,
                                   start_new_session=True).pid
        time.sleep(0.3)
        if not _alive(pid):
            raise DriverError(f"ffmpeg failed to start: {log.read_text(errors='replace')[-800:]}")
        self.info["recording"] = {"pid": pid, "path": str(path), "started": time.time()}
        self._save()
        return path

    def stop_recording(self) -> tuple[Path, float]:
        recording = self.info.get("recording")
        if not recording:
            raise DriverError("not recording; run `record start PATH` first")
        pid = recording["pid"]
        # SIGINT lets ffmpeg finish the file (moov atom); SIGKILL would corrupt it.
        try:
            os.kill(pid, signal.SIGINT)
        except ProcessLookupError:
            pass
        try:
            _wait(lambda: not _alive(pid), 10, "ffmpeg to finish the recording")
        except DriverError:
            _kill_group(pid)
        self.info.pop("recording", None)
        if self.path(self.name).exists():
            self._save()
        path = Path(recording["path"])
        if not path.exists() or path.stat().st_size == 0:
            raise DriverError(f"no recording was written to {path}")
        return path, time.time() - recording["started"]

    def resize(self, width: int, height: int) -> tuple[int, int]:
        """Resize to a logical size (multiplied by the session scale)."""
        scale = float(self.info.get("scale", 1.0))
        pw, ph = int(round(width * scale)), int(round(height * scale))
        self._x("windowsize", "--sync", self.window, str(pw), str(ph), check=False)
        _wait(lambda: self.geometry() == (pw, ph), 5, f"the window to become {pw}x{ph}")
        return width, height


# ── Images ───────────────────────────────────────────────────────────────────


def _pil():
    try:
        from PIL import Image, ImageDraw
    except ImportError as error:
        raise DriverError("Pillow is required for annotated images (python3-pil)") from error
    return Image, ImageDraw


def annotate_image(path: Path, snap: Snapshot, findings: list[dict] | None = None) -> None:
    Image, ImageDraw = _pil()
    img = Image.open(path).convert("RGB")
    draw = ImageDraw.Draw(img)
    flagged = {f["ref"] for f in findings or []}
    for n in snap.nodes:
        if not n.interactive or n.visible is None or n.visible.empty:
            continue
        r = n.visible
        color = (255, 64, 64) if n.ref in flagged else (0, 200, 255)
        draw.rectangle([r.x, r.y, r.right - 1, r.bottom - 1], outline=color, width=2 if n.ref in flagged else 1)
        label = n.ref
        tw = 6 * len(label) + 4
        draw.rectangle([r.x, r.y, r.x + tw, r.y + 11], fill=color)
        draw.text((r.x + 2, r.y), label, fill=(0, 0, 0))
    img.save(path)


def contact_sheet(entries: list[tuple[str, Path, int]], out: Path, cell: int = 520, columns: int = 3) -> Path:
    """A grid of screenshots, each scaled to fit a `cell` square, with captions."""
    Image, ImageDraw = _pil()
    pad, caption = 16, 20
    rows = (len(entries) + columns - 1) // columns
    sheet = Image.new("RGB", (columns * (cell + pad) + pad, rows * (cell + caption + pad) + pad), (24, 24, 28))
    draw = ImageDraw.Draw(sheet)
    for index, (label, path, count) in enumerate(entries):
        img = Image.open(path).convert("RGB")
        ratio = min(cell / img.width, cell / img.height)
        img = img.resize((max(1, int(img.width * ratio)), max(1, int(img.height * ratio))))
        x = pad + (index % columns) * (cell + pad)
        y = pad + (index // columns) * (cell + caption + pad)
        draw.text((x, y), f"{label}  ·  {count} finding(s)", fill=(230, 230, 230))
        sheet.paste(img, (x, y + caption))
    sheet.save(out)
    return out


def filmstrip(video: Path, out: Path, fps: float = 4, columns: int = 4, width: int = 480,
              crop: tuple[int, int, int, int] | None = None) -> Path:
    """A grid of frames sampled `fps` times per second, so a reader that sees
    images but not video can review motion. At most 48 frames are kept."""
    _require("ffmpeg", "ffprobe")
    out.parent.mkdir(parents=True, exist_ok=True)
    probe = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0",
                            str(video)], capture_output=True, text=True)
    try:
        duration = float(probe.stdout.strip())
    except ValueError as error:
        raise DriverError(f"cannot read {video}: {probe.stderr.strip()}") from error
    frames = max(1, min(48, int(duration * fps + 0.999)))
    columns = min(columns, frames)
    rows = (frames + columns - 1) // columns
    base = f"fps={fps},scale={width}:-2"
    if crop is not None:
        x, y, w, h = crop
        base = f"fps={fps},crop={w}:{h}:{x}:{y},scale={min(width, w * 4)}:-2"
    tile = f"tile={columns}x{rows}:padding=6:color=0x18181c"
    stamp = "drawtext=text='%{pts\\:hms}':x=6:y=6:fontcolor=white:box=1:boxcolor=black@0.6:fontsize=16"
    for vf in (f"{base},{stamp},{tile}", f"{base},{tile}"):  # drawtext needs a font backend
        result = subprocess.run(["ffmpeg", "-y", "-hide_banner", "-loglevel", "error", "-i", str(video),
                                 "-vf", vf, "-frames:v", "1", "-update", "1", str(out)],
                                capture_output=True, text=True)
        if result.returncode == 0:
            return out
    raise DriverError(f"ffmpeg could not make a filmstrip: {result.stderr.strip()[-600:]}")


def distinct_times(diffs: list[tuple[float, float]], threshold: float = 12) -> list[float]:
    """Timestamps of frames whose largest pixel change from the previous frame
    exceeds `threshold` (0-255); x264 noise on a still frame stays below it."""
    return [t for t, diff in diffs if diff > threshold]


def motion_bursts(times: list[float], gap: float = 0.1) -> list[dict]:
    """Group changed-frame timestamps into bursts split by more than `gap`
    seconds of stillness; `rate` is distinct frames per second within a burst."""
    bursts: list[list[float]] = []
    for t in times:
        if bursts and t - bursts[-1][-1] <= gap:
            bursts[-1].append(t)
        else:
            bursts.append([t])
    out = []
    for b in bursts:
        span = b[-1] - b[0]
        out.append({"start": round(b[0], 3), "frames": len(b), "ms": round(span * 1000),
                    "rate": round((len(b) - 1) / span, 1) if span > 0 else None})
    return out


def frame_rate(video: Path, crop: tuple[int, int, int, int] | None = None, threshold: float = 12) -> dict:
    """Distinct frames per second in each burst of motion of a recording."""
    _require("ffmpeg")
    vf = (f"crop={crop[2]}:{crop[3]}:{crop[0]}:{crop[1]}," if crop else "") + \
        "format=gray,tblend=all_mode=difference,signalstats,metadata=print:key=lavfi.signalstats.YMAX:file=-"
    result = subprocess.run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-i", str(video), "-vf", vf,
                             "-f", "null", "-"], capture_output=True, text=True)
    if result.returncode != 0:
        raise DriverError(f"ffmpeg could not read {video}: {result.stderr.strip()[-600:]}")
    diffs, t = [], None
    for line in result.stdout.splitlines():
        if m := re.search(r"pts_time:([0-9.]+)", line):
            t = float(m.group(1))
        elif (m := re.match(r"lavfi\.signalstats\.YMAX=([0-9.]+)", line)) and t is not None:
            diffs.append((t, float(m.group(1))))
    bursts = motion_bursts(distinct_times(diffs, threshold))
    return {"frames": len(diffs) + 1, "bursts": bursts}


def image_diff(before: Path, after: Path, out: Path | None = None, threshold: int = 0) -> dict:
    """Compare two screenshots: changed pixels, their bounding box, and
    optionally an image with the changed area marked in red."""
    Image, ImageDraw = _pil()
    from PIL import ImageChops
    a, b = Image.open(before).convert("RGB"), Image.open(after).convert("RGB")
    if a.size != b.size:
        return {"same_size": False, "before": list(a.size), "after": list(b.size)}
    delta = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > threshold else 0)
    changed = delta.histogram()[255]
    bbox = delta.getbbox()
    result = {"same_size": True, "size": list(a.size), "changed_pixels": changed,
              "changed_ratio": round(changed / (a.width * a.height), 6),
              "bounds": [bbox[0], bbox[1], bbox[2] - bbox[0], bbox[3] - bbox[1]] if bbox else None}
    if out is not None:
        marked = b.copy()
        marked.paste((255, 0, 0), mask=delta)
        if bbox:
            ImageDraw.Draw(marked).rectangle([bbox[0] - 2, bbox[1] - 2, bbox[2] + 1, bbox[3] + 1],
                                             outline=(255, 220, 0), width=2)
        marked.save(out)
        result["image"] = str(out)
    return result


# ── CLI ──────────────────────────────────────────────────────────────────────


def _size(value: str) -> tuple[int, int]:
    m = re.fullmatch(r"(\d+)x(\d+)", value)
    if not m or int(m.group(1)) < 200 or int(m.group(2)) < 200:
        raise argparse.ArgumentTypeError("use WIDTHxHEIGHT, each at least 200")
    return int(m.group(1)), int(m.group(2))


def _emit(args, value, text: str | None = None) -> None:
    if args.json or text is None:
        print(json.dumps(value, indent=2, ensure_ascii=False))
    else:
        print(text)


def sweep(s: Session, profiles: list[str], out: Path, annotate: bool = True) -> dict:
    out.mkdir(parents=True, exist_ok=True)
    scale = float(s.info.get("scale", 1.0))
    original = tuple(int(round(v / scale)) for v in s.geometry())
    s.park_pointer()
    report, sheet = {"theme": s.info.get("theme"), "scale": scale, "profiles": {}}, []
    try:
        for name in profiles:
            if name not in PROFILES:
                raise DriverError(f"unknown profile {name!r}; known: {', '.join(PROFILES)}")
            lw, lh = PROFILES[name]["size"]
            s.resize(lw, lh)
            s.park_pointer()
            settled = s.settle()
            snap = s.snapshot()
            findings = audit(snap, name)
            shot = s.screenshot(out / f"{name}.png")
            if annotate:
                ann = out / f"{name}.annotated.png"
                shutil.copy(shot, ann)
                annotate_image(ann, snap, findings)
            report["profiles"][name] = {"size": [lw, lh], "settle": settled, "findings": findings,
                                        "tree": [n.to_json() for n in snap.nodes]}
            sheet.append((f"{name} {lw}x{lh}", out / f"{name}{'.annotated' if annotate else ''}.png", len(findings)))
    finally:
        s.resize(*original)
    (out / "report.json").write_text(json.dumps(report, indent=2, ensure_ascii=False))
    contact_sheet(sheet, out / "contact.png")
    return report


def build_lab(mock: str) -> None:
    """Build the mock lab with `mock` compiled in, so a session never shows a stale one."""
    out = subprocess.run(["cargo", "build", "-q", "-p", "nerve-lab"], cwd=GPUI_ROOT, capture_output=True, text=True,
                         env={**os.environ, "NERVE_LAB_MOCK": mock})
    if out.returncode != 0:
        raise DriverError(f"building the mock {mock!r} failed:\n{out.stderr[-4000:]}")


def lab_args(args) -> list[str]:
    """The lab's own flags for `start --lab`."""
    chosen = [f for key in ("option", "state") if getattr(args, key) for f in (f"--{key}", getattr(args, key))]
    return [*chosen, "--size", args.lab_size, *(["--alone"] if args.alone else [])]


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(prog="uidriver.py", description=__doc__.split("\n\n")[0])
    ap.add_argument("--session", default="default", help="session name (default: default)")
    ap.add_argument("--json", action="store_true", help="machine-readable output")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("start", help="start an isolated session of the app")
    target = p.add_mutually_exclusive_group(required=True)
    target.add_argument("--slot", type=int, help="connect to the `pnpm dev --slot N` daemon (data/storage-N)")
    target.add_argument("--home", type=Path, help="connect to the daemon of this Nerve home")
    target.add_argument("--lab", metavar="MOCK", help="build and run the mock lab with this mock; no daemon")
    p.add_argument("--lab-size", choices=("panel", "narrow", "phone", "laptop", "desktop"), default="laptop",
                   help="with --lab: its size preset, instead of --size or --profile")
    p.add_argument("--option", help="with --lab: the mock's option id, or `all` for side by side")
    p.add_argument("--state", help="with --lab: the mock's state id")
    p.add_argument("--alone", action="store_true", help="with --lab: without the stand-in app around the mock")
    p.add_argument("--size", type=_size, help="window size in logical px (default 1280x800)")
    p.add_argument("--profile", choices=sorted(PROFILES), help="use a profile's size instead of --size")
    p.add_argument("--theme", choices=THEMES, default="nerve-dark")
    p.add_argument("--light", action="store_true", help="shorthand for --theme nerve-light")
    p.add_argument("--scale", type=float, default=1.0, help="UI scale via Xft.dpi (e.g. 2 for HiDPI)")
    p.add_argument("--binary", type=Path, help=f"app binary (default {DEFAULT_BINARY.relative_to(ROOT)}, "
                   f"or {PERF_BINARY.relative_to(ROOT)} with --perf)")
    p.add_argument("--perf", action="store_true", help="record the app's performance trace (needs the perf build)")
    p.add_argument("--no-a11y", action="store_true", help="leave accessibility off, as for most users: views are "
                   "cached, but only X,Y targets and `shot` work")
    sub.add_parser("stop", help="stop the session and delete its temporary home")
    sub.add_parser("status", help="show the session")
    sub.add_parser("windows", help="list the app's windows; * marks the active one")
    p = sub.add_parser("window", help="make a window active: `main`, an id, or part of its title")
    p.add_argument("selector")

    p = sub.add_parser("tree", help="print the accessibility tree with refs and bounds")
    p.add_argument("-i", "--interactive", action="store_true", help="interactive elements only")
    p = sub.add_parser("find", help="list elements matching a selector")
    p.add_argument("selector")

    for verb, doc in (("click", "click an element (ref, selector or X,Y)"), ("hover", "move the pointer")):
        p = sub.add_parser(verb, help=doc)
        p.add_argument("target")
        p.add_argument("--nth", type=int, default=0)
        if verb == "click":
            p.add_argument("--button", type=int, default=1)
            p.add_argument("--count", type=int, default=1)
    p = sub.add_parser("drag", help="press on SOURCE, move to TARGET, release (drag and drop, resize handles)")
    p.add_argument("source", help="ref, selector or X,Y")
    p.add_argument("target", help="ref, selector or X,Y")
    p.add_argument("--hold", type=float, default=0.0, help="seconds to keep the button down at TARGET (drag-autoscroll); take a `shot` meanwhile")
    p = sub.add_parser("scroll", help="wheel-scroll at a target (or the window centre)")
    p.add_argument("target", nargs="?")
    p.add_argument("--dy", type=int, default=0, help="wheel steps; positive scrolls down")
    p.add_argument("--dx", type=int, default=0)
    p = sub.add_parser("key", help="press keys in order, e.g. tab shift+tab Return ctrl+k")
    p.add_argument("keys", nargs="+")
    p = sub.add_parser("type", help="type text into the focused element")
    p.add_argument("text")
    p = sub.add_parser("resize", help="resize the window to a logical size, e.g. 360x780")
    p.add_argument("size", type=_size)
    p = sub.add_parser("settle", help="wait for the tree and pixels to stop changing")
    p.add_argument("--timeout", type=float, default=5.0)
    p = sub.add_parser("wait", help="wait for an element to appear (or --gone)")
    p.add_argument("selector")
    p.add_argument("--gone", action="store_true")
    p.add_argument("--timeout", type=float, default=10.0)
    p = sub.add_parser("shot", help="screenshot the window")
    p.add_argument("path", nargs="?", type=Path)
    p.add_argument("--annotate", action="store_true", help="draw refs and boxes on interactive elements")
    p = sub.add_parser("record", help="record the window to MP4: `record start PATH` ... `record stop`")
    p.add_argument("action", choices=("start", "stop"))
    p.add_argument("path", nargs="?", type=Path)
    p.add_argument("--fps", type=int, default=30)
    p.add_argument("--strip", action="store_true", help="on stop, also write a filmstrip PNG next to the video")
    p = sub.add_parser("frames", help="filmstrip PNG of a video (works without a session)")
    p.add_argument("video", type=Path)
    p.add_argument("out", nargs="?", type=Path)
    p.add_argument("--fps", type=float, default=4, help="frames sampled per second (max 48 kept)")
    p.add_argument("--crop", help="X,Y,W,H region in window pixels, enlarged in the strip")
    p.add_argument("--rate", action="store_true",
                   help="instead of a strip, print distinct frames/s in each burst of motion")
    p = sub.add_parser("diff", help="compare two PNGs (works without a session)")
    p.add_argument("before", type=Path)
    p.add_argument("after", type=Path)
    p.add_argument("--out", type=Path, help="write the after image with changes marked in red")
    p.add_argument("--threshold", type=int, default=0, help="ignore per-pixel differences up to this (0-255)")
    p = sub.add_parser("perf", help="performance trace: mark, report, idle, cpu (see SKILL.md)")
    perf_sub = p.add_subparsers(dest="perf_cmd", required=True)
    perf_sub.add_parser("mark", help="start a measurement window")
    q = perf_sub.add_parser("report", help="summarize the window since the last mark (or a --file)")
    q.add_argument("--file", type=Path, help="a trace file instead of the session (works without a session)")
    q.add_argument("--last", type=float, help="with --file: only the last N seconds")
    q.add_argument("--from", dest="from_s", type=float, help="with --file: from N seconds after app start")
    q.add_argument("--to", dest="to_s", type=float, help="with --file: up to N seconds after app start")
    q.add_argument("--timeline", type=float, metavar="SECONDS", help="one line per bucket of this many seconds")
    q.add_argument("--top", type=int, default=8, help="entries per list (default 8)")
    q = perf_sub.add_parser("idle", help="park the pointer, expect no draws for SECONDS; exit 1 if any")
    q.add_argument("seconds", nargs="?", type=float, default=3.0)
    q = perf_sub.add_parser("cpu", help="sample the app with Linux perf; top functions by self time")
    q.add_argument("seconds", nargs="?", type=float, default=10.0)
    q.add_argument("--top", type=int, default=20)
    q.add_argument("--all-threads", action="store_true", help="functions of every thread, not only the main one")
    p = sub.add_parser("audit", help="layout findings for the current size")
    p.add_argument("--profile", default="desktop", choices=sorted(PROFILES))
    p = sub.add_parser("sweep", help="resize through profiles: screenshots, audits, contact sheet")
    p.add_argument("--profiles", default=",".join(PROFILES))
    p.add_argument("--out", type=Path)

    args = ap.parse_args(argv)
    try:
        if args.cmd == "start":
            size = PROFILES[args.profile]["size"] if args.profile else args.size or (1280, 800)
            home = args.home if args.home else ROOT / "data" / f"storage-{args.slot}"
            theme = "nerve-light" if args.light else args.theme
            binary = args.binary or (PERF_BINARY if args.perf else DEFAULT_BINARY)
            s = Session.start(home, size, theme, args.scale, args.session, binary, perf=args.perf,
                              a11y=not args.no_a11y, lab=args.lab, extra_args=lab_args(args) if args.lab else ())
            w, h = s.geometry()
            _emit(args, {"session": args.session, "display": s.env["DISPLAY"], "window": s.window, "size": [w, h]},
                  f"session {args.session}: {s.info['daemon_home']} {theme} {w}x{h} on private display {s.env['DISPLAY']}"
                  + (f"\nperf trace: {s.info['perf']['file']}" if args.perf else ""))
            return 0
        if args.cmd == "stop":
            path = Session.path(args.session)
            if path.exists():
                Session(args.session, json.loads(path.read_text())).stop()
            print(f"session {args.session} stopped")
            return 0
        if args.cmd == "perf" and args.perf_cmd == "report" and args.file:
            records = perftrace.window(perftrace.read(args.file), args.last, args.from_s, args.to_s)
            if args.timeline:
                print(perftrace.timeline(records, args.timeline))
            else:
                summary = perftrace.summarize(records)
                _emit(args, summary, perftrace.format_summary(summary, args.top))
            return 0
        if args.cmd == "frames":
            out = args.out or args.video.with_suffix(".frames.png")
            crop = None
            if args.crop:
                m = re.fullmatch(r"(\d+),(\d+),(\d+),(\d+)", args.crop)
                if not m:
                    raise DriverError("--crop is X,Y,W,H")
                crop = tuple(int(v) for v in m.groups())
            if args.rate:
                result = frame_rate(args.video, crop)
                _emit(args, result, "\n".join(
                    [f"{result['frames']} frames, {len(result['bursts'])} burst(s) of motion"]
                    + [f"  {b['start']:.2f}s: {b['frames']} distinct in {b['ms']} ms"
                       + (f" = {b['rate']}/s" if b["rate"] else "") for b in result["bursts"]]))
                return 0
            print(filmstrip(args.video, out, args.fps, crop=crop))
            return 0
        if args.cmd == "diff":
            result = image_diff(args.before, args.after, args.out, args.threshold)
            _emit(args, result, None if args.json else (
                "different sizes: {before} vs {after}".format(**result) if not result["same_size"] else
                f"{result['changed_pixels']} changed pixel(s) ({result['changed_ratio']:.4%})"
                + (f" in {result['bounds']}" if result["bounds"] else "")
                + (f"\nmarked: {result['image']}" if "image" in result else "")))
            return 0 if result.get("same_size") and result["changed_pixels"] == 0 else 1
        s = Session.load(args.session)
        s._load_saved_refs()
        note = s._ensure_window()
        if note:
            print(f"note: {note}")
        before = dict(s.windows())
        if args.cmd == "windows":
            rows = [(wid, title, wid == s.window) for wid, title in s.windows()]
            _emit(args, [{"id": w, "title": t, "active": a} for w, t, a in rows],
                  "\n".join(f"{'*' if a else ' '} {w} {t!r}" for w, t, a in rows))
        elif args.cmd == "window":
            wid, title = s.use_window(args.selector)
            print(f"active window: {wid} {title!r}")
        elif args.cmd == "status":
            w, h = s.geometry()
            _emit(args, {"daemon_home": s.info["daemon_home"], "theme": s.info["theme"], "size": [w, h],
                         "display": s.env["DISPLAY"]},
                  f"{s.info['daemon_home']} {s.info['theme']} {w}x{h} display {s.env['DISPLAY']}")
        elif args.cmd == "tree":
            snap = s.snapshot(save_refs=True)
            others = [t for w, t in s.windows() if w != s.window]
            if others and not args.json:
                print(f"window {s.title()!r}; also open: {others} (switch with `window`)")
            _emit(args, {"viewport": snap.viewport.as_list(), "nodes": [n.to_json() for n in snap.nodes
                                                                        if n.interactive or not args.interactive]},
                  format_tree(snap, args.interactive))
        elif args.cmd == "find":
            found = s.snapshot(save_refs=True).find(args.selector)
            _emit(args, [n.to_json() for n in found],
                  "\n".join(f"{n.ref} {n.role} {n.name!r} {n.bounds.as_list() if n.bounds else '-'}"
                            for n in found) or "no match")
        elif args.cmd in ("click", "hover"):
            node = None if re.fullmatch(r"\d+,\d+", args.target) else s.resolve(args.target, args.nth)
            point = (s.click(args.target, args.nth, args.button, args.count) if args.cmd == "click"
                     else s.move(args.target, args.nth))
            s.settle()
            label = f"{node.ref} {node.role} {node.name!r}" if node else "point"
            _emit(args, {"point": point}, f"{args.cmd}ed {label} at {point[0]},{point[1]}")
        elif args.cmd == "drag":
            (x0, y0), (x1, y1) = s.drag(args.source, args.target, hold=args.hold)
            s.settle()
            _emit(args, {"from": [x0, y0], "to": [x1, y1]}, f"dragged {x0},{y0} -> {x1},{y1}")
        elif args.cmd == "scroll":
            s.scroll(args.target, args.dy, args.dx)
            s.settle()
            print("scrolled")
        elif args.cmd == "key":
            s.key(*args.keys)
            s.settle()
            print("pressed " + " ".join(args.keys))
        elif args.cmd == "type":
            s.type(args.text)
            s.settle()
            print(f"typed {len(args.text)} character(s)")
        elif args.cmd == "resize":
            w, h = s.resize(*args.size)
            s.settle()
            print(f"resized to {w}x{h}")
        elif args.cmd == "settle":
            state = s.settle(timeout=args.timeout)
            print(state)
            return 0 if state != "unsettled" else 1
        elif args.cmd == "wait":
            node = s.wait_for(args.selector, args.gone, args.timeout)
            print("gone" if args.gone else f"{node.ref} {node.role} {node.name!r}")
        elif args.cmd == "shot":
            path = args.path or STATE_DIR / "shots" / f"{args.session}-{time.strftime('%H%M%S')}.png"
            s.settle()
            print(s.screenshot(path, annotate=args.annotate))
        elif args.cmd == "record":
            if args.action == "start":
                path = args.path or STATE_DIR / "recordings" / f"{args.session}-{time.strftime('%H%M%S')}.mp4"
                print(f"recording to {s.start_recording(path, args.fps)}")
            else:
                path, seconds = s.stop_recording()
                print(f"recorded {seconds:.1f}s: {path}")
                if args.strip:
                    print(f"filmstrip: {filmstrip(path, path.with_suffix('.frames.png'))}")
        elif args.cmd == "perf":
            if args.perf_cmd == "mark":
                s.perf_mark()
                print("marked; act, then `perf report`")
            elif args.perf_cmd == "report":
                records, seconds = s.perf_window()
                if args.timeline:
                    print(perftrace.timeline(records, args.timeline))
                else:
                    summary = perftrace.summarize(records, seconds)
                    _emit(args, summary, perftrace.format_summary(summary, args.top))
            elif args.perf_cmd == "idle":
                s.park_pointer()
                s.settle()
                s.perf_mark()
                time.sleep(args.seconds)
                records, seconds = s.perf_window()
                summary = perftrace.summarize(records, seconds)
                idle = summary["draws"] == 0
                _emit(args, {"idle": idle, **summary},
                      f"idle: 0 draws in {seconds:.1f} s" if idle
                      else "NOT idle:\n" + perftrace.format_summary(summary))
                return 0 if idle else 1
            elif args.perf_cmd == "cpu":
                _require("perf")
                out = STATE_DIR / "perf" / f"{args.session}-{time.strftime('%H%M%S')}.perf.data"
                out.parent.mkdir(parents=True, exist_ok=True)
                print(perftrace.cpu_profile(s.info["pids"]["app"], args.seconds, out, args.top, args.all_threads))
                print(f"data: {out} (`perf report -i` it for call detail)")
        elif args.cmd == "audit":
            snap = s.snapshot()
            findings = audit(snap, args.profile)
            _emit(args, findings, "\n".join(
                f"{f['rule']:<14} {f['ref']} {f['role']} {f['name']!r}: {f['detail']}"
                + (f" ({f['other']['ref']} {f['other']['name']!r})" if "other" in f else "")
                for f in findings) or "no findings")
        elif args.cmd == "sweep":
            out = args.out or STATE_DIR / "sweeps" / time.strftime('%Y%m%d-%H%M%S')
            report = sweep(s, [p.strip() for p in args.profiles.split(",") if p.strip()], out)
            summary = "\n".join(f"{name:<9} {len(r['findings']):>3} finding(s)" + ("" if r["settle"] == "settled" else f" ({r['settle']})")
                                for name, r in report["profiles"].items())
            _emit(args, {"out": str(out), **{k: len(v["findings"]) for k, v in report["profiles"].items()}},
                  f"{summary}\ncontact sheet: {out / 'contact.png'}\nreport: {out / 'report.json'}")
        if args.cmd not in ("windows", "window", "stop") and not args.json:
            after = dict(s.windows())
            for wid in after.keys() - before.keys():
                print(f"note: window opened: {after[wid]!r}. Run `window {wid}` to target it")
            for wid in before.keys() - after.keys():
                print(f"note: window closed: {before[wid]!r}")
        return 0
    except DriverError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
