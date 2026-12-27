"""The internet of the demo: an HTTPS proxy that plays every host itself.

The server reaches the outside only through `HTTPS_PROXY`, so it runs unchanged and
nothing leaves the machine. Anthropic answers from `conversations.py`; GitHub,
Atlassian and the status page have a few invented records. Any other host gets 404.
"""

from __future__ import annotations

import json
import re
import ssl
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

from conversations import answer_to

ATLASSIAN = "aurora-demo.atlassian.net"
STATUS_PAGE = "status.aurora.example"
HOSTS = ["api.anthropic.com", "api.github.com", ATLASSIAN, STATUS_PAGE]
VIEWER = "aurora-demo"
REPOSITORY = "aurora-demo/aurora-api"
STARTED = time.time()


def ago(days: float = 0, hours: float = 0) -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(STARTED - days * 86400 - hours * 3600))


def nodes(items: list) -> dict:
    return {"nodes": items, "totalCount": len(items)}


# ── Anthropic ────────────────────────────────────────────────────────────────


def texts(message: dict) -> str:
    content = message["content"]
    if isinstance(content, str):
        return content
    return "\n".join(block.get("text", "") for block in content if block.get("type") == "text")


def scripted(messages: list[dict]):
    prompts: list[str] = []
    since: list[int] = []
    for message in messages:
        if message["role"] == "assistant":
            since = [count + 1 for count in since]
        elif text := texts(message):
            prompts.append(text)
            since.append(0)
    return answer_to(prompts, since)


def model_events(request: dict, reply: str, answer) -> list[dict]:
    """The stream of the Messages API. The usage is that of a warm prompt cache."""
    blocks = []
    if answer.thinking:
        blocks.append(({"type": "thinking", "thinking": "", "signature": ""},
                       [{"type": "thinking_delta", "thinking": answer.thinking},
                        {"type": "signature_delta", "signature": "ZGVtbw=="}]))
    if answer.text:
        blocks.append(({"type": "text", "text": ""}, [{"type": "text_delta", "text": answer.text}]))
    for index, (name, args) in enumerate(answer.calls):
        call = f"toolu_{reply}_{index}"
        blocks.append(({"type": "tool_use", "id": call, "name": name, "input": {}},
                       [{"type": "input_json_delta", "partial_json": json.dumps(args)}]))
    usage = {"input_tokens": 1200, "cache_read_input_tokens": 30_700, "cache_creation_input_tokens": 1400,
             "output_tokens": 640}
    events = [{"type": "message_start", "message": {
        "id": reply, "type": "message", "role": "assistant", "model": request["model"],
        "content": [], "stop_reason": None, "stop_sequence": None, "usage": {**usage, "output_tokens": 1}}}]
    for index, (start, deltas) in enumerate(blocks):
        events.append({"type": "content_block_start", "index": index, "content_block": start})
        events += [{"type": "content_block_delta", "index": index, "delta": delta} for delta in deltas]
        events.append({"type": "content_block_stop", "index": index})
    reason = "tool_use" if answer.calls else "end_turn"
    events.append({"type": "message_delta", "delta": {"stop_reason": reason, "stop_sequence": None}, "usage": usage})
    events.append({"type": "message_stop"})
    return events


# ── GitHub ───────────────────────────────────────────────────────────────────


def person(login: str) -> dict:
    return {"login": login, "avatarUrl": None}


