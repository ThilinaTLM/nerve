"""Renders the picture at the top of the root README.md.

    python3 tools/readme-art/render.py --ba /path/to/baku/bin/ba

It puts three product screenshots on 3D windows and a phone (`scene.js`), once
for each GitHub theme, into website/src/assets/readme. Run it again after
`python3 tools/screenshots` has changed one of them. Needs Baku (headless
Blender) and ffmpeg.
"""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ASSETS = HERE.parents[1] / "website/src/assets"
SHOTS = {
    "front": "desktop/conversation",
    "back": "desktop/pull-request",
    "phone": "mobile/conversation",
}
THEMES = {
    "dark": {"world": 0.3, "emit": 0.85, "key": 900, "frame": "#a39480"},
    "light": {"world": 0.4, "emit": 0.7, "key": 520, "frame": "#cfc7b8"},
}
# The empty margin of the 2400x1350 render.
CROP = "crop=2208:1260:36:54"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ba", default="ba", help="the Baku command")
    ba = parser.parse_args().ba
    out = ASSETS / "readme"
    out.mkdir(exist_ok=True)

    for theme, look in THEMES.items():
        session = f"nerve-readme-{theme}"

        def run(*args: str) -> None:
            done = subprocess.run([ba, "--session", session, *args], capture_output=True, text=True)
            if done.returncode:
                raise SystemExit(done.stdout + done.stderr)

        with tempfile.TemporaryDirectory(prefix="nerve-readme-") as folder:
            work = Path(folder)
            settings = dict(look)
            for name, shot in SHOTS.items():
                image = work / f"{name}.png"
                source = ASSETS / f"screenshots/{shot}-{theme}.webp"
                subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", source, image], check=True)
                settings[name] = str(image)
            (work / "scene.js").write_text((HERE / "scene.js").read_text())
            (work / "theme.js").write_text(f"export const settings = () => ({json.dumps(settings)});\n")
            still = work / "still.png"
            try:
                run("session.reset")
                run("script", str(work / "scene.js"), "--root", folder, "--module_paths", folder)
                run("render.frame", "--path", str(still))
            finally:
                subprocess.run([ba, "--session", session, "session.shutdown"], capture_output=True)
            target = out / f"overview-{theme}.webp"
            subprocess.run(
                ["ffmpeg", "-v", "error", "-y", "-i", still, "-vf", CROP, "-c:v", "libwebp", "-quality", "90", target],
                check=True,
            )
            print(target)


if __name__ == "__main__":
    main()
