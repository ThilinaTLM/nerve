// Runs one personal extension: gives its `index.ts` the `nerve` object, keeps the state of
// its panels and turns what `render` returns into the tree of `PanelNode`s the client draws.
//
// The host calls `__main` once and never gets an answer: host calls belong to that call, so
// that code may use `nerve` at any time, not only inside a handler. `__start` loads the
// extension, `__event` starts a handler without waiting for it, and `__render` draws.
(() => {
  const send = host.call;
  let main;
  const call = (method, args) => send(method, args, main);

  // ── Errors ────────────────────────────────────────────────────────────────

  /** The message with the first line of the extension's own code that led to it. */
  function explain(error) {
    if (!(error instanceof Error)) return String(error);
    const frames = String(error.stack ?? "").matchAll(/([\w./-]+\.(?:ts|js)):(\d+)/g);
    for (const [, file, line] of frames)
      if (!file.startsWith("prelude-") && !file.startsWith("nerve:"))
        return `${error.message} (${file}:${line})`;
    return error.message;
  }
  const guarded = (run) => async (args, invocation) => {
    try {
      return await run(args, invocation);
    } catch (error) {
      throw new Error(explain(error));
    }
  };

  // ── State ─────────────────────────────────────────────────────────────────

  const raw = Symbol("raw");
  const isPlain = (value) => {
    if (typeof value !== "object" || value === null) return false;
    const prototype = Object.getPrototypeOf(value);
    return prototype === Object.prototype || prototype === Array.prototype || prototype === null;
  };
  const unwrap = (value) => (isPlain(value) ? (value[raw] ?? value) : value);

  /** `target`, telling `changed` about every write at any depth. */
  function observed(target, changed) {
    const known = new WeakMap();
    const wrap = (value) => {
      if (!isPlain(value)) return value;
      let proxy = known.get(value);
      if (!proxy) known.set(value, (proxy = new Proxy(value, handler)));
      return proxy;
    };
    const handler = {
      get: (object, key) => (key === raw ? object : wrap(Reflect.get(object, key))),
      set(object, key, value) {
        const next = unwrap(value);
        if (object[key] !== next || !(key in object)) {
          object[key] = next;
          changed();
        }
        return true;
      },
      deleteProperty(object, key) {
        if (key in object) {
          delete object[key];
          changed();
        }
        return true;
      },
    };
    return wrap(target);
  }

  // ── Components ────────────────────────────────────────────────────────────

  const element = Symbol("element");
  const make = (type, props) => ({ [element]: type, props });
  const container = (type) => (first, second) =>
    Array.isArray(first) ? make(type, { children: first }) : make(type, { ...first, children: second ?? first?.children });
  const component = (type) => (props) => make(type, props ?? {});
  const texts = (type) => (first, props) =>
    typeof first === "object" && first !== null ? make(type, first) : make(type, { ...props, text: String(first ?? "") });

  const ui = Object.freeze({
    column: container("column"),
    row: container("row"),
    text: texts("text"),
    heading: (first, props) => {
      const node = texts("text")(first, props);
      return make("text", { ...node.props, role: "heading" });
    },
    markdown: texts("markdown"),
    copy: texts("copy"),
    button: component("button"),
    iconButton: component("iconButton"),
    input: component("input"),
    textarea: component("textarea"),
    select: component("select"),
    segmented: component("segmented"),
    model: component("model"),
    switch: component("switch"),
    callout: component("callout"),
    empty: component("empty"),
    spinner: component("spinner"),
  });

  /** The handlers a component takes, by the event the client reports. */
  const HANDLERS = {
    button: { onClick: "click" },
    iconButton: { onClick: "click" },
    input: { onSubmit: "submit", onChange: "change" },
    textarea: { onSubmit: "submit", onChange: "change" },
    select: { onChange: "change" },
    segmented: { onChange: "change" },
    model: { onChange: "change" },
    switch: { onChange: "change" },
  };
  const FIELDS = new Set(["input", "textarea", "select", "segmented", "model", "switch"]);

  /** `{ provider, modelId, reasoningLevel? }`, or undefined for Nerve's default model. */
  function chosenModel(value, where) {
    if (value === undefined || value === null) return undefined;
    if (typeof value.provider === "string" && typeof value.modelId === "string")
      return { provider: value.provider, modelId: value.modelId, reasoningLevel: value.reasoningLevel ?? undefined };
    throw new Error(`${where} must be null, for Nerve's default model, or { provider, modelId, reasoningLevel }.`);
  }

  function optionList(options, type) {
    if (Array.isArray(options))
      return options.map((option) =>
        typeof option === "object" ? { value: String(option.value), label: String(option.label ?? option.value) } : { value: String(option), label: String(option) },
      );
    if (isPlain(options)) return Object.entries(options).map(([value, label]) => ({ value, label: String(label) }));
    throw new Error(`ui.${type}: options must be an object of value to label, or a list.`);
  }

  /** The plain node of what `render` returned, with its handlers put into `handlers`. */
  function build(value, path, state, handlers) {
    if (typeof value === "string" || typeof value === "number") value = ui.text(value);
    const type = value?.[element];
    if (!type) throw new Error("render must return components made with ui, such as ui.column([ … ]).");
    const { key: _, children, ...props } = value.props;
    const node = { type, key: path };
    for (const [name, prop] of Object.entries(props)) {
      const event = HANDLERS[type]?.[name];
      if (event) {
        if (prop === undefined || prop === null || prop === false) continue;
        if (typeof prop !== "function") throw new Error(`ui.${type}: ${name} must be a function.`);
        const own = handlers.get(path) ?? {};
        own[event] = prop;
        handlers.set(path, own);
      } else if (typeof prop === "function") {
        const known = Object.keys(HANDLERS[type] ?? {});
        throw new Error(`ui.${type} has no ${name}. ${known.length ? `It takes ${known.join(" and ")}.` : "It takes no functions."}`);
      } else if (prop !== undefined && prop !== null) node[name] = prop;
    }
    if (FIELDS.has(type)) {
      if (typeof node.bind !== "string" || !(node.bind in state))
        throw new Error(`ui.${type}: bind must name a key of the panel's state (${Object.keys(state).join(", ") || "it has none"}).`);
      if ("value" in node) throw new Error(`ui.${type}: the value comes from state.${node.bind}; remove value.`);
      const current = state[node.bind];
      if (type === "switch") node.value = Boolean(current);
      else if (type === "model") node.value = chosenModel(current, `ui.model: state.${node.bind}`);
      else node.value = String(current ?? "");
      if (type === "select" || type === "segmented") {
        node.options = optionList(node.options, type);
        node.label ??= node.bind;
      }
    }
    if (type === "switch") node.label ??= node.bind;
    for (const name of ["text", "label", "title", "placeholder", "description"])
      if (typeof node[name] === "number") node[name] = String(node[name]);
    for (const name of ["disabled", "busy"]) if (name in node) node[name] = Boolean(node[name]);
    if (type === "column" || type === "row") {
      const list = (Array.isArray(children) ? children : [children]).flat(Infinity);
      node.children = [];
      const used = new Set();
      // A hidden child keeps its place, so that the others keep their keys.
      list.forEach((child, index) => {
        if (child === undefined || child === null || typeof child === "boolean" || child === "") return;
        const own = child?.props?.key;
        const name = own === undefined ? String(index) : `:${own}`;
        if (used.has(name)) throw new Error(`Two components beside each other have the key "${own}".`);
        used.add(name);
        node.children.push(build(child, `${path}/${name}`, state, handlers));
      });
    }
    return node;
  }

  // ── Panels ────────────────────────────────────────────────────────────────

  const panels = new Map();
  let started = false;

  function panel(id, definition) {
    if (started) throw new Error("Register panels while index.ts loads, not later.");
    if (typeof id !== "string" || !/^[a-z][a-z0-9-]{0,63}$/.test(id))
      throw new Error(`nerve.panel: the id ${JSON.stringify(id)} must be lower-case letters, digits and hyphens.`);
    if (panels.has(id)) throw new Error(`nerve.panel: there are two panels with the id "${id}".`);
    if (typeof definition?.title !== "string" || !definition.title)
      throw new Error(`nerve.panel("${id}"): title must be a text.`);
    if (typeof definition.render !== "function")
      throw new Error(`nerve.panel("${id}"): render must be a function (ui, state) => component.`);
    const state = definition.state ?? {};
    if (!isPlain(state)) throw new Error(`nerve.panel("${id}"): state must be a plain object.`);
    let queued = false;
    const changed = () => {
      if (queued) return;
      queued = true;
      Promise.resolve().then(() => {
        queued = false;
        call("panel.changed", { panel: id });
      });
    };
    panels.set(id, { definition, state: observed(state, changed), handlers: new Map() });
  }
  function known(id) {
    const found = panels.get(id);
    if (!found) throw new Error(`There is no panel "${id}".`);
    return found;
  }
  function draw(panel) {
    const handlers = new Map();
    const tree = build(panel.definition.render(ui, panel.state), "0", panel.state, handlers);
    panel.handlers = handlers;
    return tree;
  }

  // ── The API ───────────────────────────────────────────────────────────────

  const nerve = Object.freeze({
    panel,
    model: Object.freeze({
      async complete(request) {
        if (typeof request === "string") request = { prompt: request };
        if (typeof request?.prompt !== "string") throw new Error("nerve.model.complete needs a prompt.");
        return call("model.complete", {
          prompt: request.prompt,
          system: request.system,
          maxTokens: request.maxTokens,
          model: chosenModel(request.model, "nerve.model.complete: model"),
        });
      },
    }),
  });
  const log = (level) => (...values) => {
    const text = values.map((v) => (v instanceof Error ? explain(v) : typeof v === "string" ? v : JSON.stringify(v))).join(" ");
    if (main !== undefined) call("log", { level, text }).catch(() => {});
  };
  globalThis.console = Object.freeze({
    log: log("info"),
    info: log("info"),
    debug: log("debug"),
    warn: log("warn"),
    error: log("error"),
  });

  // ── What the host calls ───────────────────────────────────────────────────

  globalThis.__main = (_, invocation) => {
    main = invocation;
    return new Promise(() => {});
  };
  globalThis.__start = guarded(async ({ entry }) => {
    const module = await import(`./${entry}`);
    if (typeof module.default !== "function")
      throw new Error(`${entry} must export a function: export default (nerve) => { … }`);
    await module.default(nerve);
    started = true;
    return [...panels].map(([id, { definition }]) => ({ id, title: definition.title, icon: definition.icon }));
  });
  globalThis.__render = guarded(({ panel }) => draw(known(panel)));
  globalThis.__event = guarded(({ panel: id, key, event, values }) => {
    const panel = known(id);
    for (const [name, value] of Object.entries(values)) panel.state[name] = value;
    // The same handlers the user saw, unless the extension was started again since.
    if (panel.handlers.size === 0) draw(panel);
    const handler = panel.handlers.get(key)?.[event];
    if (!handler) return;
    const failed = (error) => call("panel.failed", { panel: id, message: explain(error) });
    // The first part runs now; the rest goes on after the answer.
    new Promise((resolve) => resolve(handler(panel.state))).catch(failed);
  });
  delete globalThis.host;
})();
