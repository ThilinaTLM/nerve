"""A Nerve server on the demo home, and the conversations in it."""

from __future__ import annotations

import base64
import json
import os
import shutil
import socket
import sqlite3
import struct
import subprocess
import time
import urllib.request
from datetime import datetime, timedelta, timezone
from pathlib import Path

from conversations import CONVERSATIONS, Conversation
from internet import ATLASSIAN, Internet
from projects import PROJECTS

ROOT = Path(__file__).resolve().parents[2]
MODEL = {"provider": "anthropic", "modelId": "claude-opus-5-5"}


class DemoError(RuntimeError):
    pass


def free_port() -> int:
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def stamp(moment: datetime) -> str:
    return moment.strftime("%Y-%m-%dT%H:%M:%S.") + f"{moment.microsecond // 1000:03d}Z"


class Socket:
    """As much WebSocket and Protocol v1 as one request needs."""

    def __init__(self, port: int, channel: str, token: str):
        self.sock = socket.create_connection(("127.0.0.1", port), timeout=60)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall((f"GET /ws/{channel} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\n"
                           f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
                           f"Authorization: Bearer {token}\r\n\r\n").encode())
        self.file = self.sock.makefile("rb")
        status = self.file.readline()
        if b" 101 " not in status:
            raise DemoError(f"/ws/{channel}: {status!r}")
        while self.file.readline().strip():
            pass

    def frame(self, opcode: int, data: bytes) -> None:
        mask = os.urandom(4)
        size = len(data)
        head = bytes([0x80 | opcode]) + (
            bytes([0x80 | size]) if size < 126 else
            b"\xfe" + struct.pack(">H", size) if size < 65536 else b"\xff" + struct.pack(">Q", size))
        self.sock.sendall(head + mask + bytes(byte ^ mask[i % 4] for i, byte in enumerate(data)))

    def send(self, kind: str, target: dict, data: dict) -> str:
        message = f"msg_demo_{time.time_ns()}"
        self.frame(1, json.dumps({
            "protocol": "nerve", "version": 1, "id": message, "kind": kind, "ts": stamp(datetime.now(timezone.utc)),
            "source": {"role": "ui", "id": "demo", "instanceId": "demo_1", "name": "demo"},
            "target": target, "data": data}).encode())
        return message

    def receive(self) -> dict:
        text = b""
        while True:
            first, second = self.file.read(2)
            size = second & 0x7F
            if size == 126:
                size = struct.unpack(">H", self.file.read(2))[0]
            elif size == 127:
                size = struct.unpack(">Q", self.file.read(8))[0]
            data = self.file.read(size)
            opcode = first & 0x0F
            if opcode == 8:
                raise DemoError(f"the server closed the connection: {data!r}")
            if opcode == 9:
                self.frame(10, data)
            elif opcode in (0, 1):
                text += data
                if first & 0x80:
                    return json.loads(text)

    def request(self, method: str, params: dict) -> dict | None:
        """The reply, or `None` when this channel does not offer the method."""
        required = ["encoding.json", "event.notify", "stream.subscription.v1"]
        self.send("hello", {"role": "workbench_server"}, {
            "requestedVersion": 1, "capabilities": [*required, f"operation.{method}"],
            "requiredCapabilities": required, "encodings": ["json"]})
        while (message := self.receive())["kind"] not in ("welcome", "error"):
            pass
        welcome = message["data"]
        if message["kind"] == "error":
            raise DemoError(f"handshake: {welcome}")
        if f"operation.{method}" not in welcome["capabilities"]:
            return None
        peer = welcome["acceptingPeer"]
        self.send("ready", peer, {"sessionId": welcome["sessionId"]})
        asked = self.send("request", peer, {"method": method, "timeoutMs": 60_000, "params": params})
        while (message := self.receive()).get("replyTo", message.get("correlationId")) != asked:
            pass
        return message["data"]


