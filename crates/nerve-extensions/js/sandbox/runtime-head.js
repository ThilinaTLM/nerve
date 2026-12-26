
  const hostCall = host.call;
  // Host failures arrive as "[CODE] message"; scripts see error.code === "CODE".
  const call = async (method, args) => {
    // Taken before the first await, so it names the script line that made the call.
    const site = /script\.ts:(\d+)/.exec(new Error().stack ?? "");
    try {
      return await hostCall(method, args);
    } catch (error) {
      const match = /^\[([A-Z_]+)\] ([\s\S]*)$/.exec(error.message);
      if (match) { error.code = match[1]; error.message = match[2]; }
      // The engine's own limit: no more calls can be made in this run.
      else if (/host call limit of \d+ reached/.test(error.message)) { error.code = "RATE_LIMITED"; error.message = "SDK call limit of " + /\d+/.exec(error.message)[0] + " per run reached; split the work over several scripts."; }
      try { error.stack = "    at " + method + (site ? " (script.ts:" + site[1] + ")" : ""); } catch {}
      throw error;
    }
  };

  // A call printed or serialized without await says so instead of showing {}.
  Object.defineProperty(Promise.prototype, "toJSON", {
    value: () => "[Promise: not awaited; add await to get the value]",
  });


  // Timers wait on the host, so they honour the script's timeout and cancellation; clearing only stops the callback.
  const sleep = (ms) => hostCall("__sleep", [Math.max(0, Number(ms) || 0)]).then(() => undefined);
  const timers = new Set();
  let lastTimer = 0;
  const startTimer = (callback, ms, args, repeat) => {
    if (typeof callback !== "function") throw new TypeError("timer callback must be a function");
    const id = ++lastTimer;
    const delay = repeat ? Math.max(10, Number(ms) || 0) : Number(ms) || 0;
    timers.add(id);
    const tick = () => sleep(delay).then(() => {
      if (!timers.has(id)) return;
      if (repeat) tick(); else timers.delete(id);
      callback(...args);
    }).catch((error) => {
      if (timers.delete(id) && error && error.code === undefined) console.error("Uncaught error in timer callback: " + error);
    });
    tick();
    return id;
  };
  globalThis.sleep = sleep;
  globalThis.setTimeout = (callback, ms, ...args) => startTimer(callback, ms, args, false);
  globalThis.setInterval = (callback, ms, ...args) => startTimer(callback, ms, args, true);
  globalThis.clearTimeout = globalThis.clearInterval = (id) => { timers.delete(id); };
  // setImmediate runs after the current job queue, without a host round trip (the document libraries call it heavily).
  const immediates = new Set();
  globalThis.setImmediate = (callback, ...args) => {
    const id = ++lastTimer;
    immediates.add(id);
    Promise.resolve().then(() => { if (immediates.delete(id)) callback(...args); });
    return id;
  };
  globalThis.clearImmediate = (id) => { immediates.delete(id); };

  // The bundled PptxGenJS/JSZip replaces Promise with a polyfill that prints "Unhandled promise rejection" for a
  // rejection the script awaits one job later. A handler hook silences that report; the script's own try/catch decides.
  globalThis.onunhandledrejection = () => {};

  globalThis.TextEncoder = class TextEncoder {
    get encoding() { return "utf-8"; }
    encode(s = "") {
      s = String(s); const out = [];
      for (let i = 0; i < s.length; i++) {
        let c = s.codePointAt(i);
        if (c > 0xffff) i++;
        if (c >= 0xd800 && c <= 0xdfff) c = 0xfffd;
        if (c < 0x80) out.push(c);
        else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
        else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
        else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
      }
      return Uint8Array.from(out);
    }
  };
  globalThis.TextDecoder = class TextDecoder {
    constructor(label = "utf-8") { this.encoding = String(label).toLowerCase().replace("utf8", "utf-8"); }
    decode(input) {
      if (input === undefined) return "";
      const b = input instanceof ArrayBuffer ? new Uint8Array(input) : new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
      let i = 0; if (b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf) i = 3;
      const parts = []; let cur = [];
      const flush = () => { parts.push(String.fromCodePoint.apply(null, cur)); cur = []; };
      while (i < b.length) {
        const c = b[i++]; let cp;
        if (c < 0x80) cp = c;
        else if (c >= 0xc2 && c < 0xe0 && i < b.length) cp = ((c & 31) << 6) | (b[i++] & 63);
        else if (c >= 0xe0 && c < 0xf0 && i + 1 < b.length) cp = ((c & 15) << 12) | ((b[i++] & 63) << 6) | (b[i++] & 63);
        else if (c >= 0xf0 && c < 0xf5 && i + 2 < b.length) cp = ((c & 7) << 18) | ((b[i++] & 63) << 12) | ((b[i++] & 63) << 6) | (b[i++] & 63);
        else cp = 0xfffd;
        if (cp > 0x10ffff) cp = 0xfffd;
        cur.push(cp); if (cur.length > 8192) flush();
      }
      flush(); return parts.join("");
    }
  };

  const formEncode = (s) => encodeURIComponent(s).replace(/%20/g, "+").replace(/[!'()~]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
  const formDecode = (s) => { s = s.replace(/\+/g, " "); try { return decodeURIComponent(s); } catch { return s; } };
  class URLSearchParams {
    #list = [];
    #onChange;
    constructor(init = "", onChange) {
      this.#onChange = onChange;
      if (init instanceof URLSearchParams) this.#list = init.#list.map((pair) => pair.slice());
      else if (typeof init === "string") this.#parse(init);
      else if (init !== null && typeof init === "object") {
        if (typeof init[Symbol.iterator] === "function") for (const pair of init) this.#list.push([String(pair[0]), String(pair[1])]);
        else for (const key of Object.keys(init)) this.#list.push([key, String(init[key])]);
      } else this.#parse(String(init));
    }
    #parse(text) {
      this.#list = [];
      for (const part of text.replace(/^\?/, "").split("&")) {
        if (!part) continue;
        const at = part.indexOf("=");
        this.#list.push(at < 0 ? [formDecode(part), ""] : [formDecode(part.slice(0, at)), formDecode(part.slice(at + 1))]);
      }
    }
    _reset(text) { this.#parse(text); }
    #changed() { if (this.#onChange) this.#onChange(this.toString()); }
    get size() { return this.#list.length; }
    append(name, value) { this.#list.push([String(name), String(value)]); this.#changed(); }
    delete(name) { name = String(name); this.#list = this.#list.filter((pair) => pair[0] !== name); this.#changed(); }
    get(name) { name = String(name); const pair = this.#list.find((p) => p[0] === name); return pair ? pair[1] : null; }
    getAll(name) { name = String(name); return this.#list.filter((p) => p[0] === name).map((p) => p[1]); }
    has(name) { name = String(name); return this.#list.some((p) => p[0] === name); }
    set(name, value) {
      name = String(name); value = String(value);
      const at = this.#list.findIndex((p) => p[0] === name);
      if (at < 0) this.#list.push([name, value]);
      else { this.#list[at][1] = value; this.#list = this.#list.filter((p, i) => i <= at || p[0] !== name); }
      this.#changed();
    }
    sort() { this.#list = this.#list.map((p, i) => [p, i]).sort((a, b) => (a[0][0] < b[0][0] ? -1 : a[0][0] > b[0][0] ? 1 : a[1] - b[1])).map((x) => x[0]); this.#changed(); }
    forEach(callback, thisArg) { for (const [name, value] of this.#list.map((p) => p.slice())) callback.call(thisArg, value, name, this); }
    *entries() { for (const pair of this.#list.map((p) => p.slice())) yield pair; }
    *keys() { for (const pair of this.entries()) yield pair[0]; }
    *values() { for (const pair of this.entries()) yield pair[1]; }
    [Symbol.iterator]() { return this.entries(); }
    toString() { return this.#list.map((p) => formEncode(p[0]) + "=" + formEncode(p[1])).join("&"); }
  }
  const DEFAULT_PORTS = { "http:": "80", "https:": "443", "ftp:": "21", "ws:": "80", "wss:": "443" };
  const SPECIAL = ["http:", "https:", "ftp:", "ws:", "wss:", "file:"];
  const encodePart = (s) => s.replace(/[\u0000-\u0020"<>\x60{}\u007f-\uffff]/g, (c) => encodeURIComponent(c));
  const dropDots = (path) => {
    const out = [];
    const segments = path.split("/");
    segments.forEach((segment, i) => {
      if (segment === "..") { if (out.length > 1) out.pop(); if (i === segments.length - 1) out.push(""); }
      else if (segment === ".") { if (i === segments.length - 1) out.push(""); }
      else out.push(segment);
    });
    return out.join("/");
  };
  class URL {
    #p;
    constructor(input, base) {
      input = String(input).trim();
      let match = /^([a-zA-Z][a-zA-Z0-9+.-]*:)(.*)$/.exec(input);
      let p;
      if (match) {
        p = URL.#absolute(match[1].toLowerCase(), match[2], input);
      } else {
        if (base === undefined) throw new TypeError("Invalid URL: " + input);
        const b = (base instanceof URL ? base : new URL(base)).#p;
        const [, rest, hash = ""] = /^([^#]*)(#.*)?$/.exec(input);
        const [path, query] = (() => { const q = rest.indexOf("?"); return q < 0 ? [rest, undefined] : [rest.slice(0, q), rest.slice(q)]; })();
        p = { ...b, hash: hash === "#" ? "" : encodePart(hash) };
        if (rest.startsWith("//")) p = URL.#absolute(b.protocol, rest, input, hash);
        else if (path !== "") {
          const dir = b.pathname.slice(0, b.pathname.lastIndexOf("/") + 1);
          p.pathname = dropDots(encodePart(path.startsWith("/") ? path : dir + path));
          p.search = query === undefined || query === "?" ? "" : encodePart(query);
        } else if (query !== undefined) p.search = query === "?" ? "" : encodePart(query);
      }
      this.#p = p;
      this.searchParams = new URLSearchParams(p.search, (text) => { this.#p.search = text ? "?" + text : ""; });
    }
    static #absolute(protocol, rest, input, forcedHash) {
      const special = SPECIAL.includes(protocol);
      let hash = forcedHash ?? "", search = "", authority = "", pathname;
      const hashAt = rest.indexOf("#");
      if (hashAt >= 0 && forcedHash === undefined) { hash = rest.slice(hashAt); rest = rest.slice(0, hashAt); }
      else if (hashAt >= 0) rest = rest.slice(0, hashAt);
      const queryAt = rest.indexOf("?");
      if (queryAt >= 0) { search = rest.slice(queryAt); rest = rest.slice(0, queryAt); }
      if (rest.startsWith("//") || (special && protocol !== "file:")) {
        rest = rest.replace(/^[\/\\]*/, "");
        const slash = rest.search(/[\/\\]/);
        authority = slash < 0 ? rest : rest.slice(0, slash);
        pathname = slash < 0 ? "" : rest.slice(slash).replace(/\\/g, "/");
      } else pathname = rest;
      const at = authority.lastIndexOf("@");
      const userinfo = at < 0 ? "" : authority.slice(0, at);
      const hostport = at < 0 ? authority : authority.slice(at + 1);
      const portMatch = /^(.*?)(?::(\d*))?$/.exec(hostport);
      let hostname = portMatch[1].toLowerCase(), port = portMatch[2] || "";
      if (hostport.startsWith("[")) { const m = /^(\[[^\]]*\])(?::(\d*))?$/.exec(hostport); if (!m) throw new TypeError("Invalid URL: " + input); hostname = m[1].toLowerCase(); port = m[2] || ""; }
      if (special && protocol !== "file:" && !hostname) throw new TypeError("Invalid URL: " + input);
      if (/[\s<>^|%]/.test(hostname)) throw new TypeError("Invalid URL: " + input);
      if (port === DEFAULT_PORTS[protocol]) port = "";
      if (special && !pathname.startsWith("/")) pathname = "/" + pathname;
      if (special) pathname = dropDots(pathname);
      const colon = userinfo.indexOf(":");
      return {
        protocol, hostname, port, hasAuthority: authority !== "" || special,
        username: colon < 0 ? userinfo : userinfo.slice(0, colon), password: colon < 0 ? "" : userinfo.slice(colon + 1),
        pathname: encodePart(pathname), search: search === "?" ? "" : encodePart(search), hash: hash === "#" ? "" : encodePart(hash),
      };
    }
    get protocol() { return this.#p.protocol; }
    get username() { return this.#p.username; }
    get password() { return this.#p.password; }
    get hostname() { return this.#p.hostname; }
    get port() { return this.#p.port; }
    get host() { return this.#p.hostname + (this.#p.port ? ":" + this.#p.port : ""); }
    get origin() { return SPECIAL.includes(this.#p.protocol) && this.#p.protocol !== "file:" ? this.#p.protocol + "//" + this.host : "null"; }
    get pathname() { return this.#p.pathname; }
    set pathname(value) { this.#p.pathname = encodePart(String(value).startsWith("/") ? String(value) : "/" + value); }
    get search() { return this.#p.search; }
    set search(value) { value = String(value); this.#p.search = value === "" || value === "?" ? "" : encodePart(value.startsWith("?") ? value : "?" + value); this.searchParams._reset(this.#p.search); }
    get hash() { return this.#p.hash; }
    set hash(value) { value = String(value); this.#p.hash = value === "" || value === "#" ? "" : encodePart(value.startsWith("#") ? value : "#" + value); }
    get href() {
      const p = this.#p;
      const credentials = p.username ? p.username + (p.password ? ":" + p.password : "") + "@" : "";
      return p.protocol + (p.hasAuthority ? "//" + credentials + this.host : "") + p.pathname + p.search + p.hash;
    }
    toString() { return this.href; }
    toJSON() { return this.href; }
    static canParse(input, base) { try { new URL(input, base); return true; } catch { return false; } }
  }
  globalThis.URL = URL;
  globalThis.URLSearchParams = URLSearchParams;

  const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  const b64encode = (bytes) => {
    let out = "";
    for (let i = 0; i < bytes.length; i += 3) {
      const n = (bytes[i] << 16) | ((bytes[i + 1] || 0) << 8) | (bytes[i + 2] || 0);
      out += B64[(n >> 18) & 63] + B64[(n >> 12) & 63] + (i + 1 < bytes.length ? B64[(n >> 6) & 63] : "=") + (i + 2 < bytes.length ? B64[n & 63] : "=");
    }
    return out;
  };
  const B64_LOOKUP = new Uint8Array(128);
  for (let i = 0; i < 64; i++) B64_LOOKUP[B64.charCodeAt(i)] = i;
  const b64decode = (text) => {
    const clean = text.replace(/=+$/, "");
    const out = new Uint8Array(Math.floor((clean.length * 3) / 4));
    let acc = 0, bits = 0, j = 0;
    for (let i = 0; i < clean.length; i++) {
      acc = ((acc << 6) | B64_LOOKUP[clean.charCodeAt(i)]) & 0xffff;
      bits += 6;
      if (bits >= 8) { bits -= 8; out[j++] = (acc >> bits) & 255; }
    }
    return out;
  };

  // One formatter for console.* and the script's result, chosen for token count: text as is, flat rows as a
  // table (each key once), anything else compact JSON. Long strings, long arrays and large values are cut with a note.
  const STRING_CAP = 2000, ROW_CAP = 100, VALUE_CAP = 8192, CELL_CAP = 300, COLUMN_CAP = 12, FILES_CAP = 20;
  const errorText = (error) => (typeof error.code === "string" ? error.code : error.name || "Error") + ": " + error.message;
  const dropped = (v) => v === undefined || typeof v === "function" || typeof v === "symbol";
  const prune = (value, seen) => {
    if (typeof value === "string") return value.length > STRING_CAP ? value.slice(0, STRING_CAP) + "…[+" + (value.length - STRING_CAP) + " chars]" : value;
    if (typeof value === "bigint") return value + "n";
    if (value === null || typeof value !== "object") return value;
    if (value instanceof Error) return errorText(value);
    if (seen.has(value)) return "[circular]";
    if (value instanceof ArrayBuffer || ArrayBuffer.isView(value)) return "[" + value.constructor.name + ", " + value.byteLength + " bytes]";
    if (typeof value.toJSON === "function") return prune(value.toJSON(), seen);
    let items = value;
    if (value instanceof Map) items = [...value.keys()].every((key) => typeof key === "string" || typeof key === "number") ? Object.fromEntries(value) : [...value];
    else if (value instanceof Set) items = [...value];
    else if (!Array.isArray(value) && value.toString !== Object.prototype.toString && typeof value.toString === "function") return String(value);
    seen.add(value);
    let out;
    if (Array.isArray(items)) {
      out = items.slice(0, ROW_CAP).map((item) => { const kept = prune(item, seen); return dropped(kept) ? null : kept; });
      if (items.length > ROW_CAP) out.push("[+" + (items.length - ROW_CAP) + " more of " + items.length + "]");
    } else {
      out = {};
      for (const key of Object.keys(items)) { const kept = prune(items[key], seen); if (!dropped(kept)) out[key] = kept; }
    }
    seen.delete(value);
    return out;
  };
  // A table row: one nested level becomes "a.b" columns, anything deeper is compact JSON in its cell.
  const isRecord = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const cellValue = (v) => v !== null && typeof v === "object" ? JSON.stringify(v) : v;
  const flatRow = (row) => {
    const out = {};
    for (const [key, v] of Object.entries(row)) {
      if (isRecord(v) && Object.keys(v).length > 0) for (const [inner, w] of Object.entries(v)) out[key + "." + inner] = cellValue(w);
      else out[key] = cellValue(v);
    }
    return out;
  };
  const cellText = (v) => {
    if (v === null || v === undefined) return "";
    const text = String(v).replace(/\s*\n\s*/g, " ").replace(/(\\*)\|/g, "$1$1\\|");
    return text.length > CELL_CAP ? text.slice(0, CELL_CAP) + "…[+" + (text.length - CELL_CAP) + " chars]" : text;
  };
  // Lines of an array's items that fit the value cap, cut between items, with what is missing and how to get it.
  const fitted = (lines, header, total, sample) => {
    let size = header.length, shown = 0;
    while (shown < lines.length && size + lines[shown].length + 1 <= VALUE_CAP) size += lines[shown++].length + 1;
    if (shown === lines.length || shown === 0) return undefined;
    const keys = sample !== null && typeof sample === "object" && !Array.isArray(sample) ? "; keys: " + Object.keys(sample).slice(0, 30).join(", ") : "";
    return { shown, note: "[" + shown + " of " + total + " items shown" + keys + ": print the fields you need, or artifacts.write the value]" };
  };
  const formatValue = (value) => {
    if (typeof value === "string") return value;
    if (typeof value === "bigint") return value + "n";
    if (value === null || typeof value !== "object") return String(value);
    const pruned = prune(value, new Set());
    if (typeof pruned === "string") return pruned;
    let text;
    if (Array.isArray(pruned) && pruned.length > 0) {
      // The note for a cut array follows it on a line of its own, never as an item.
      const more = pruned.length === ROW_CAP + 1 && /^\[\+\d+ more of \d+\]$/.test(pruned[ROW_CAP]) ? pruned[ROW_CAP] : undefined;
      const rows = more ? pruned.slice(0, ROW_CAP) : pruned;
      const total = more ? Number(/of (\d+)\]$/.exec(more)[1]) : rows.length;
      // Rows that share most of their keys are a table; rows of different shapes stay JSON.
      // Nested rows are flattened only while the table stays narrow: an API object with many nested fields is cheaper as JSON.
      const nested = rows.every(isRecord) && rows.some((row) => Object.values(row).some((v) => v !== null && typeof v === "object"));
      const flat = rows.every(isRecord) ? rows.map(flatRow) : undefined;
      const columns = [];
      let cells = 0;
      if (flat) for (const row of flat) for (const key of Object.keys(row)) { cells += 1; if (!columns.includes(key)) columns.push(key); }
      const table = flat !== undefined && columns.length > 0 && cells * 2 >= flat.length * columns.length && (!nested || columns.length <= COLUMN_CAP);
      const header = table ? columns.join(" | ") : "";
      const lines = table ? flat.map((row) => columns.map((c) => cellText(row[c])).join(" | ")) : rows.map((row) => JSON.stringify(row) ?? "null");
      const fit = fitted(lines, header, total, rows[0]);
      const kept = fit ? lines.slice(0, fit.shown) : lines;
      const note = fit ? fit.note : more;
      text = (table ? [header, ...kept].join("\n") : "[" + kept.join(",") + "]") + (note ? "\n" + note : "");
      if (fit) return text;
    } else {
      try { text = JSON.stringify(pruned) ?? String(value); } catch { text = String(value); }
    }
    return text.length > VALUE_CAP
      ? text.slice(0, VALUE_CAP) + "\n[+" + (text.length - VALUE_CAP) + " chars cut: print the fields you need, or artifacts.write the value]"
      : text;
  };
  const print = console.log;
  const write = (...values) => print(values.map(formatValue).join(" "));
  globalThis.console = Object.freeze({ log: write, info: write, warn: write, error: write, debug: write, table: write });
  // The script's result: a top-level "return value", or the value of its last expression.
  Object.defineProperty(globalThis, "__nerveReturn", {
    value: (value) => { if (!dropped(value) && value !== "") write(value); },
  });
  // An uncaught SDK failure is reported by its code: "NOT_FOUND: message", then the call and its line.
  Object.defineProperty(globalThis, "__nerveUncaught", {
    value: (error) => {
      if (error instanceof Error && typeof error.code === "string") { try { error.name = error.code; } catch {} }
      throw error;
    },
  });
