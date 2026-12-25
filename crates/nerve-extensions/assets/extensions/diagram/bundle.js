(() => {
  var __create = Object.create;
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __getProtoOf = Object.getPrototypeOf;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __defNormalProp = (obj, key, value) => key in obj ? __defProp(obj, key, { enumerable: true, configurable: true, writable: true, value }) : obj[key] = value;
  var __commonJS = (cb, mod) => function __require() {
    try {
      return mod || (0, cb[__getOwnPropNames(cb)[0]])((mod = { exports: {} }).exports, mod), mod.exports;
    } catch (e) {
      throw mod = 0, e;
    }
  };
  var __copyProps = (to, from, except, desc) => {
    if (from && typeof from === "object" || typeof from === "function") {
      for (let key of __getOwnPropNames(from))
        if (!__hasOwnProp.call(to, key) && key !== except)
          __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
    }
    return to;
  };
  var __toESM = (mod, isNodeMode, target) => (target = mod != null ? __create(__getProtoOf(mod)) : {}, __copyProps(
    // If the importer is in node compatibility mode or this is not an ESM
    // file that has been converted to a CommonJS file using a Babel-
    // compatible transform (i.e. "__esModule" has not been set), then set
    // "default" to the CommonJS "module.exports" for node compatibility.
    isNodeMode || !mod || !mod.__esModule ? __defProp(target, "default", { value: mod, enumerable: true }) : target,
    mod
  ));
  var __publicField = (obj, key, value) => __defNormalProp(obj, typeof key !== "symbol" ? key + "" : key, value);

  // nerve:extension-api
  var require_extension_api = __commonJS({
    "nerve:extension-api"(exports, module) {
      module.exports = globalThis.__nerveExtensionApi;
    }
  });

  // crates/nerve-extensions/js/extensions/diagram/manifest.ts
  var import_extension_api3 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extension-api/errors.ts
  function isArtifactName(name) {
    return /^[\p{L}\p{N}_][\p{L}\p{N} ._-]{0,127}$/u.test(name) && !name.endsWith(" ");
  }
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

  // crates/nerve-extensions/js/extension-api/artifacts.ts
  var MAX_STREAMED_FILE_BYTES = 100 * 1024 * 1024;

  // crates/nerve-extensions/js/extension-api/options.ts
  function parseOptions(method2, args, spec) {
    const bad = (message) => new ExtensionError("BAD_REQUEST", message);
    if (args.length > 1)
      throw bad(
        `${method2} takes one argument (${spec.bare ? `a ${spec.bare} string or ` : ""}an options object), got ${args.length}.`
      );
    const [first] = args;
    let options;
    if (first === void 0 || first === null) options = {};
    else if (typeof first === "string" || typeof first === "number") {
      if (!spec.bare)
        throw bad(
          `${method2} takes an options object: { ${spec.options.join(", ")} }.`
        );
      options = { [spec.bare]: String(first) };
    } else if (typeof first === "object" && !Array.isArray(first))
      options = first;
    else throw bad(`${method2} takes an options object.`);
    const unknown = Object.keys(options).filter(
      (key) => !spec.options.includes(key)
    );
    if (unknown.length > 0)
      throw bad(
        `${method2} has no option '${unknown[0]}'; valid options: ${spec.options.join(", ")}.`
      );
    return options;
  }
  function nonEmptyString(value, name) {
    const text = typeof value === "number" ? String(value) : typeof value === "string" ? value.trim() : "";
    if (!text)
      throw new ExtensionError(
        "BAD_REQUEST",
        `${name} must be a non-empty string.`
      );
    return text;
  }

  // crates/nerve-extensions/js/extension-api/host.ts
  function defineHostExtension(definition) {
    return definition;
  }

  // crates/nerve-extensions/js/extensions/diagram/diagram-methods.ts
  var import_extension_api2 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/diagram/kroki-export.ts
  var import_extension_api = __toESM(require_extension_api(), 1);
  var MAX_RESPONSE_BYTES = 5 * 1024 * 1024;
  var PNG_SIGNATURE = [137, 80, 78, 71, 13, 10, 26, 10];
  var KROKI_DIAGRAM_TYPE = /^[a-z][a-z0-9-]{0,63}$/;
  function replaceTags(text) {
    let out = "";
    let position = 0;
    for (; ; ) {
      const open = text.indexOf("<", position);
      const close = open < 0 ? -1 : text.indexOf(">", open);
      if (close < 0) return out + text.slice(position);
      out += `${text.slice(position, open)} `;
      position = close + 1;
    }
  }
  function diagnosticOf(body, source) {
    if (!(body instanceof Uint8Array) || PNG_SIGNATURE.every((byte, index) => body[index] === byte))
      return "";
    const text = new TextDecoder().decode(body.subarray(0, 4 * 1024));
    return replaceTags(text.replaceAll(source, "[diagram source omitted]")).replace(/\p{Cc}/gu, " ").replace(/\s+/g, " ").trim().slice(0, 512);
  }
  async function fetchKrokiDiagram(ctx, options) {
    const { url, diagramType, source } = options;
    const response = await ctx.http.request({
      url,
      method: "POST",
      body: {
        json: {
          diagram_source: source,
          diagram_type: diagramType,
          output_format: "png"
        }
      },
      response: "bytes",
      maxBytes: MAX_RESPONSE_BYTES,
      timeoutMs: 6e4
    });
    if (!response.ok) {
      const diagnostic = diagnosticOf(response.body, source);
      const hint = /unsupported output format/i.test(diagnostic) ? ` ${diagramType} cannot render PNG; use a PNG-capable engine such as mermaid, plantuml or graphviz.` : "";
      throw new import_extension_api.ExtensionError(
        response.status >= 500 ? "SERVER_ERROR" : "BAD_REQUEST",
        `Kroki returned HTTP ${response.status}${diagnostic ? `: ${diagnostic}` : " (no text diagnostic)."}${hint}`
      );
    }
    if (response.headers["content-type"]?.split(";", 1)[0]?.trim().toLowerCase() !== "image/png")
      throw new import_extension_api.ExtensionError("SERVER_ERROR", "Kroki did not return image/png.");
    const data = response.body;
    if (!data.byteLength)
      throw new import_extension_api.ExtensionError(
        "SERVER_ERROR",
        "Kroki returned an empty diagram."
      );
    if (!PNG_SIGNATURE.every((byte, index) => data[index] === byte))
      throw new import_extension_api.ExtensionError(
        "SERVER_ERROR",
        "Kroki returned invalid PNG data."
      );
    return data;
  }

  // crates/nerve-extensions/js/extensions/diagram/diagram-methods.ts
  var MAX_SOURCE_BYTES = 128 * 1024;
  var PIE_COLORS = [
    "#2563eb",
    "#ea580c",
    "#16a34a",
    "#9333ea",
    "#dc2626",
    "#0891b2",
    "#ca8a04",
    "#db2777"
  ];
  var PIE_INIT = `%%{init: {"themeVariables": {${PIE_COLORS.map(
    (color, index) => `"pie${index + 1}": "${color}"`
  ).join(", ")}, "pieOuterStrokeWidth": "1px"}}}%%
`;
  function withMermaidDefaults(type, source) {
    if (type !== "mermaid" || source.includes("%%{init")) return source;
    const first = source.split("\n").map((line) => line.trim()).find((line) => line && !line.startsWith("%%"));
    return first && /^pie\b/.test(first) ? PIE_INIT + source : source;
  }
  var diagramMethods = {
    render: (0, import_extension_api2.method)({
      risk: "external_read",
      signature: "/** PNG-capable Kroki engine such as mermaid, plantuml or graphviz; returns a PNG artifact handle. */ render(options: { type: string; source: string; name?: string }): Promise<FileHandle>",
      parse: (args) => {
        const options = parseOptions("diagram.render", args, {
          options: ["type", "source", "name"]
        });
        const source = nonEmptyString(options.source, "source");
        if (new TextEncoder().encode(source).byteLength > MAX_SOURCE_BYTES)
          throw new import_extension_api2.ExtensionError(
            "BAD_REQUEST",
            `source must not exceed ${MAX_SOURCE_BYTES} UTF-8 bytes.`
          );
        const type = nonEmptyString(options.type, "type");
        if (!KROKI_DIAGRAM_TYPE.test(type))
          throw new import_extension_api2.ExtensionError(
            "BAD_REQUEST",
            `type must be a Kroki engine name such as mermaid, plantuml or graphviz.`
          );
        const name = options.name;
        if (name !== void 0 && !(typeof name === "string" && isArtifactName(name)))
          throw new import_extension_api2.ExtensionError(
            "BAD_REQUEST",
            `Invalid artifact name ${JSON.stringify(name)}: use 1-128 letters, digits, spaces, '.', '_' or '-' (no folders, no leading dot).`
          );
        return { type, source, name };
      },
      authorize: ({ type }) => ({ targets: [], summary: type }),
      resource: () => "the Kroki server",
      async run(_session, { type, source, name }, ctx) {
        const url = ctx.settings.get("server");
        if (!url)
          throw new import_extension_api2.ExtensionError(
            "BAD_REQUEST",
            "No Kroki server is configured.",
            {
              fix: "Ask the user to set one in Settings → Extensions → Diagrams."
            }
          );
        const bytes = await fetchKrokiDiagram(ctx, {
          url,
          diagramType: type,
          source: withMermaidDefaults(type, source)
        });
        const artifact = await ctx.artifacts.write(
          name ?? await ctx.artifacts.freshName("diagram", ".png"),
          bytes,
          "image/png"
        );
        return artifact.handle;
      }
    })
  };

  // crates/nerve-extensions/js/extensions/diagram/manifest.ts
  var diagramExtension = defineHostExtension({
    id: "diagram",
    name: "Diagrams",
    description: "Render Mermaid, PlantUML, Graphviz and other PNG-capable diagrams with Kroki.",
    icon: "workflow",
    enabledByDefault: true,
    settings: {
      version: 1,
      fields: {
        server: {
          type: "string",
          label: "Kroki server",
          description: "Diagram source is sent to this server. The public default is shared.",
          format: "url",
          default: "https://kroki.io/",
          placeholder: "https://kroki.io/"
        }
      }
    },
    // The Kroki server the user configured; it may be on a private network.
    permissions: { network: ["{settings.server}"] },
    // Declared by the extension; the host fills `{{limit:diagram.source}}` in docs and rules.
    limits: { "diagram.source": MAX_SOURCE_BYTES },
    namespaces: [
      (0, import_extension_api3.defineNamespace)({
        id: "diagram",
        label: "Diagrams",
        summary: "Kroki: mermaid, plantuml, graphviz… to PNG",
        methods: diagramMethods,
        types: "",
        docs: [
          {
            id: "diagram/render",
            whenToRead: "before rendering a diagram that goes on a page or slide",
            file: "docs/diagrams.md"
          }
        ]
      })
    ]
  });

  // crates/nerve-extensions/js/extensions/diagram/bundle.ts
  globalThis.__nerveExtension = diagramExtension;
})();