def pull_request(number: int, title: str, branch: str, author: str, updated: str, created: str, body: str,
                 labels: list[str], files: list[tuple], commits: list[tuple], checks: list[tuple],
                 comments=(), reviews=(), requested=(), draft=False, mergeable="MERGEABLE", state="CLEAN",
                 decision=None, behind=0) -> dict:
    sha = f"{number:x}".rjust(2, "0") * 20
    runs = [{"__typename": "CheckRun", "name": name, "status": status, "conclusion": conclusion, "detailsUrl": None,
             "startedAt": ago(hours=1), "completedAt": ago(hours=0.9) if conclusion else None,
             "checkSuite": {"app": {"name": "GitHub Actions"}}} for name, status, conclusion in checks]
    rollup = {"contexts": nodes(runs)} if runs else None
    history = [{"commit": {
        "oid": f"{number}{index}".ljust(40, "e"), "messageHeadline": headline, "authoredDate": date,
        "additions": added, "deletions": deleted, "author": {"user": {"login": author}},
        "authors": nodes([{"name": author}]), "statusCheckRollup": rollup,
    }} for index, (headline, date, added, deleted) in enumerate(commits)]
    url = f"https://github.com/{REPOSITORY}/pull/{number}"
    return {
        "number": number, "title": title, "url": url, "state": "OPEN", "isDraft": draft,
        "headRefName": branch, "baseRefName": "main", "headRefOid": sha, "baseRefOid": "b" * 40,
        "headRepository": {"nameWithOwner": REPOSITORY}, "updatedAt": updated, "createdAt": created, "body": body,
        "author": person(author), "additions": sum(f[2] for f in files), "deletions": sum(f[3] for f in files),
        "changedFiles": len(files), "mergeable": mergeable, "mergeStateStatus": state, "reviewDecision": decision,
        "viewerCanMergeAsAdmin": False, "commentCount": {"totalCount": len(comments)},
        "comments": nodes([{"id": f"comment-{number}-{i}", "author": person(who), "body": text, "createdAt": date,
                            "updatedAt": date, "url": url} for i, (who, text, date) in enumerate(comments)]),
        "reviews": nodes([{"id": f"review-{number}-{i}", "author": person(who), "state": verdict, "body": text,
                           "submittedAt": date, "url": url} for i, (who, verdict, text, date) in enumerate(reviews)]),
        "labels": nodes([{"name": name, "color": color} for name, color in labels]),
        "reviewRequests": nodes([{"requestedReviewer": person(who)} for who in requested]),
        "commits": nodes(history),
        # Only for the REST answers below.
        "files": files, "runs": runs, "behind": behind,
    }


DONE, PASSED, FAILED = "COMPLETED", "SUCCESS", "FAILURE"
PULL_REQUESTS = [
    pull_request(
        42, "Add burst-aware rate limiting to bookings", "feat/rate-limiting", VIEWER, ago(hours=1), ago(days=2),
        "## Summary\n\nAdd a configurable burst allowance to the booking limiter and apply it to `POST /bookings`.\n\n"
        "## Verification\n\n- Focused middleware tests pass\n- Existing booking validation is unchanged\n"
        "- Per-replica limits are documented for rollout",
        [("api", "1d76db"), ("ready for review", "0e8a16")],
        [("src/middleware/rate-limit.ts", "modified", 18, 4), ("src/routes/bookings.ts", "modified", 6, 2),
         ("test/rate-limit.test.ts", "added", 24, 0)],
        [("Introduce a burst option on the rate limiter", ago(days=2), 22, 2),
         ("Apply the limiter to POST /bookings", ago(days=1.5), 8, 2),
         ("Cover burst boundaries in tests", ago(days=1), 24, 0),
         ("Document per-replica limits for rollout", ago(hours=3), 4, 0)],
        [("Unit tests", DONE, PASSED), ("Type check", DONE, PASSED), ("Lint", DONE, FAILED),
         ("Build", "IN_PROGRESS", None), ("Preview deploy", "QUEUED", None)],
        comments=[("mira-okafor", "Boundary coverage looks good. Keep the per-replica limitation in the rollout notes.",
                   ago(days=1, hours=3)),
                  (VIEWER, "Added the note, and a follow-up issue tracks the fleet-wide cap.", ago(hours=3))],
        reviews=[("mira-okafor", "APPROVED", "Ready for a staged rollout once lint is green.", ago(days=1, hours=2))],
        requested=["tomas-lindqvist"], state="UNSTABLE", decision="APPROVED"),
    pull_request(
        41, "Keep booking windows timezone-aware", "fix/booking-timezones", "mira-okafor", ago(hours=5), ago(days=3),
        "Booking windows were compared in server time. Store the venue timezone and compare in UTC.",
        [("bug", "d73a4a")],
        [("src/routes/bookings.ts", "modified", 12, 5), ("src/venues/windows.ts", "modified", 12, 3)],
        [("Compare booking windows in UTC", ago(days=2), 24, 8)],
        [("Unit tests", DONE, PASSED), ("Type check", DONE, PASSED), ("Build", DONE, PASSED)],
        requested=[VIEWER], state="BLOCKED", decision="REVIEW_REQUIRED", behind=2),
    pull_request(
        44, "Shared counter store for fleet-wide limits", "spike/shared-limiter", VIEWER, ago(days=1), ago(days=1.2),
        "Exploration only: a Redis-compatible counter behind the existing limiter interface.",
        [("spike", "c5def5")], [("src/middleware/counter-store.ts", "added", 112, 0)],
        [("Sketch a counter store adapter", ago(days=1), 112, 0)], [], draft=True, mergeable="UNKNOWN", state="DRAFT"),
]


