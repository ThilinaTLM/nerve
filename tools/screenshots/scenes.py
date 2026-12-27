"""What each screenshot shows, and the steps in the client that lead there."""

from __future__ import annotations

import getpass
import os
import re
import socket
import time
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from PIL import Image
from uidriver import Session

BINARY = Path(__file__).resolve().parents[2] / "target/debug/nerve-gpui"
# Logical size and scale of the published images.
FORMATS = {"desktop": ((1440, 900), 2), "mobile": ((390, 844), 3)}

RATE_LIMITING = "list item:Add rate limiting"


class Client:
    """The client on the demo server, started anew for each scene."""

    def __init__(self, home: Path, scene: Scene, theme: str):
        self.home, self.theme = home, theme
        self.name = f"{scene.path.replace('/', '-')}-{theme.split('-')[1]}"
        self.size, self.scale = FORMATS[scene.path.split("/")[0]]

    def __enter__(self) -> Client:
        self.session = Session.start(self.home, size=self.size, theme=self.theme, scale=self.scale,
                                     name=self.name, binary=BINARY)
        return self

    def __exit__(self, *_) -> None:
        self.session.stop()

    def click(self, target: str, **options) -> None:
        """Waits for the target, so that a scene needs no pauses."""
        if not re.fullmatch(r"\d+,\d+", target):
            self.session.wait_for(target, timeout=15)
        self.session.click(target, **options)
        self.session.settle()

    def drag(self, source: str, target: str) -> None:
        self.session.drag(source, target)
        self.session.settle()

    def wait(self, target: str, **options):
        return self.session.wait_for(target, timeout=20, **options)

    def type(self, text: str) -> None:
        self.session.type(text)
        self.session.settle()

    def key(self, *keys: str) -> None:
        self.session.key(*keys)
        self.session.settle()

    def words(self) -> list[str]:
        """All text the accessibility tree has for the window."""
        return [node.name for node in self.session.snapshot().nodes if node.name]

    def finish(self, path: Path) -> None:
        # A tooltip closes only when the pointer moves on inside the window.
        self.session.move(f"{self.size[0] * self.scale // 2},4")
        self.session.park_pointer()
        time.sleep(0.5)
        self.session.settle(timeout=10)
        self.session.screenshot(path)
        expected = tuple(side * self.scale for side in self.size)
        if Image.open(path).size != expected:
            raise RuntimeError(f"the image is {Image.open(path).size}, not {expected}")


@dataclass
class Scene:
    path: str
    drive: Callable[[Client], None]
    # Variables of the client, for what it does differently elsewhere.
    env: dict[str, str]

    @property
    def name(self) -> str:
        return self.path.split("/")[1]


SCENES: list[Scene] = []


def scene(path: str, env: dict[str, str] | None = None):
    """Registers a scene; the path is that of the image below `website/src/assets/screenshots`."""
    def register(drive: Callable[[Client], None]):
        SCENES.append(Scene(path, drive, env or {}))
        return drive
    return register


# ── Private data ─────────────────────────────────────────────────────────────

PRIVATE = {
    "a home folder": re.compile(r"/(home|Users)/\w+"),
    "a key or token": re.compile(r"\b(sk-|gh[pousr]_|nt_)\w{8,}"),
    "an email address": re.compile(r"[\w.+-]+@(?!aurora\.example)[\w-]+\.[\w.]{2,}"),
    "a private address": re.compile(r"\b(192\.168|10\.\d+|172\.(1[6-9]|2\d|3[01]))\.\d+\.\d+\b"),
    "this computer's user or name": re.compile(
        rf"\b({re.escape(getpass.getuser())}|{re.escape(socket.gethostname())})\b", re.IGNORECASE),
}


def private(words: list[str]) -> list[str]:
    """What must not be published. A second check only: it sees the names of
    controls, not every text of the image."""
    return [f"shows {what}: {word!r}" for word in words for what, pattern in PRIVATE.items() if pattern.search(word)]


def take(path: str, home: Path, theme: str, image: Path) -> list[str]:
    """Captures one scene, in a process of its own; returns what is wrong with it."""
    found = next(scene for scene in SCENES if scene.path == path)
    image.parent.mkdir(parents=True, exist_ok=True)
    os.environ.update(found.env)
    try:
        with Client(home, found, theme) as client:
            try:
                found.drive(client)
            finally:
                # Also after a failure, to see where the scene got stuck.
                client.finish(image)
            return private(client.words())
    except Exception as error:  # noqa: BLE001
        return [f"{type(error).__name__}: {str(error).splitlines()[0]}"]


