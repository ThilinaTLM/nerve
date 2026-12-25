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

  // crates/nerve-extensions/js/extensions/imagegen/manifest.ts
  var import_extension_api2 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/imagegen/backends.ts
  var OPENAI_CODEX_LEGACY_MODEL = "gpt-image-2.5-flare";
  var OPENAI_CODEX_QUALITIES = [
    "auto",
    "low",
    "medium",
    "high",
    "xhigh",
    "max"
  ];
  var OPENAI_CODEX_BACKGROUNDS = [
    "auto",
    "opaque",
    "transparent"
  ];
  var DEFAULTS = { quality: "auto", size: "auto", background: "auto" };
  function selectionOf(value) {
    const record = value !== null && typeof value === "object" ? value : void 0;
    return record && typeof record.provider === "string" && typeof record.modelId === "string" ? { provider: record.provider, modelId: record.modelId } : void 0;
  }
  function imagegenSettingsOf(ctx) {
    const text = (key) => {
      const value = ctx.settings.get(key);
      return typeof value === "string" && value ? value : DEFAULTS[key];
    };
    return {
      model: selectionOf(ctx.settings.get("model")),
      quality: text("quality"),
      size: text("size"),
      background: text("background")
    };
  }
  function assertOpenAiCodexSize(size) {
    const text = typeof size === "string" ? size.trim() : "";
    const match = /^(\d+)x(\d+)$/.exec(text);
    if (text === "auto") return text;
    const hint = 'size must be "auto" or "<width>x<height>": multiples of 16, long edge up to 3840, ratio at most 3:1, 655360 to 8294400 pixels (for example "1536x1024").';
    if (!match) throw new Error(hint);
    const width = Number(match[1]);
    const height = Number(match[2]);
    const pixels = width * height;
    if (!width || !height || width % 16 !== 0 || height % 16 !== 0 || Math.max(width, height) > 3840 || Math.max(width, height) / Math.min(width, height) > 3 || pixels < 655360 || pixels > 8294400)
      throw new Error(hint);
    return text;
  }
  function oneOf(name, value, allowed) {
    if (typeof value !== "string" || !allowed.includes(value))
      throw new Error(`${name} must be one of: ${allowed.join(", ")}.`);
    return value;
  }
  function assertCallOptions(call) {
    if (call.size !== void 0) assertOpenAiCodexSize(call.size);
    const extra = call.backendOptions ?? {};
    const unknown = Object.keys(extra).filter(
      (key) => key !== "quality" && key !== "background"
    );
    if (unknown.length > 0)
      throw new Error(
        `backendOptions.${unknown[0]} is not an option of openai-codex; valid: quality, background.`
      );
    if (extra.quality !== void 0)
      oneOf("backendOptions.quality", extra.quality, OPENAI_CODEX_QUALITIES);
    if (extra.background !== void 0)
      oneOf(
        "backendOptions.background",
        extra.background,
        OPENAI_CODEX_BACKGROUNDS
      );
  }
  function describeBackend(settings) {
    if (!settings.model) return "No image model is selected in the settings.";
    return `Configured model: ${settings.model.provider}/${settings.model.modelId}, defaults quality ${settings.quality}, size ${settings.size}, background ${settings.background}. backendOptions: { quality?: ${OPENAI_CODEX_QUALITIES.map((value) => `"${value}"`).join(" | ")}; background?: ${OPENAI_CODEX_BACKGROUNDS.map((value) => `"${value}"`).join(" | ")} }.`;
  }

  // crates/nerve-extensions/js/extensions/imagegen/imagegen-methods.ts
  var import_extension_api = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extension-api/errors.ts
  function isArtifactName(name) {
    return /^[\p{L}\p{N}_][\p{L}\p{N} ._-]{0,127}$/u.test(name) && !name.endsWith(" ");
  }
  var ExtensionError = class extends Error {
    /** `options.fix` becomes `fix`; `options.cause` is the underlying error. */
    constructor(code, message, options2 = {}) {
      super(
        message,
        options2.cause === void 0 ? void 0 : { cause: options2.cause }
      );
      /** Which kind of failure; see `EXTENSION_ERROR_CODES`. */
      __publicField(this, "code");
      /** What the user must do about it. */
      __publicField(this, "fix");
      this.name = "ExtensionError";
      this.code = code;
      if (options2.fix !== void 0) this.fix = options2.fix;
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
    let options2;
    if (first === void 0 || first === null) options2 = {};
    else if (typeof first === "string" || typeof first === "number") {
      if (!spec.bare)
        throw bad(
          `${method2} takes an options object: { ${spec.options.join(", ")} }.`
        );
      options2 = { [spec.bare]: String(first) };
    } else if (typeof first === "object" && !Array.isArray(first))
      options2 = first;
    else throw bad(`${method2} takes an options object.`);
    const unknown = Object.keys(options2).filter(
      (key) => !spec.options.includes(key)
    );
    if (unknown.length > 0)
      throw bad(
        `${method2} has no option '${unknown[0]}'; valid options: ${spec.options.join(", ")}.`
      );
    return options2;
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

  // crates/nerve-extensions/js/extensions/imagegen/imagegen-methods.ts
  var MAX_PROMPT_CHARS = 32e3;
  var MAX_INPUTS = 8;
  var IMAGEGEN_FIX = "Ask the user to choose an image model in Settings → Extensions → Image generation.";
  function artifactNameOf2(value) {
    const name = typeof value === "string" && value.startsWith("artifact:") ? value.slice("artifact:".length) : value;
    if (typeof name !== "string" || !isArtifactName(name))
      throw new import_extension_api.ExtensionError(
        "BAD_REQUEST",
        `Invalid artifact name ${JSON.stringify(name)}: use 1-128 letters, digits, spaces, '.', '_' or '-' (no folders, no leading dot).`
      );
    return name;
  }
  var imagegenMethods = {
    generate: (0, import_extension_api.method)({
      risk: "external_write",
      signature: `/** Generates one image with the configured backend and returns it as an artifact handle (PNG, JPEG or WebP; the extension follows the data). size: "auto" or "<width>x<height>". Spends the user's credit: do not call it in loops. */ generate(options: { prompt: string; size?: string; name?: string; inputs?: FileHandle[]; backendOptions?: Record<string, string> }): Promise<FileHandle>`,
      parse: (args) => {
        const options2 = parseOptions("imagegen.generate", args, {
          options: ["prompt", "size", "name", "inputs", "backendOptions"]
        });
        const bad = (message) => new import_extension_api.ExtensionError("BAD_REQUEST", message);
        const prompt = nonEmptyString(options2.prompt, "prompt");
        if (prompt.length > MAX_PROMPT_CHARS)
          throw bad(`prompt must not exceed ${MAX_PROMPT_CHARS} characters.`);
        if (options2.size !== void 0 && typeof options2.size !== "string")
          throw bad('size must be a string such as "1536x1024" or "auto".');
        const inputs = options2.inputs ?? [];
        if (!Array.isArray(inputs) || inputs.length > MAX_INPUTS || inputs.some((input) => typeof input !== "string" || !input.trim()))
          throw bad(
            `inputs must be an array of at most ${MAX_INPUTS} file handles.`
          );
        const extra = options2.backendOptions;
        if (extra !== void 0 && (typeof extra !== "object" || extra === null || Array.isArray(extra)))
          throw bad("backendOptions must be an object.");
        const call = {
          prompt,
          size: options2.size,
          name: options2.name === void 0 ? void 0 : artifactNameOf2(options2.name),
          inputs,
          backendOptions: extra
        };
        assertCallOptions(call);
        return call;
      },
      authorize: ({ prompt, inputs }) => [
        {
          targets: [],
          summary: prompt.length > 80 ? `${prompt.slice(0, 77)}...` : prompt
        },
        // Workspace files used as references are checked as reads; artifacts are the run's own files.
        ...inputs.filter((input) => !input.startsWith("artifact:")).map((path) => ({ toolName: "read", args: { path }, summary: path }))
      ],
      resource: () => "the image backend",
      async run(_session, { prompt, size, name, inputs, backendOptions }, ctx) {
        const image = ctx.models.image;
        const settings = imagegenSettingsOf(ctx);
        if (!image || !settings.model)
          throw new import_extension_api.ExtensionError("DENIED", "No image model is selected.", {
            fix: IMAGEGEN_FIX
          });
        const extra = backendOptions ?? {};
        const { images } = await image.generate({
          model: settings.model,
          prompt,
          inputs,
          size: size ?? settings.size,
          quality: extra.quality ?? settings.quality,
          background: extra.background ?? settings.background,
          artifact: name ? { name } : { baseName: "image" }
        });
        const first = images[0];
        if (!first)
          throw new import_extension_api.ExtensionError(
            "SERVER_ERROR",
            "The image backend returned no images."
          );
        return first.artifact.handle;
      }
    })
  };

  // crates/nerve-extensions/js/extensions/imagegen/manifest.ts
  var options = (values) => values.map((value) => ({ value, label: value }));
  function foldImageModel(settings) {
    const { backend, model, ...rest } = settings;
    if (typeof backend !== "string" && typeof model !== "string") return rest;
    return {
      ...rest,
      model: {
        provider: typeof backend === "string" ? backend : "openai-codex",
        modelId: typeof model === "string" ? model : OPENAI_CODEX_LEGACY_MODEL
      }
    };
  }
  var imagegenExtension = (0, import_extension_api2.defineExtension)({
    id: "imagegen",
    name: "Image generation",
    description: "Generate images from a text prompt.",
    icon: "image-plus",
    enabledByDefault: false,
    settings: {
      version: 2,
      fields: {
        model: {
          type: "imageModel",
          label: "Model",
          description: "The image model that generates images."
        },
        quality: {
          type: "enum",
          label: "Quality",
          description: "Default quality; a call can override it.",
          default: "auto",
          options: options(OPENAI_CODEX_QUALITIES)
        },
        size: {
          type: "string",
          label: "Size",
          description: '"auto" or width x height (multiples of 16, long edge up to 3840, ratio at most 3:1, 0.65 to 8.3 megapixels).',
          format: "text",
          default: "auto",
          placeholder: "auto",
          maxLength: 16,
          advanced: true
        },
        background: {
          type: "enum",
          label: "Background",
          default: "auto",
          options: options(OPENAI_CODEX_BACKGROUNDS),
          advanced: true
        }
      },
      // Version 1 chose the backend and model with two enums.
      migrations: { 2: foldImageModel }
    },
    permissions: { models: ["image"] },
    namespaces: [
      (0, import_extension_api2.defineNamespace)({
        id: "imagegen",
        label: "Image generation",
        summary: "generate an image from a prompt (spends the user's credit)",
        configuration: (ctx) => describeBackend(imagegenSettingsOf(ctx)),
        availability: async (ctx) => {
          const { model } = imagegenSettingsOf(ctx);
          return model && await ctx.models.image?.ready({ model }) ? { available: true } : {
            available: false,
            reason: model ? "The selected image model is not available; its provider may need sign-in." : "No image model is selected.",
            fix: IMAGEGEN_FIX
          };
        },
        methods: imagegenMethods,
        types: "",
        docs: [
          {
            id: "imagegen/generate",
            whenToRead: "before generating images or chaining them into pages",
            file: "docs/imagegen.md"
          }
        ]
      })
    ]
  });

  // crates/nerve-extensions/js/extensions/imagegen/bundle.ts
  globalThis.__nerveExtension = imagegenExtension;
})();