def github(method: str, path: str, body: bytes):
    if path == "/graphql":
        request = json.loads(body)
        query, variables = request["query"], request.get("variables", {})
        # Every query gets every field; the server picks those it asked for.
        found = {"mergeCommitAllowed": True, "squashMergeAllowed": True, "rebaseMergeAllowed": True,
                 "pullRequests": nodes(PULL_REQUESTS), "issues": nodes([])}
        found["pullRequest"] = by_number(variables.get("number"))
        for alias, number in re.findall(r"(pr\d+): pullRequest\(number: (\d+)\)", query):
            found[alias] = by_number(int(number))
        for alias, branch in re.findall(r'(branch\d+): pullRequests\(headRefName: "([^"]+)"', query):
            found[alias] = nodes([pr for pr in PULL_REQUESTS if pr["headRefName"] == branch])
        return {"data": {"viewer": {"login": VIEWER}, "repository": found, "search": nodes(PULL_REQUESTS)}}
    if path == "/user":
        return {"login": VIEWER}
    if match := re.search(r"/pulls/(\d+)/files", path):
        return [{"filename": name, "status": status, "additions": added, "deletions": deleted,
                 "changes": added + deleted} for name, status, added, deleted in by_number(int(match[1]))["files"]]
    if path.endswith("/pulls"):
        return [{"number": pr["number"], "updated_at": pr["updatedAt"], "state": "open",
                 "head": {"ref": pr["headRefName"], "sha": pr["headRefOid"]}} for pr in PULL_REQUESTS]
    if match := re.search(r"/compare/b+\.\.\.(\w+)", path):
        return {"behind_by": next((pr["behind"] for pr in PULL_REQUESTS if pr["headRefOid"] == match[1]), 0)}
    if match := re.search(r"/commits/(\w+)/check-runs", path):
        runs = next((pr["runs"] for pr in PULL_REQUESTS if pr["headRefOid"] == match[1]), [])
        return {"check_runs": [{
            "name": run["name"], "status": run["status"].lower(), "conclusion": (run["conclusion"] or "").lower() or None,
            "html_url": None, "started_at": run["startedAt"], "completed_at": run["completedAt"],
            "app": {"name": "GitHub Actions", "slug": "github-actions"}} for run in runs]}
    if path.endswith("/status"):
        return {"state": "success", "statuses": []}
    return None


def by_number(number: int | None) -> dict | None:
    return next((pr for pr in PULL_REQUESTS if pr["number"] == number), None)


# ── Atlassian and the status page ────────────────────────────────────────────

SHIPPED = ["Burst-aware rate limiting", "Venue timezones in booking windows", "Idempotent cancellations",
           "Batch availability lookups", "Design tokens for venue cards", "Empty state for filtered bookings",
           "Festival waiting room", "CSV export of bookings", "Venue photo CDN", "Staging readiness budget",
           "Faster venue search", "Accessible date picker", "Refund webhooks", "On-call dashboard"]


def atlassian(method: str, path: str, body: bytes):
    me = {"accountId": "demo", "displayName": "Aurora Demo", "emailAddress": "demo@aurora.example"}
    if path.endswith(("/myself", "/user/current")):
        return me
    if path.endswith("/search/jql"):
        issues = [{"id": str(index), "key": f"AUR-{300 + index}", "fields": {
            "summary": text, "issuetype": {"name": "Story"}}} for index, text in enumerate(SHIPPED)]
        return {"issues": issues, "isLast": True}
    if path.endswith("/jql/parse"):
        return {"queries": [{"query": query, "structure": {}} for query in json.loads(body)["queries"]]}
    if path.endswith("/content/search"):
        return {"results": [], "size": 0, "_links": {}}
    if path.endswith("/spaces"):
        return {"results": [{"id": "7", "key": "REL", "name": "Releases", "type": "global"}], "_links": {}}
    if re.search(r"/api/v2/pages(/\d+)?$", path) and (method == "POST" or path[-1].isdigit()):
        return {"id": "2401", "title": "Aurora 2.4 release notes", "spaceId": "7", "status": "current",
                "version": {"number": 1}, "body": {"storage": {"value": "<p>Shipped</p>"}},
                "_links": {"webui": "/spaces/REL/pages/2401", "base": f"https://{ATLASSIAN}/wiki"}}
    return None


ANSWERS = {
    "api.github.com": github,
    ATLASSIAN: atlassian,
    STATUS_PAGE: lambda method, path, body: {"status": "operational", "incidents": []},
}


