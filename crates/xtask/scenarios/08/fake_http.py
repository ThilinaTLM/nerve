# The fake services of the area 08 scenarios: `python3 fake_http.py` before the run.
# 47917: Atlassian and Kroki. 47918: an MCP server over streamable HTTP.
import base64, http.server, json, sys, threading

PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==")


class Base(http.server.BaseHTTPRequestHandler):
    def send(self, code, body=b"", ctype="application/json", headers=()):
        if not isinstance(body, bytes):
            body = json.dumps(body).encode()
        self.send_response(code)
        for name, value in (("content-type", ctype), ("content-length", str(len(body))), *headers):
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)

    def body(self):
        return self.rfile.read(int(self.headers.get("content-length", 0)))

    def log_message(self, *args):
        pass


ISSUE = {"id": "10001", "key": "APP-1", "fields": {"summary": "First", "status": {"name": "To Do"},
         "issuetype": {"name": "Task"}, "priority": {"name": "Low"}, "description": None, "labels": []}}
USER = {"accountId": "u1", "displayName": "Ann", "emailAddress": "a@compare.invalid", "active": True}


class Services(Base):
    def do_GET(self):
        path = self.path.split("?")[0]
        sys.stderr.write("GET %s auth=%s\n" % (self.path, self.headers.get("authorization")))
        if not (self.headers.get("authorization") or "").startswith("Basic "):
            return self.send(401, {"errorMessages": ["no credential"]})
        if path.endswith("/myself") or path.endswith("/user/current"):
            return self.send(200, USER)
        if path.endswith("/project/search"):
            return self.send(200, {"values": [{"id": "1", "key": "APP", "name": "Alpha", "projectTypeKey": "software"}], "isLast": True, "total": 1})
        if path.endswith("/issue/APP-1"):
            return self.send(200, ISSUE)
        if path.endswith("/search/jql"):
            return self.send(200, {"issues": [ISSUE], "isLast": True})
        if path.endswith("/spaces"):
            return self.send(200, {"results": [{"id": "1", "key": "DOC", "name": "Docs", "type": "global"}], "_links": {}})
        self.send(404, {"errorMessages": ["Issue does not exist or you do not have permission to see it."]})

    def do_POST(self):
        body = self.body()
        sys.stderr.write("POST %s %r\n" % (self.path, body[:200]))
        if self.path.endswith("/search/jql"):
            return self.send(200, {"issues": [ISSUE], "isLast": True})
        if self.path.startswith("/rest/"):
            return self.send(400, {"errorMessages": ["bad"], "errors": {"summary": "required"}})
        self.send(200, PNG, "image/png")


sessions = {}
lock = threading.Lock()


class Mcp(Base):
    def do_GET(self):
        self.send(405)

    def do_DELETE(self):
        self.send(200)

    def do_POST(self):
        message = json.loads(self.body())
        method, ident = message.get("method"), message.get("id")
        session = self.headers.get("mcp-session-id")
        sys.stderr.write("MCP %s session=%s\n" % (method, session))

        def result(value, headers=(), stream=False):
            reply = {"jsonrpc": "2.0", "id": ident, "result": value}
            if stream:
                return self.send(200, ("event: message\ndata: %s\n\n" % json.dumps(reply)).encode(), "text/event-stream", headers)
            self.send(200, reply, headers=headers)

        if method == "initialize":
            with lock:
                name = "s%d" % (len(sessions) + 1)
                sessions[name] = True
            return result({"protocolVersion": message["params"]["protocolVersion"], "capabilities": {"tools": {}},
                           "serverInfo": {"name": "fake-http", "version": "1"}}, (("mcp-session-id", name),))
        if session is not None and not sessions.get(session):
            return self.send(404, b"Session not found", "text/plain")
        if ident is None:
            return self.send(202)
        if method == "tools/list":
            schema = {"type": "object", "properties": {"text": {"type": "string"}}}
            return result({"tools": [{"name": n, "description": "The %s tool." % n, "inputSchema": schema,
                                      "annotations": {"readOnlyHint": True}} for n in ("echo", "stream", "drop", "fail")]})
        if method == "tools/call":
            name = message["params"]["name"]
            text = (message["params"].get("arguments") or {}).get("text", "")
            if name == "drop":
                for key in sessions:
                    sessions[key] = False
                return result({"content": [{"type": "text", "text": "dropped"}]})
            if name == "fail":
                return self.send(500, b"boom", "text/plain")
            return result({"content": [{"type": "text", "text": "%s: %s" % (name, text)}]}, stream=name == "stream")
        self.send(200, {"jsonrpc": "2.0", "id": ident, "error": {"code": -32601, "message": "Method not found"}})


for port, handler in ((47917, Services), (47918, Mcp)):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", port), handler)
    threading.Thread(target=server.serve_forever).start()