class Server:
    def __init__(self, base: Path, internet: Internet):
        self.home = base / "home"
        self.user = base / "user"
        self.workspace = base / "workspace"
        self.logs = base / "server.log"
        self.internet = internet
        self.port = free_port()
        self.process: subprocess.Popen | None = None

    def start(self) -> None:
        (self.user / ".config").mkdir(parents=True, exist_ok=True)
        bin_folder = self.user / "bin"
        bin_folder.mkdir(exist_ok=True)
        gh = bin_folder / "gh"
        gh.write_text("#!/bin/sh\necho demo-token\n")
        gh.chmod(0o755)
        # Nothing of the developer's: not their home, Git settings, keys or Nerve variables.
        env = {name: os.environ[name] for name in ("PATH", "LANG", "TZ", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS")
               if name in os.environ}
        env.update(
            self.internet.environment(), HOME=str(self.user), PATH=f"{bin_folder}:{env['PATH']}",
            XDG_CONFIG_HOME=str(self.user / ".config"), NERVE_HOME=str(self.home), NERVE_HOST="127.0.0.1",
            NERVE_PORT=str(self.port), NERVE_MOBILE_HTTPS="0", NERVE_ALLOW_REMOTE="0",
            NERVE_ASSETS_DIR=str(ROOT / "target/assets"), NERVE_SHUTDOWN_ON_STDIN_CLOSE="1")
        with self.logs.open("ab") as log:
            self.process = subprocess.Popen([str(ROOT / "target/debug/nerve-server")], cwd=self.user, env=env,
                                            stdin=subprocess.PIPE, stdout=log, stderr=log)
        deadline = time.monotonic() + 60
        while not (self.home / "daemon.json").exists() or not self.healthy():
            if self.process.poll() is not None or time.monotonic() > deadline:
                raise DemoError(f"the server did not start; see {self.logs}")
            time.sleep(0.1)

    def http(self, method: str, path: str, body: dict | None = None) -> dict:
        token = (self.home / "secrets/daemon-token").read_text().strip()
        request = urllib.request.Request(
            f"http://127.0.0.1:{self.port}{path}", method=method, data=json.dumps(body).encode() if body else None,
            headers={"authorization": f"Bearer {token}", "content-type": "application/json"})
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        with opener.open(request, timeout=30) as reply:
            return json.loads(reply.read() or b"{}")

    def healthy(self) -> bool:
        try:
            return "ready" in json.dumps(self.http("GET", "/api/health"))
        except OSError:
            return False

    def stop(self) -> None:
        if self.process and self.process.poll() is None:
            self.process.stdin.close()
            try:
                self.process.wait(20)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()
        self.process = None

    def call(self, method: str, **params):
        token = (self.home / "secrets/daemon-token").read_text().strip()
        for channel in ("conversations", "workbench"):
            connection = Socket(self.port, channel, token)
            try:
                reply = connection.request(method, params)
            finally:
                connection.sock.close()
            if reply is not None:
                if reply.get("ok") is not True:
                    raise DemoError(f"{method}: {json.dumps(reply)[:800]}")
                return reply.get("result")
        raise DemoError(f"the server offers no operation {method}")

    # Settings ------------------------------------------------------------------

    def configure(self) -> dict[str, str]:
        """Model, projects and the Atlassian account. Returns the project IDs."""
        self.http("PUT", "/api/provider-keys", {"provider": "anthropic", "apiKey": "sk-ant-demo"})
        scope = {"scope": "user"}
        self.prefer(scope, {"model": MODEL, "reasoningLevel": "medium", "tools": {"subagents": {"enabled": True}}})

        key = self.http("GET", "/api/auth/credential-key")
        account = self.call(
            "accounts.save", kind="atlassian", name="Aurora Atlassian", secrets={"secret": seal(key, "demo-token")},
            fields={"siteUrl": f"https://{ATLASSIAN}", "email": "demo@aurora.example", "defaultProjectKey": "AUR",
                    "defaultSpaceKey": "REL"})
        account = account.get("account", account)
        current = self.call("extensions.get", target=scope)["file"]
        self.call("extensions.save", target=scope, id="atlassian",
                  expected={"revision": current["revision"], "digest": current["digest"]},
                  entry={"enabled": True, "settings": {"account": account["id"], "jira": True, "confluence": True}})

        ids = {}
        # The newest project is the one a client opens.
        for project in reversed(PROJECTS):
            ids[project.id] = f"proj_{project.id}"
            self.call("project.create", id=ids[project.id], name=project.name,
                      directory=str(self.workspace / project.id))
            time.sleep(0.01)
        for title, text in [
            ("Festival on-sale ideas", "Waiting-room page for the first minute?\nBurst allowance per event.\n"),
            ("Rollout checklist", "- [ ] Enable the limiter on staging\n- [ ] Watch rejected POST /bookings\n"),
        ]:
            self.call("scratchNote.create", projectId=ids["aurora"], title=title, content=text)
        return ids

    def prefer(self, scope: dict, changes: dict) -> None:
        source = self.call("agentConfiguration.get", scope=scope)["source"]
        self.call("agentConfiguration.save", scope=scope, expectedRevision=source["revision"],
                  expectedDigest=source["digest"], changes=changes, resets=[])

    # Conversations -------------------------------------------------------------

    def converse(self, number: int, demo: Conversation, project: str) -> str:
        conversation = f"conv_demo{number:02d}"
        # Without questions about permission; the scenes show the rules of `demo`.
        self.call("conversation.create", id=conversation, projectId=project, title=demo.title, config={},
                  agentProfile=self.profile(demo.profile, project), overrides={"permissionRuleSetId": "autonomous"})
        ends: list[str] = []
        for index, turn in enumerate(demo.turns):
            if turn.after is not None:
                self.call("conversation.selectHead", conversationId=conversation, eventId=ends[turn.after])
            self.call("input.submit", conversationId=conversation, inputId=f"input_demo{number:02d}_{index}",
                      text=turn.prompt, source="user")
            if turn.answers[-1].hangs:
                time.sleep(3)
                break
            ends.append(self.rest(conversation))
        if demo.rules != "autonomous":
            self.prefer({"scope": "conversation", "conversationId": conversation}, {"permissionRuleSetId": demo.rules})
        if demo.pinned or demo.completed:
            patch = {name: True for name in ("pinned", "completed") if getattr(demo, name)}
            self.call("conversation.update", conversationId=conversation, patch=patch)
        return conversation

    def profile(self, name: str, project: str) -> dict:
        found = self.call("agentProfiles.read", name=name, scope={"scope": "user"})
        return {"name": name, "digest": found["profile"]["digest"]}

    def rest(self, conversation: str) -> str:
        """Waits until the conversation and its sub-agents rest; returns its newest event."""
        deadline, resting = time.monotonic() + 90, 0
        while resting < 5:
            if time.monotonic() > deadline:
                raise DemoError(f"{conversation} does not come to rest")
            time.sleep(0.2)
            now = self.call("conversation.getSnapshot", conversationId=conversation)
            busy = [now["conversation"], *now.get("children", []), *now.get("asyncBash", [])]
            idle = not now.get("queue") and all(item["status"] != "running" for item in busy)
            resting = resting + 1 if idle else 0
        return now["conversation"]["headEventId"]

    # Time ----------------------------------------------------------------------

    def backdate(self) -> None:
        """Moves the conversations, all just made, to the ages the scenes show.
        The server has to be stopped."""
        now = datetime.now(timezone.utc)
        with sqlite3.connect(self.home / "data/nerve.sqlite") as db:
            for number, demo in enumerate(CONVERSATIONS):
                conversation = f"conv_demo{number:02d}"
                family = [row[0] for row in db.execute(
                    "SELECT id FROM conversation WHERE id = ?1 OR parent_conversation_id = ?1", (conversation,))]
                start = now - timedelta(hours=demo.hours, minutes=1)
                marks = ",".join("?" * len(family))
                # The order of the events stays; each step takes a plausible 20 seconds.
                times = sorted({row[0] for row in db.execute(
                    f"SELECT created_at FROM conversation_event WHERE conversation_id IN ({marks})", family)})
                moved = {old: stamp(start + timedelta(seconds=20 * step)) for step, old in enumerate(times)}

                def place(old: str | None) -> str | None:
                    if old is None:
                        return None
                    earlier = [time for time in times if time <= old]
                    return moved[earlier[-1]] if earlier else stamp(start)

                # A tool call keeps the time it took.
                for event, ended, began in db.execute(
                        "SELECT id, created_at, json_extract(payload, '$.startedAt') FROM conversation_event "
                        f"WHERE json_extract(payload, '$.startedAt') IS NOT NULL AND conversation_id IN ({marks})",
                        family).fetchall():
                    took = datetime.fromisoformat(ended) - datetime.fromisoformat(began)
                    started = stamp(datetime.fromisoformat(moved[ended]) - took)
                    db.execute("UPDATE conversation_event SET payload = json_set(payload, '$.startedAt', ?) WHERE id = ?",
                               (started, event))
                db.create_function("place", 1, place)
                for table, key, columns in [
                    ("conversation_event", "conversation_id", ["created_at"]),
                    ("tool_call", "conversation_id", ["updated_at"]),
                    ("async_bash", "conversation_id", ["started_at", "finished_at"]),
                    ("asset", "conversation_id", ["created_at"]),
                    ("conversation", "id", ["created_at", "updated_at", "last_user_message_at", "pinned_at",
                                            "completed_at", "status_cleared_at"]),
                ]:
                    changes = ", ".join(f"{column} = place({column})" for column in columns)
                    db.execute(f"UPDATE {table} SET {changes} WHERE {key} IN ({marks})", family)
                first = db.execute("SELECT id FROM conversation_event WHERE conversation_id = ? ORDER BY sequence LIMIT 1",
                                   (conversation,)).fetchone()
                for kind, item, relation in demo.references:
                    db.execute("INSERT OR REPLACE INTO conversation_reference VALUES (?, 'github', ?, ?, ?, ?, ?)", (
                        conversation, f"github.com/aurora-demo/aurora-api#{item}", kind, relation, first[0],
                        stamp(start)))
        shutil.rmtree(self.home / "cache", ignore_errors=True)


SEAL = """
import base64, json, os, sys
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
key, secret = json.load(sys.stdin)
raw = key["publicKey"]
public = serialization.load_pem_public_key(raw.encode()) if "BEGIN" in raw \\
    else serialization.load_der_public_key(base64.b64decode(raw))
content, iv = AESGCM.generate_key(256), os.urandom(12)
text = lambda data: base64.b64encode(data).decode()
wrap = padding.OAEP(padding.MGF1(hashes.SHA256()), hashes.SHA256(), None)
print(json.dumps({"keyId": key["keyId"], "encryptedKey": text(public.encrypt(content, wrap)), "iv": text(iv),
                  "ciphertext": text(AESGCM(content).encrypt(iv, secret.encode(), None))}))
"""


def seal(key: dict, secret: str) -> dict:
    """Encrypts a secret as the clients do. Python has no AES of its own, hence uv."""
    done = subprocess.run(["uv", "run", "--quiet", "--no-project", "--with", "cryptography==46.0.3", "python", "-c", SEAL],
                          input=json.dumps([key, secret]), capture_output=True, text=True, check=False)
    if done.returncode != 0:
        raise DemoError(f"could not encrypt the demo secret: {done.stderr[-600:]}")
    return json.loads(done.stdout)