# ── The proxy ────────────────────────────────────────────────────────────────


def certificate(folder: Path) -> tuple[Path, Path, Path]:
    """An authority of our own, which the server is told to trust, and its certificate for HOSTS."""
    folder.mkdir(parents=True, exist_ok=True)
    authority, authority_key = folder / "authority.pem", folder / "authority-key.pem"
    chain, key = folder / "hosts.pem", folder / "hosts-key.pem"
    new = ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2"]
    names = ",".join(f"DNS:{host}" for host in HOSTS)
    for args in (
        [*new, "-subj", "/CN=Nerve screenshot demo", "-keyout", authority_key, "-out", authority],
        [*new, "-subj", "/CN=demo hosts", "-keyout", key, "-out", chain, "-CA", authority, "-CAkey", authority_key,
         "-addext", f"subjectAltName={names}", "-addext", "basicConstraints=critical,CA:FALSE"],
    ):
        subprocess.run([str(arg) for arg in args], check=True, capture_output=True)
    return authority, chain, key


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    host = ""

    def do_CONNECT(self) -> None:
        host = self.path.rsplit(":", 1)[0]
        if host not in HOSTS:
            self.server.note(f"refused {host}")
            self.send_error(502)
            return
        self.send_response(200)
        self.end_headers()
        self.connection = self.server.tls.wrap_socket(self.connection, server_side=True)
        self.rfile = self.connection.makefile("rb")
        self.wfile = self.connection.makefile("wb", buffering=0)
        self.host = host
        self.close_connection = False

    def answer(self) -> None:
        body = self.rfile.read(int(self.headers.get("content-length") or 0))
        path = urlsplit(self.path).path
        if self.host == "api.anthropic.com" and path == "/v1/messages":
            self.model(json.loads(body))
            return
        found = ANSWERS[self.host](self.command, path, body) if self.host in ANSWERS else None
        self.server.note(f"{200 if found is not None else 404} {self.command} {self.host}{self.path}")
        self.reply(200 if found is not None else 404, found if found is not None else {"message": "Not Found"})

    do_GET = do_POST = do_PUT = answer

    def reply(self, status: int, value) -> None:
        data = json.dumps(value).encode()
        self.send_response(status)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def model(self, request: dict) -> None:
        # A continued thread sends only what is new since one of our replies.
        before = request.get("thread", {}).get("previous_message_id")
        messages = self.server.threads.get(before, []) + request["messages"]
        answer = scripted(messages)
        self.server.note(f"model {(answer.text or answer.error)[:60]!r} {[name for name, _ in answer.calls]}")
        if answer.error:
            error = {"type": "invalid_request_error", "message": answer.error}
            self.reply(400, {"type": "error", "error": error})
            return
        time.sleep(answer.delay)
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("connection", "close")
        self.end_headers()
        self.close_connection = True
        reply = f"msg_demo{time.time_ns()}"
        self.server.threads[reply] = [*messages, {"role": "assistant", "content": answer.text}]
        events = model_events(request, reply, answer)
        for event in events[:-3] if answer.hangs else events:
            self.wfile.write(f"event: {event['type']}\ndata: {json.dumps(event)}\n\n".encode())
        if answer.hangs:
            self.server.stopping.wait()

    def log_message(self, *args) -> None:
        pass


class Internet(ThreadingHTTPServer):
    daemon_threads = True
    block_on_close = False

    def __init__(self, folder: Path):
        super().__init__(("127.0.0.1", 0), Handler)
        self.authority, chain, key = certificate(folder)
        self.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self.tls.load_cert_chain(chain, key)
        # What was asked, for a scene that shows too little.
        self.requests = folder.parent / "requests.log"
        # The messages up to and with each reply of the model.
        self.threads: dict[str, list[dict]] = {}
        self.stopping = threading.Event()
        threading.Thread(target=self.serve_forever, daemon=True).start()

    def note(self, line: str) -> None:
        with self.requests.open("a") as log:
            log.write(f"{line}\n")

    def handle_error(self, request, client_address) -> None:
        # Clients drop connections when a conversation stops.
        pass

    def environment(self) -> dict[str, str]:
        proxy = f"http://127.0.0.1:{self.server_port}"
        return {"HTTPS_PROXY": proxy, "HTTP_PROXY": proxy, "NODE_EXTRA_CA_CERTS": str(self.authority)}

    def stop(self) -> None:
        self.stopping.set()
        self.shutdown()
