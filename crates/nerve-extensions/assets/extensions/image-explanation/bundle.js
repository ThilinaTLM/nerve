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

  // crates/nerve-extensions/js/extensions/image-explanation/manifest.ts
  var import_extension_api2 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/image-explanation/explain-image.ts
  var import_extension_api = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extension-api/errors.ts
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
  function nonEmptyString(value, name) {
    const text = typeof value === "number" ? String(value) : typeof value === "string" ? value.trim() : "";
    if (!text)
      throw new ExtensionError(
        "BAD_REQUEST",
        `${name} must be a non-empty string.`
      );
    return text;
  }

  // crates/nerve-extensions/js/extensions/image-explanation/explain-image.ts
  var FIX = "Ask the user to choose an image-capable model in Settings → Extensions → Image explanation.";
  function parse(args) {
    const path = nonEmptyString(args.path, "path");
    if (args.prompt === void 0) return { path };
    return { path, prompt: nonEmptyString(args.prompt, "prompt") };
  }
  var selectedModel = (ctx) => ctx.settings.get("model");
  async function run(input, ctx) {
    const vision = ctx.models.vision;
    const model = selectedModel(ctx);
    if (!vision || !model)
      throw new import_extension_api.ExtensionError(
        "DENIED",
        "explain_image: no image-capable model is selected.",
        { fix: FIX }
      );
    const { text } = await vision.explain({
      model,
      image: input.path,
      ...input.prompt ? { prompt: input.prompt } : {},
      progress: { thinking: "thinking", text: "explanation" }
    });
    const explanation = text.trim();
    if (!explanation)
      throw new import_extension_api.ExtensionError(
        "SERVER_ERROR",
        "The configured vision model returned no explanation."
      );
    return explanation;
  }
  var explainImageTool = (0, import_extension_api.defineTool)({
    name: "explain_image",
    label: "Image explanation",
    description: "Describe an image in detail using the configured vision model; use when you can't view the image directly.",
    parameters: {
      type: "object",
      properties: {
        path: { type: "string", minLength: 1 },
        prompt: {
          type: "string",
          description: "What to focus on.",
          minLength: 1
        }
      },
      required: ["path"],
      additionalProperties: false
    },
    // Reads one file and sends it to the model the user selected, through a
    // provider already configured for the agent: a read, like the agent's own model calls.
    risk: "read",
    parse,
    // The file is read under the same rules as the `read` tool.
    authorize: ({ path }) => ({
      toolName: "read",
      args: { path },
      summary: path
    }),
    run,
    present: (explanation) => ({
      text: explanation,
      sections: { explanation }
    }),
    availability: async (ctx) => await ctx.models.vision?.ready({ model: selectedModel(ctx) }) ? { available: true } : {
      available: false,
      reason: "No usable image-capable model is selected.",
      fix: FIX
    },
    view: {
      header: { argument: "path", format: "path" },
      meta: ["prompt"],
      sections: [
        { id: "thinking", type: "text", label: "Thinking", live: "transient" },
        {
          id: "explanation",
          type: "markdown",
          label: "Explanation",
          live: "stream"
        }
      ]
    }
  });

  // crates/nerve-extensions/js/extensions/image-explanation/manifest.ts
  function foldThinkingLevel(settings) {
    const { thinkingLevel, ...rest } = settings;
    const model = rest.model;
    if (typeof thinkingLevel === "string" && model !== null && typeof model === "object" && !Array.isArray(model))
      return { ...rest, model: { ...model, reasoningLevel: thinkingLevel } };
    return rest;
  }
  var imageExplanationExtension = (0, import_extension_api2.defineExtension)({
    id: "image-explanation",
    name: "Image explanation",
    description: "Let text-only models understand images through a vision model.",
    icon: "eye",
    enabledByDefault: false,
    settings: {
      version: 2,
      fields: {
        model: {
          type: "model",
          capability: "vision",
          reasoning: true,
          label: "Model",
          description: "The image-capable model that explains images."
        }
      },
      // Version 1 kept the reasoning level in its own `thinkingLevel` field.
      migrations: { 2: foldThinkingLevel }
    },
    permissions: { models: ["vision"] },
    namespaces: [],
    tools: [explainImageTool]
  });

  // crates/nerve-extensions/js/extensions/image-explanation/bundle.ts
  globalThis.__nerveExtension = imageExplanationExtension;
})();