# ── Desktop ──────────────────────────────────────────────────────────────────


@scene("desktop/conversation")
def conversation(client: Client) -> None:
    client.click(RATE_LIMITING)
    client.click("button:Agents:")
    client.wait("list=Agents")


@scene("desktop/async-bash")
def async_bash(client: Client) -> None:
    client.click(RATE_LIMITING)
    client.click("button:Commands:")
    client.wait("list=Commands")


@scene("desktop/ask-user")
def ask_user(client: Client) -> None:
    client.click("list item:Choose the booking")
    client.wait(":Staging first")


@scene("desktop/quick-script")
def quick_script(client: Client) -> None:
    client.click("list item:Draft the Aurora")
    client.click("button:Show quick_script")


@scene("desktop/quote")
def quote(client: Client) -> None:
    client.click("list item:Compare limiter")
    client.wait("log=Transcript")
    # Text has no node of its own: the second item of the numbered list.
    client.drag("660,498", "1800,498")
    client.click("1000,498", button=3)
    client.wait("menu item=Quote selection")


@scene("desktop/history")
def history(client: Client) -> None:
    client.click("list item:Investigate flaky")
    client.click("button=History")
    client.wait("panel=Conversation graph")


@scene("desktop/git")
def git(client: Client) -> None:
    client.click(RATE_LIMITING)
    client.click("button=Changes")
    client.wait("tree item=bookings.ts")


@scene("desktop/pull-request")
def pull_request(client: Client) -> None:
    client.click("page tab=Pull Requests")
    client.click("list item~^#42 ")
    client.wait("list item=Up to date with main")


@scene("desktop/files")
def files(client: Client) -> None:
    client.click(RATE_LIMITING)
    client.click("page tab=Search")
    client.click("entry=Search in files")
    client.type("rateLimit")
    # Matches have no nodes: the function in the main checkout, the third file.
    client.click("295,635")
    client.wait("page tab=rate-limit.ts")
    # The worktree with a pull request; the rows of the tree have no names.
    client.click("2400,464")
    client.click("button=Changes")


@scene("desktop/launches")
def launches(client: Client) -> None:
    client.click(RATE_LIMITING)
    client.click("page tab=Launches")
    client.click("tree item=api: tests")
    client.wait("button=Restart launch")


@scene("desktop/notifications")
def notifications(client: Client) -> None:
    client.click(RATE_LIMITING)
    client.click("button:show the list")
    client.click("button=All notifications")


@scene("desktop/projects")
def projects(client: Client) -> None:
    client.click(RATE_LIMITING)
    client.click("button=Switch project")
    client.wait("menu=Projects")


# On its own computer the client opens the system's dialog, which is not ours to show.
@scene("desktop/folder-browser", env={"NERVE_GPUI_FORCE_REMOTE": "1"})
def folder_browser(client: Client) -> None:
    client.click("button=Switch project")
    client.click("button=Open folder")
    client.wait("list item=archive")


@scene("desktop/extensions")
def extensions(client: Client) -> None:
    client.click("button=Settings")
    client.click("button=Extensions")
    client.wait("button=Open Atlassian")


@scene("desktop/themes")
def themes(client: Client) -> None:
    client.click("button=Settings")
    client.click("button=Appearance")
    client.wait("radio button=Indigo")


# ── Phone ────────────────────────────────────────────────────────────────────


@scene("mobile/conversation")
def phone_conversation(client: Client) -> None:
    client.click("button:Add rate limiting")


@scene("mobile/composer-sheet")
def phone_composer(client: Client) -> None:
    client.click("button:Add rate limiting")
    # The toolbar appears with the focus.
    client.click("entry:Ask the local")
    client.click("button=Conversation settings")
    client.wait("menu=Conversation settings")


@scene("mobile/right-sheet")
def phone_changes(client: Client) -> None:
    client.click("page tab=Projects")
    client.click("button=aurora")
    client.click("button:files changed")
    client.wait("button:bookings.ts, Modified")
