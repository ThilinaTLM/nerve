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

  // crates/nerve-extensions/js/extensions/web-search/manifest.ts
  var import_extension_api4 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/web-search/declarations.ts
  var SEARCH_DTS_TYPES = `
interface WebHit {
  title: string;
  url: string;
  snippet: string;
  published?: string;
}`;

  // crates/nerve-extensions/js/extensions/web-search/providers/tavily.ts
  var import_extension_api2 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extensions/web-search/providers/provider.ts
  var import_extension_api = __toESM(require_extension_api(), 1);
  function httpCode(status) {
    if (status === 401) return "UNAUTHORIZED";
    if (status === 403) return "FORBIDDEN";
    if (status === 404 || status === 410) return "NOT_FOUND";
    if (status === 429) return "RATE_LIMITED";
    return status >= 500 ? "SERVER_ERROR" : "BAD_REQUEST";
  }
  function parseJson(body, provider) {
    try {
      return JSON.parse(String(body));
    } catch {
      throw new import_extension_api.ExtensionError(
        "SERVER_ERROR",
        `${provider} returned a response that is not JSON.`
      );
    }
  }

  // crates/nerve-extensions/js/extensions/web-search/providers/tavily.ts
  var ORIGIN = "https://api.tavily.com";
  var SEARCH_URL = `${ORIGIN}/search`;
  var USAGE_URL = `${ORIGIN}/usage`;
  var TEST_TIMEOUT_MS = 15e3;
  async function search(ctx, { query, limit, includeAnswer, accountField }) {
    const response = await ctx.http.request({
      url: SEARCH_URL,
      method: "POST",
      auth: { account: accountField },
      body: {
        json: { query, max_results: limit, include_answer: includeAnswer }
      },
      response: "text",
      timeoutMs: 6e4
    });
    if (!response.ok)
      throw new import_extension_api2.ExtensionError(
        httpCode(response.status),
        `Tavily API error: ${response.status} ${String(response.body)}`
      );
    const data = parseJson(response.body, "Tavily");
    return {
      ...data.answer ? { answer: data.answer } : {},
      hits: (Array.isArray(data.results) ? data.results : []).map((hit) => ({
        title: hit.title,
        url: hit.url,
        content: hit.content,
        ...hit.published_date ? { published: hit.published_date } : {}
      }))
    };
  }
  var number = (value) => typeof value === "number" && Number.isFinite(value) ? value : void 0;
  function usageSummary(data) {
    const keyLimit = number(data.key?.limit);
    const usage = keyLimit === void 0 ? number(data.account?.plan_usage) : number(data.key?.usage);
    const limit = keyLimit ?? number(data.account?.plan_limit);
    const plan = data.account?.current_plan;
    const parts = [
      ...plan ? [`${plan} plan`] : [],
      ...usage !== void 0 ? [
        `${grouped(usage)}${limit !== void 0 ? ` / ${grouped(limit)}` : ""} credits`
      ] : []
    ];
    return {
      message: parts.join(" · "),
      exhausted: usage !== void 0 && limit !== void 0 && usage >= limit
    };
  }
  var failure = (status) => {
    if (status === 401 || status === 403)
      return {
        ok: false,
        reason: "rejected",
        message: "Tavily rejected the API key.",
        fix: "Check the key at https://app.tavily.com."
      };
    return {
      ok: false,
      reason: "unreachable",
      message: `Tavily answered ${status}; the key could not be checked.`
    };
  };
  async function test(_account, ctx) {
    let response;
    try {
      response = await ctx.http.request({
        url: USAGE_URL,
        auth: { account: "searchAccount" },
        response: "text",
        timeoutMs: TEST_TIMEOUT_MS
      });
    } catch (error) {
      if (error instanceof import_extension_api2.ExtensionError && (error.code === "UNAUTHORIZED" || error.code === "FORBIDDEN"))
        return failure(error.code === "UNAUTHORIZED" ? 401 : 403);
      return {
        ok: false,
        reason: "unreachable",
        message: "Could not reach Tavily."
      };
    }
    if (!response.ok) return failure(response.status);
    let data;
    try {
      data = JSON.parse(String(response.body));
    } catch {
      return {
        ok: false,
        reason: "unreachable",
        message: "Tavily returned a response that is not JSON."
      };
    }
    const { message, exhausted } = usageSummary(data);
    if (exhausted)
      return {
        ok: false,
        reason: "restricted",
        message: `Tavily credits are used up${message ? ` (${message})` : ""}.`,
        fix: "Wait for the plan to renew or upgrade it at https://app.tavily.com."
      };
    return { ok: true, ...message ? { message } : {} };
  }
  var tavilyProvider = {
    kind: "tavily",
    account: {
      label: "Tavily account",
      fields: { name: { type: "string", label: "Name", maxLength: 128 } },
      secret: {
        label: "API key",
        help: "Get a Tavily API key at https://app.tavily.com."
      },
      auth: { scheme: "bearer" },
      origins: [ORIGIN],
      test
    },
    search
  };
  function grouped(value) {
    const [whole, fraction] = value.toFixed(3).split(".");
    const digits = fraction?.replace(/0+$/, "");
    return whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (digits ? `.${digits}` : "");
  }

  // crates/nerve-extensions/js/extensions/web-search/providers/index.ts
  var searchProviders = [tavilyProvider];
  var providerAccounts = Object.fromEntries(
    searchProviders.map((provider) => [provider.kind, provider.account])
  );
  function providerFor(kind) {
    return searchProviders.find((provider) => provider.kind === kind);
  }

  // crates/nerve-extensions/js/extensions/web-search/search-methods.ts
  var import_extension_api3 = __toESM(require_extension_api(), 1);

  // crates/nerve-extensions/js/extension-api/errors.ts
  var ExtensionError3 = class extends Error {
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
    const bad = (message) => new ExtensionError3("BAD_REQUEST", message);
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
      throw new ExtensionError3(
        "BAD_REQUEST",
        `${name} must be a non-empty string.`
      );
    return text;
  }

  // crates/nerve-extensions/js/extensions/web-search/search-methods.ts
  var SEARCH_ACCOUNT_FIELD = "searchAccount";
  var SNIPPET_MAX_CHARS = 300;
  function snippet(value) {
    if (typeof value !== "string") return void 0;
    const normalized = value.replace(/\s+/g, " ").trim();
    if (normalized.length === 0) return void 0;
    return normalized.length <= SNIPPET_MAX_CHARS ? normalized : `${normalized.slice(0, SNIPPET_MAX_CHARS - 1)}…`;
  }
  async function runSearch(ctx, query, limit, includeAnswer) {
    const account = await ctx.accounts.selected(SEARCH_ACCOUNT_FIELD);
    if (!account)
      throw new import_extension_api3.ExtensionError(
        "DENIED",
        "search.web: no search account is selected.",
        {
          fix: "Ask the user to choose one with a saved API key in Settings → Extensions → Web Search."
        }
      );
    const provider = providerFor(account.kind);
    if (!provider)
      throw new import_extension_api3.ExtensionError(
        "DENIED",
        `search.web: no search provider for accounts of kind '${account.kind}'.`
      );
    return await provider.search(ctx, {
      query,
      limit,
      includeAnswer,
      accountField: SEARCH_ACCOUNT_FIELD
    });
  }
  var searchMethods = {
    web: (0, import_extension_api3.method)({
      risk: "external_read",
      signature: "/** Web search; limit default 5, max 20. */ web(query: string | { query: string; limit?: number }): Promise<WebHit[]>",
      // A bound tool passes `max_results`; a script passes `limit`.
      parse: (args) => {
        const options = parseOptions("search.web", args, {
          bare: "query",
          options: ["query", "limit", "max_results"]
        });
        const requested = options.limit ?? options.max_results;
        return {
          query: nonEmptyString(options.query, "query"),
          limit: typeof requested === "number" && Number.isFinite(requested) ? Math.min(20, Math.max(1, Math.floor(requested))) : 5
        };
      },
      authorize: ({ query }) => ({ targets: [], summary: query }),
      resource: () => "the search provider",
      async run(_session, { query, limit }, ctx) {
        const { hits } = await runSearch(ctx, query, limit, false);
        return hits.map((hit) => ({
          title: hit.title,
          url: hit.url,
          snippet: snippet(hit.content) ?? "",
          ...hit.published ? { published: hit.published } : {}
        }));
      }
    })
  };
  var webSearchTool = {
    parse: (args) => searchMethods.web.parse([args]),
    authorize: ({ query }) => ({
      operation: "search.web",
      targets: [],
      summary: query
    }),
    async run({ query, limit }, ctx) {
      const { answer, hits } = await runSearch(ctx, query, limit, true);
      return {
        query,
        ...answer ? { answer } : {},
        results: hits.map(({ title, url, content }) => ({ title, url, content }))
      };
    },
    /** The text the agent reads, and the links the transcript lists (snippets bounded). */
    present(output) {
      const lines = [];
      if (output.answer) lines.push(`**Answer:** ${output.answer}`, "");
      for (const result of output.results)
        lines.push(`### ${result.title}`, result.url, "", result.content, "");
      return {
        text: lines.join("\n").trimEnd(),
        details: {
          query: output.query,
          ...output.answer ? { answer: output.answer } : {}
        },
        sections: {
          results: output.results.map((result) => ({
            title: result.title,
            url: result.url,
            ...snippet(result.content) ? { snippet: snippet(result.content) } : {}
          }))
        }
      };
    }
  };

  // crates/nerve-extensions/js/extensions/web-search/manifest.ts
  var webSearchExtension = (0, import_extension_api4.defineExtension)({
    id: "web-search",
    name: "Web Search",
    description: "Search the web with your own search provider account.",
    icon: "icon.svg",
    enabledByDefault: false,
    accounts: providerAccounts,
    settings: {
      version: 1,
      fields: {
        [SEARCH_ACCOUNT_FIELD]: {
          type: "account",
          kind: searchProviders.map((provider) => provider.kind),
          label: "Search account",
          description: "The account web searches run with."
        }
      }
    },
    permissions: {
      network: searchProviders.flatMap(
        (provider) => provider.account.origins ?? []
      )
    },
    namespaces: [
      (0, import_extension_api4.defineNamespace)({
        id: "search",
        label: "Search",
        summary: "web search",
        rules: ["`search.web` needs a search account, else `DENIED`."],
        methods: searchMethods,
        types: SEARCH_DTS_TYPES
      })
    ],
    tools: [
      (0, import_extension_api4.defineTool)({
        name: "web_search",
        label: "Web search",
        description: "Search the web.",
        parameters: {
          type: "object",
          properties: {
            query: { type: "string" },
            max_results: { type: "number", minimum: 1, maximum: 20, default: 5 }
          },
          required: ["query"],
          additionalProperties: false
        },
        risk: "external_read",
        ...webSearchTool,
        view: {
          header: { argument: "query" },
          meta: ["max_results"],
          sections: [{ id: "results", type: "links" }]
        },
        requires: { account: SEARCH_ACCOUNT_FIELD }
      })
    ]
  });

  // crates/nerve-extensions/js/extensions/web-search/bundle.ts
  globalThis.__nerveExtension = webSearchExtension;
})();
