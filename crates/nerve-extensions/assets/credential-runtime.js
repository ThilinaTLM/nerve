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
  function defineCredentialProvider(definition) {
    return definition;
  }
  function credentialOperations(definition) {
    return ["signIn", "refresh", "apply", "revoke"].filter(
      (name) => typeof definition[name] === "function"
    );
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
  function defineExtension(definition) {
    return definition;
  }
  function defineNamespace(definition) {
    return definition;
  }
  function method(definition) {
    return definition;
  }
  function defineTool(definition) {
    return definition;
  }

  // crates/nerve-extensions/js/extension-api/artifacts.ts
  var MAX_STREAMED_FILE_BYTES = 100 * 1024 * 1024;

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

  // crates/nerve-extensions/js/runtime/sandbox-runtime/credential-runtime.ts
  var g2 = globalThis;
  var host = g2.host;
  delete g2.host;
  g2.__nerveExtensionApi = extension_api_exports;
  var encodeError = (error) => {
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
      ...typeof record.code === "string" ? { code: record.code } : {}
    };
  };
  var decodeError = (wire) => {
    if (EXTENSION_ERROR_CODES.includes(
      wire.code ?? ""
    ))
      return new ExtensionError(
        wire.code,
        wire.message,
        wire.fix !== void 0 ? { fix: wire.fix } : {}
      );
    const error = new Error(wire.message);
    error.name = wire.name;
    if (wire.code !== void 0) error.code = wire.code;
    return error;
  };
  var neverAborted = {
    aborted: false,
    reason: void 0,
    onabort: null,
    addEventListener() {
    },
    removeEventListener() {
    },
    dispatchEvent: () => false,
    throwIfAborted() {
    }
  };
  var providerOf = () => {
    const provider = g2.__nerveCredentialProvider;
    if (!provider)
      throw new Error("The credentials bundle did not register its provider.");
    return provider;
  };
  function buildContext(payload, invocation) {
    const call = async (method2, ...args) => {
      const reply = await host.call(
        method2,
        { token: payload.token, args: encode(args) },
        invocation
      );
      if (!reply.ok) throw decodeError(reply.error);
      return decode(reply.value);
    };
    const crypto = {
      hash: (algorithm, data) => call("crypto.hash", algorithm, data),
      hmac: (algorithm, key, data) => call("crypto.hmac", algorithm, key, data),
      randomBytes: (length) => call("crypto.randomBytes", length),
      sign: (input) => call("crypto.sign", input)
    };
    const base = {
      account: payload.account,
      secrets: payload.secrets,
      state: payload.state,
      crypto
    };
    const http = { request: (request) => call("http.request", request) };
    const notify = (method2, ...args) => {
      void call(method2, ...args).catch(() => {
      });
    };
    switch (payload.op) {
      case "signIn":
        return {
          ...base,
          http,
          signal: neverAborted,
          ui: {
            showLink: (url, instructions) => notify("ui.link", url, instructions),
            showDeviceCode: (input) => notify("ui.deviceCode", input),
            choose: (message, options) => call("ui.choose", message, options),
            askText: (message, options) => call("ui.askText", message, options),
            progress: (message) => notify("ui.progress", message),
            loopback: async (options) => {
              const listener = await call("ui.loopback", options);
              return {
                redirectUri: listener.redirectUri,
                state: listener.state,
                wait: () => call("ui.loopback.wait", listener.id)
              };
            }
          }
        };
      case "refresh":
      case "revoke":
        return { ...base, http, signal: neverAborted };
      case "apply": {
        const requested = payload.request;
        const body = requested.body ? {
          size: requested.body.size,
          digest: (algorithm) => call("body.digest", algorithm),
          bytes: () => call("body.bytes")
        } : void 0;
        return {
          ...base,
          request: {
            method: requested.method,
            url: requested.url,
            host: requested.host,
            path: requested.path,
            query: requested.query,
            headers: requested.headers,
            body
          }
        };
      }
      default:
        throw new Error(`Unknown credential operation ${String(payload.op)}.`);
    }
  }
  g2.__nerveCredentialInvoke = async (payload, invocation) => {
    try {
      const decoded = decode(payload);
      const provider = providerOf();
      if (decoded.op === "describe")
        return {
          ok: true,
          value: encode({ operations: credentialOperations(provider) })
        };
      const operation = provider[decoded.op];
      if (typeof operation !== "function")
        throw new Error(`The credential provider has no ${decoded.op}.`);
      const value = await operation(
        buildContext(decoded, invocation)
      );
      return { ok: true, value: encode(value) };
    } catch (error) {
      return { ok: false, error: encodeError(error) };
    }
  };
})();
