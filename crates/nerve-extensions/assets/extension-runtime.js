(() => {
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
})();
(() => {
  var __defProp = Object.defineProperty;
  var __defNormalProp = (obj, key, value) => key in obj ? __defProp(obj, key, { enumerable: true, configurable: true, writable: true, value }) : obj[key] = value;
  var __export = (target, all) => {
    for (var name in all)
      __defProp(target, name, { get: all[name], enumerable: true });
  };
  var __publicField = (obj, key, value) => __defNormalProp(obj, typeof key !== "symbol" ? key + "" : key, value);

  // crates/nerve-extensions/js/extension-api/index.ts
  var extension_api_exports = {};
  __export(extension_api_exports, {
    ExtensionError: () => ExtensionError,
    defineCredentialProvider: () => defineCredentialProvider,
    defineExtension: () => defineExtension,
    defineNamespace: () => defineNamespace,
    defineTool: () => defineTool,
    method: () => method
  });

  // crates/nerve-extensions/js/extension-api/credentials.ts
  function defineCredentialProvider(definition2) {
    return definition2;
  }

  // crates/nerve-extensions/js/extension-api/errors.ts
  var EXTENSION_ERROR_CODES = [
    "BAD_REQUEST",
    "NOT_FOUND",
    "CONFLICT",
    "FORBIDDEN",
    "DENIED",
    "RATE_LIMITED",
    "UNAUTHORIZED",
    "SERVER_ERROR"
  ];
  var ExtensionError = class extends Error {
    /** `options.fix` becomes `fix`; `options.cause` is the underlying error. */
    constructor(code, message, options = {}) {
      super(
        message,
        options.cause === void 0 ? void 0 : { cause: options.cause }
      );
      /** Which kind of failure; see `EXTENSION_ERROR_CODES`. */
      __publicField(this, "code");
      /** What the user must do about it. */
      __publicField(this, "fix");
      this.name = "ExtensionError";
      this.code = code;
      if (options.fix !== void 0) this.fix = options.fix;
    }
  };

  // crates/nerve-extensions/js/extension-api/define.ts
  function defineExtension(definition2) {
    return definition2;
  }
  function defineNamespace(definition2) {
    return definition2;
  }
  function method(definition2) {
    return definition2;
  }
  function defineTool(definition2) {
    return definition2;
  }

  // crates/nerve-extensions/js/extension-api/artifacts.ts
  var MAX_STREAMED_FILE_BYTES = 100 * 1024 * 1024;

  // crates/nerve-extensions/js/extension-api/definition.ts
  function isMethodTool(tool) {
    return "method" in tool;
  }

  // crates/nerve-extensions/js/extension-api/data.ts
  function toData(value) {
    if (typeof value === "function") return true;
    if (Array.isArray(value)) return value.map(toData);
    if (value !== null && typeof value === "object") {
      const out = {};
      for (const [key, entry] of Object.entries(value)) {
        if (entry === void 0) continue;
        out[key] = toData(entry);
      }
      return out;
    }
    return value;
  }
  function extensionDefinitionData(definition2) {
    const { ui, ...rest } = definition2;
    void ui;
    return toData(rest);
  }

  // crates/nerve-extensions/js/runtime/sandbox-runtime/wire.ts
  var g = globalThis;
  if (typeof g.TextEncoder === "undefined") {
    g.TextEncoder = class TextEncoder {
      constructor() {
        __publicField(this, "encoding", "utf-8");
      }
      encode(input = "") {
        const text = String(input);
        const out = [];
        for (let index = 0; index < text.length; index++) {
          let code = text.charCodeAt(index);
          if (code >= 55296 && code <= 56319 && index + 1 < text.length) {
            const next = text.charCodeAt(index + 1);
            if (next >= 56320 && next <= 57343) {
              code = 65536 + (code - 55296 << 10) + (next - 56320);
              index++;
            }
          }
          if (code >= 55296 && code <= 57343) code = 65533;
          if (code < 128) out.push(code);
          else if (code < 2048) out.push(192 | code >> 6, 128 | code & 63);
          else if (code < 65536)
            out.push(
              224 | code >> 12,
              128 | code >> 6 & 63,
              128 | code & 63
            );
          else
            out.push(
              240 | code >> 18,
              128 | code >> 12 & 63,
              128 | code >> 6 & 63,
              128 | code & 63
            );
        }
        return Uint8Array.from(out);
      }
    };
  }
  if (typeof g.TextDecoder === "undefined") {
    g.TextDecoder = class TextDecoder {
      constructor() {
        __publicField(this, "encoding", "utf-8");
      }
      decode(input) {
        if (input === void 0) return "";
        const bytes = ArrayBuffer.isView(input) ? new Uint8Array(input.buffer, input.byteOffset, input.byteLength) : new Uint8Array(input);
        let out = "";
        for (let index = 0; index < bytes.length; ) {
          const first = bytes[index++];
          let code = 65533;
          let extra = 0;
          if (first < 128) code = first;
          else if (first >= 194 && first < 224) {
            code = first & 31;
            extra = 1;
          } else if (first >= 224 && first < 240) {
            code = first & 15;
            extra = 2;
          } else if (first >= 240 && first < 245) {
            code = first & 7;
            extra = 3;
          }
          for (let step = 0; step < extra; step++) {
            const next = bytes[index];
            if (next === void 0 || (next & 192) !== 128) {
              code = 65533;
              break;
            }
            code = code << 6 | next & 63;
            index++;
          }
          if (code > 1114111 || code >= 55296 && code <= 57343)
            code = 65533;
          out += String.fromCodePoint(code);
        }
        return out;
      }
    };
  }
  var ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  function toBase64(bytes) {
    if (typeof g.btoa === "function") {
      let binary = "";
      for (let index = 0; index < bytes.length; index += 32768)
        binary += String.fromCharCode.apply(
          null,
          bytes.subarray(index, index + 32768)
        );
      return g.btoa(binary);
    }
    let out = "";
    for (let index = 0; index < bytes.length; index += 3) {
      const a = bytes[index];
      const b = bytes[index + 1];
      const c = bytes[index + 2];
      out += ALPHABET[a >> 2] + ALPHABET[(a & 3) << 4 | (b ?? 0) >> 4];
      out += b === void 0 ? "==" : ALPHABET[(b & 15) << 2 | (c ?? 0) >> 6] + (c === void 0 ? "=" : ALPHABET[c & 63]);
    }
    return out;
  }
  function fromBase64(text) {
    if (typeof g.atob === "function") {
      const binary = g.atob(text);
      const out2 = new Uint8Array(binary.length);
      for (let index = 0; index < binary.length; index++)
        out2[index] = binary.charCodeAt(index);
      return out2;
    }
    const clean = text.replace(/=+$/, "");
    const out = new Uint8Array(Math.floor(clean.length * 3 / 4));
    let buffer = 0;
    let bits = 0;
    let position = 0;
    for (let index = 0; index < clean.length; index++) {
      buffer = buffer << 6 | ALPHABET.indexOf(clean[index]);
      bits += 6;
      if (bits >= 8) {
        bits -= 8;
        out[position++] = buffer >> bits & 255;
      }
    }
    return out;
  }
  function encode(value) {
    if (value instanceof ArrayBuffer)
      return { $nerve: "bytes", base64: toBase64(new Uint8Array(value)) };
    if (ArrayBuffer.isView(value))
      return {
        $nerve: "bytes",
        base64: toBase64(
          new Uint8Array(value.buffer, value.byteOffset, value.byteLength)
        )
      };
    if (Array.isArray(value)) return value.map(encode);
    if (value !== null && typeof value === "object") {
      const out = {};
      for (const [key, entry] of Object.entries(value)) out[key] = encode(entry);
      return out;
    }
    return value;
  }
  function decode(value) {
    if (Array.isArray(value)) return value.map(decode);
    if (value !== null && typeof value === "object") {
      const record = value;
      if (record.$nerve === "bytes" && typeof record.base64 === "string")
        return fromBase64(record.base64);
      const out = {};
      for (const [key, entry] of Object.entries(record)) out[key] = decode(entry);
      return out;
    }
    return value;
  }

  // crates/nerve-extensions/js/runtime/hook-context.ts
  function hookContext(ctx) {
    const { image, vision, text, defaultModel } = ctx.models;
    return {
      settings: ctx.settings,
      accounts: ctx.accounts,
      log: ctx.log,
      models: {
        ...image ? { image: { ready: image.ready } } : {},
        ...vision ? { vision: { ready: vision.ready } } : {},
        ...text ? { text: { ready: text.ready } } : {},
        ...defaultModel ? { defaultModel } : {}
      }
    };
  }
  function accountTestContext(ctx) {
    return { accounts: ctx.accounts, http: ctx.http, log: ctx.log };
  }

  // crates/nerve-extensions/js/runtime/sandbox-runtime/extension-runtime.ts
  var g2 = globalThis;
  var host = g2.host;
  delete g2.host;
  g2.__nerveExtensionApi = extension_api_exports;
  function encodeError(error) {
    if (error instanceof ExtensionError)
      return {
        name: "ExtensionError",
        message: error.message,
        code: error.code,
        ...error.fix !== void 0 ? { fix: error.fix } : {}
      };
    const record = error ?? {};
    return {
      name: typeof record.name === "string" ? record.name : "Error",
      message: typeof record.message === "string" ? record.message : String(error),
      ...typeof record.code === "string" ? { code: record.code } : {},
      ...record.hostKind === "tool" ? { kind: "tool" } : {}
    };
  }
  function decodeError(wire) {
    if (wire.kind !== "tool" && EXTENSION_ERROR_CODES.includes(
      wire.code ?? ""
    ))
      return new ExtensionError(
        wire.code,
        wire.message,
        {
          ...wire.fix !== void 0 ? { fix: wire.fix } : {}
        }
      );
    const error = new Error(wire.message);
    error.name = wire.name;
    if (wire.code !== void 0) error.code = wire.code;
    if (wire.kind === "tool") error.hostKind = "tool";
    return error;
  }
  function buildContext(payload, invocation, pending) {
    const call = async (method2, ...args) => {
      const reply = await host.call(
        method2,
        { token: payload.token, args: encode(args) },
        invocation
      );
      if (!reply.ok) throw decodeError(reply.error);
      return decode(reply.value);
    };
    const notify = (method2, ...args) => {
      const sent = call(method2, ...args).catch(() => {
      });
      pending.add(sent);
      void sent.then(() => pending.delete(sent));
    };
    const ctx = {
      settings: {
        get: (key) => payload.settings[key]
      },
      accounts: { selected: (field) => call("accounts.selected", field) },
      http: {
        request: ((request) => call("http.request", request))
      },
      artifacts: {
        write: (name, data, mediaType) => call("artifacts.write", name, data, mediaType),
        read: (handle) => call("artifacts.read", handle),
        info: (handle) => call("artifacts.info", handle),
        freshName: (base, extension) => call("artifacts.freshName", base, extension)
      },
      store: {
        get: (key) => call("store.get", key),
        set: (key, value, options) => call("store.set", key, value, options),
        delete: (key, options) => call("store.delete", key, options),
        keys: (options) => call("store.keys", options)
      },
      text: { htmlToMarkdown: (html) => call("text.htmlToMarkdown", html) },
      authorize: (check) => call("authorize", check),
      report: {
        created: (entry) => notify("report.created", entry),
        updated: (entry) => notify("report.updated", entry),
        deleted: (entry) => notify("report.deleted", entry),
        note: (text) => notify("report.note", text)
      },
      models: {
        ...payload.models.image ? {
          image: {
            generate: (request) => call("models.image.generate", request),
            ready: (request) => call("models.image.ready", request)
          }
        } : {},
        ...payload.models.vision ? {
          vision: {
            explain: (request) => call("models.vision.explain", request),
            ready: (request) => call("models.vision.ready", request)
          }
        } : {},
        ...payload.models.text ? {
          text: {
            complete: (request) => call("models.text.complete", request),
            ready: (request) => call("models.text.ready", request)
          }
        } : {},
        ...payload.models.defaultModel ? { defaultModel: () => call("models.defaultModel") } : {}
      },
      progress: (section, chunk) => notify("progress", section, chunk),
      log: {
        debug: (message, data) => notify("log.debug", message, data),
        warn: (message, data) => notify("log.warn", message, data)
      }
    };
    return ctx;
  }
  var definition;
  var sessions = /* @__PURE__ */ new Map();
  var stateful = false;
  var definitionOf = () => {
    definition ?? (definition = g2.__nerveExtension);
    if (!definition)
      throw new Error("The extension bundle did not register its definition.");
    return definition;
  };
  function namespaceOf(id) {
    const found = definitionOf().namespaces.find((entry) => entry.id === id);
    if (!found) throw new Error(`${definitionOf().id}: unknown namespace ${id}.`);
    return found;
  }
  function methodOf(target) {
    const found = namespaceOf(target.namespace).methods[target.path];
    if (!found)
      throw new Error(
        `${definitionOf().id}: unknown method ${target.namespace}.${target.path}.`
      );
    return found;
  }
  function toolOf(name) {
    const found = definitionOf().tools?.find((entry) => entry.name === name);
    if (!found || isMethodTool(found))
      throw new Error(`${definitionOf().id}: unknown tool ${name}.`);
    return found;
  }
  function anyToolOf(name) {
    const found = definitionOf().tools?.find((entry) => entry.name === name);
    if (!found) throw new Error(`${definitionOf().id}: unknown tool ${name}.`);
    return found;
  }
  var asArray = (result) => result === void 0 ? [] : Array.isArray(result) ? [...result] : [result];
  var live = [];
  var runContext = new Proxy({}, {
    get: (_, key) => live[live.length - 1]?.[key]
  });
  function sessionOf(namespace, ctx) {
    let session = sessions.get(namespace.id);
    if (!session) {
      session = Promise.resolve().then(() => namespace.session?.(ctx)).then((opened) => {
        if (opened !== void 0) stateful = true;
        return opened;
      });
      sessions.set(namespace.id, session);
    }
    return session;
  }
  async function perform(payload, ctx) {
    const target = payload.target;
    switch (payload.op) {
      case "describe":
        return extensionDefinitionData(definitionOf());
      case "parse":
        return target.kind === "method" ? methodOf(target).parse(payload.args) : toolOf(target.name).parse(payload.args[0] ?? {});
      case "authorize": {
        const entry = target.kind === "method" ? methodOf(target) : toolOf(target.name);
        return asArray(entry.authorize?.(payload.input));
      }
      case "resource":
        return target.kind === "method" ? methodOf(target).resource?.(payload.input) : void 0;
      case "run":
        if (target.kind === "tool")
          return await toolOf(target.name).run(payload.input, ctx);
        return await methodOf(target).run(
          await sessionOf(
            namespaceOf(target.namespace),
            payload.builtin ? runContext : ctx
          ),
          payload.input,
          ctx
        );
      case "present":
        return anyToolOf(payload.tool).present?.(payload.output);
      case "configuration":
        return namespaceOf(payload.namespace).configuration?.(
          hookContext(ctx)
        );
      case "availability": {
        const available = payload.availabilityTarget;
        const hook = available.kind === "namespace" ? namespaceOf(available.id).availability : definitionOf().tools?.find((tool) => tool.name === available.name)?.availability;
        return await hook?.(hookContext(ctx));
      }
      case "testAccount": {
        const kind = payload.kind;
        const test = definitionOf().accounts?.[kind]?.test;
        if (!test)
          throw new Error(
            `${definitionOf().id}: account kind ${kind} has no test.`
          );
        return await test(
          payload.account,
          accountTestContext(ctx)
        );
      }
      default:
        throw new Error(`Unknown extension operation ${String(payload.op)}.`);
    }
  }
  g2.__nerveExtensionInvoke = async (payload, invocation) => {
    const pending = /* @__PURE__ */ new Set();
    let ctx;
    try {
      const decoded = decode(payload);
      ctx = buildContext(decoded, invocation, pending);
      live.push(ctx);
      const value = await perform(decoded, ctx);
      while (pending.size > 0) await Promise.all([...pending]);
      return { ok: true, value: encode(value), stateful };
    } catch (error) {
      return { ok: false, error: encodeError(error), stateful };
    } finally {
      if (ctx) live.splice(live.indexOf(ctx), 1);
    }
  };
})();
