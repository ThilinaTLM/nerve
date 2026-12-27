"""Fetches one file tree from npm: the generators read fonts and icons from there."""

from __future__ import annotations

import base64
import hashlib
import io
import tarfile
import tempfile
import urllib.request
from pathlib import Path


def fetch(name: str, version: str, sha512: str) -> Path:
    """The unpacked package `name@version`. `sha512` is npm's `dist.integrity`."""
    url = f"https://registry.npmjs.org/{name}/-/{name.split('/')[-1]}-{version}.tgz"
    with urllib.request.urlopen(url) as response:
        data = response.read()
    found = base64.b64encode(hashlib.sha512(data).digest()).decode()
    if found != sha512:
        raise SystemExit(f"{name}@{version} has the hash sha512-{found}")
    target = Path(tempfile.mkdtemp(prefix="nerve-npm-"))
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        archive.extractall(target, filter="data")
    return target / "package"
