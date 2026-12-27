"""Takes the product screenshots of the website and the README from the native client.

    python3 tools/screenshots                 every scene, in both themes
    python3 tools/screenshots git files       only these scenes
    python3 tools/screenshots --draft git     leaves website/ alone; look at target/screenshots
    python3 tools/screenshots --serve         only the demo server, to work out a new scene

Read README.md beside this file before you add or change a scene.
"""

from __future__ import annotations

import argparse
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ProcessPoolExecutor, as_completed
from multiprocessing import get_context
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / ".nerve/skills/nerve-qa/scripts"))

from PIL import Image  # noqa: E402

import projects  # noqa: E402
from conversations import CONVERSATIONS  # noqa: E402
from internet import Internet  # noqa: E402
from scenes import SCENES, take  # noqa: E402
from server import DemoError, Server  # noqa: E402

THEMES = {"light": "nerve-light", "dark": "nerve-dark"}
CAPTURES = ROOT / "target/screenshots"
PUBLISHED = ROOT / "website/src/assets/screenshots"
# Shown in the status bar and the folder browser, so it has a presentable name.
BASE = Path(tempfile.gettempdir()) / "nerve-demo"
# Clients that run at the same time.
WORKERS = 4


def set_afternoon() -> None:
    """Picks the time zone in which it is about 17:00, so that what the demo did
    in the last hours is always listed under "Today"."""
    east = 17 - time.gmtime().tm_hour
    if east > 12:
        east -= 24
    # POSIX counts the hours west of Greenwich.
    os.environ["TZ"] = f"Etc/GMT{-east:+d}"
    time.tzset()


def build() -> None:
    subprocess.run(["cargo", "xtask", "js", "build"], cwd=ROOT, check=True)
    subprocess.run(["cargo", "build", "-p", "nerve-server", "-p", "nerve-desktop"], cwd=ROOT, check=True)


def prepare(internet: Internet) -> Server:
    """The running server on a new demo home."""
    server = Server(BASE, internet)
    projects.create_workspace(server.workspace)
    server.start()
    try:
        ids = server.configure()
        for number, conversation in enumerate(CONVERSATIONS):
            print(f"conversation {number + 1}/{len(CONVERSATIONS)}: {conversation.title}", flush=True)
            server.converse(number, conversation, ids[conversation.project])
    finally:
        server.stop()
    # A start marks the conversation that was cut off as interrupted.
    server.start()
    server.stop()
    server.backdate()
    projects.set_changes(server.workspace)
    server.start()
    # The run that the scene `launches` shows.
    tests = next(index for index, launch in enumerate(projects.LAUNCHES) if launch[0] == "api: tests")
    server.call("launch.startDefinition", projectId=ids["aurora"], definitionId=f"launchdef_demo{tests}")
    return server


def capture(server: Server, names: list[str], themes: list[str]) -> list[Path]:
    """One PNG for each scene and theme. A scene that fails does not stop the others."""
    shutil.rmtree(CAPTURES, ignore_errors=True)
    wanted = [scene.path for scene in SCENES if not names or {scene.name, scene.path} & set(names)]
    # The driver allows one session per process.
    workers = ProcessPoolExecutor(WORKERS, mp_context=get_context("spawn"), max_tasks_per_child=1)
    with workers:
        jobs = {
            workers.submit(take, path, server.home, THEMES[theme], CAPTURES / f"{path}-{theme}.png"):
            CAPTURES / f"{path}-{theme}.png" for path in wanted for theme in themes}
        failed = []
        for job in as_completed(jobs):
            problems = job.result()
            print(f"{jobs[job].relative_to(CAPTURES)}: {'; '.join(problems) or 'ok'}", flush=True)
            if problems:
                failed.append(jobs[job].stem)
    if failed:
        raise DemoError(f"nothing was published, because these scenes failed: {', '.join(sorted(failed))}")
    return sorted(jobs.values())


def publish(paths: list[Path]) -> None:
    for path in paths:
        target = (PUBLISHED / path.relative_to(CAPTURES)).with_suffix(".webp")
        target.parent.mkdir(parents=True, exist_ok=True)
        Image.open(path).convert("RGB").save(target, quality=86, method=6)
        print(f"wrote {target.relative_to(ROOT)}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scenes", nargs="*", help="names such as `git` or `mobile/conversation`; default: all")
    parser.add_argument("--theme", choices=THEMES, help="only this theme (implies --draft)")
    parser.add_argument("--draft", action="store_true", help="capture to target/screenshots and publish nothing")
    parser.add_argument("--serve", action="store_true", help="run the demo server until Ctrl-C")
    parser.add_argument("--no-build", action="store_true", help="use the binaries in target/debug as they are")
    args = parser.parse_args()
    known = {name for scene in SCENES for name in (scene.name, scene.path)}
    if unknown := set(args.scenes) - known:
        parser.error(f"no scene {', '.join(sorted(unknown))}; there are {', '.join(s.path for s in SCENES)}")

    # Ends like Ctrl-C, so that the server stops too.
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    if not args.no_build:
        build()
    set_afternoon()
    shutil.rmtree(BASE, ignore_errors=True)
    BASE.mkdir(mode=0o700)
    internet, server = Internet(BASE / "tls"), None
    try:
        server = prepare(internet)
        if args.serve:
            print(f"demo ready: uidriver.py start --home {server.home}", flush=True)
            while True:
                time.sleep(3600)
        paths = capture(server, args.scenes, [args.theme] if args.theme else list(THEMES))
        if not args.draft and not args.theme:
            publish(paths)
        print("Look at every image before you commit it.")
        return 0
    except KeyboardInterrupt:
        return 0
    except DemoError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    finally:
        if server:
            server.stop()
        internet.stop()


if __name__ == "__main__":
    sys.exit(main())
