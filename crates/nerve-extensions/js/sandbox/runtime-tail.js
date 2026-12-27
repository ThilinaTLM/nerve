
  // Bytes cross the JSON bridge as base64 and regexes as source + flags.
  const fromBridge = (result) => typeof result === "string" ? result : b64decode(result.data);
  const toBridge = (data, method) => {
    if (typeof data === "string") return { text: data };
    if (data instanceof ArrayBuffer) return { base64: b64encode(new Uint8Array(data)) };
    if (ArrayBuffer.isView(data)) return { base64: b64encode(new Uint8Array(data.buffer, data.byteOffset, data.byteLength)) };
    throw new TypeError(method + ": data must be a string, Uint8Array or ArrayBuffer");
  };
  const withOptions = (options, map) => options !== null && typeof options === "object" && !Array.isArray(options) ? map(options) : options;
  const bridgeEdits = (edits, label) => Array.isArray(edits)
    ? edits.map((edit, index) => {
      if (edit && typeof edit.replacement === "function") {
        const error = new TypeError(label + ": edits[" + index + "].replacement must be a string. For a computed replacement use transform: (text) => text.replace(pattern, fn).");
        error.code = "BAD_REQUEST";
        throw error;
      }
      return edit && edit.pattern instanceof RegExp
        ? { ...edit, pattern: edit.pattern.source, flags: edit.flags ?? edit.pattern.flags }
        : edit;
    })
    : edits;
  // An edit result prints as its match counts and line counts per file; the diff is result.diff.
  const editSummary = (result) => {
    if (result === null || typeof result !== "object" || !Array.isArray(result.files)) return result;
    const lines = result.files.map((file) => file.path
      + (file.changed ? " +" + file.added + " -" + file.removed : " unchanged")
      + (result.counted === false ? "" : ": " + file.edits.map((edit) => "[" + edit.index + "] " + edit.matches).join(", ")));
    if (lines.length === 0) lines.push("no file changed");
    // result.files has every file; the printed form stops at a screenful.
    if (lines.length > FILES_CAP) lines.splice(FILES_CAP, lines.length, "[+" + (lines.length - FILES_CAP) + " more files: result.files]");
    // A dry run is a preview, so it prints what would change.
    if (result.dryRun && result.diff) lines.push(result.diff);
    delete result.counted;
    return Object.defineProperty(result, "toString", { value: () => lines.join("\n") });
  };
  for (const [namespace, label] of [[files, "files"], [artifacts, "artifacts"]]) {
    const read = namespace.read, write = namespace.write, edit = namespace.edit;
    namespace.read = async (...args) => fromBridge(await read(...args));
    namespace.write = (options, ...rest) => write(withOptions(options, (o) => ({ ...o, data: toBridge(o.data, label + ".write") })), ...rest);
    namespace.edit = async (options, ...rest) => {
      // transform runs here: the host hands over the files' text, then writes what the function returned, all or nothing.
      if (label === "files" && options !== null && typeof options === "object" && typeof options.transform === "function") {
        const { transform, dryRun, ...target } = options;
        const { staged } = await edit({ ...target, stage: true });
        const contents = [];
        for (const file of staged) {
          const text = await transform(file.text, file.path);
          if (text === undefined || text === file.text) continue;
          contents.push({ path: file.path, text, version: file.version });
        }
        return editSummary(await edit({ contents, dryRun }));
      }
      return editSummary(await edit(withOptions(options, (o) => ({ ...o, edits: bridgeEdits(o.edits, label + ".edit") })), ...rest));
    };
  }
  if (typeof launches !== "undefined") for (const method of ["start", "restart", "logs"]) {
    const original = launches[method];
    launches[method] = (options, ...rest) => original(withOptions(options, (o) => o.waitFor instanceof RegExp ? { ...o, waitFor: { source: o.waitFor.source, flags: o.waitFor.flags } } : o), ...rest);
  }

  // image(handle).resize(...).crop(...).png() | .jpeg(...) then .info() / .save(name); work happens host-side.
  const imageHost = globalThis.image;
  globalThis.image = (file) => {
    const ops = {};
    const chain = {
      resize: (options) => { ops.resize = options; return chain; },
      crop: (options) => { ops.crop = options; return chain; },
      png: () => { ops.format = "png"; delete ops.quality; return chain; },
      jpeg: (options) => { ops.format = "jpeg"; if (options && options.quality !== undefined) ops.quality = options.quality; return chain; },
      info: () => imageHost.info({ file, ops }),
      save: (name) => imageHost.save({ file, ops, name }),
    };
    return chain;
  };

  // A misspelled method fails with the valid names instead of "not a function".
  const guard = (path, target) => new Proxy(target, {
    get(object, key) {
      if (typeof key !== "string" || key in object) {
        const value = object[key];
        return value && typeof value === "object" ? guard(path + "." + key, value) : value;
      }
      if (key === "then" || key === "toJSON") return undefined;
      // web.search when the method is search.web: namespaces follow availability, so the words can come the other way round.
      const other = path.includes(".") ? undefined : globalThis[key];
      const swapped = other !== null && typeof other === "object" && path in other ? " Did you mean " + key + "." + path + "?" : "";
      const error = new TypeError(path + "." + key + " does not exist." + swapped + " Available: " + Object.keys(object).join(", ") + ".");
      error.code = "BAD_REQUEST";
      throw error;
    },
  });
  for (const name of __GUARDED__) {
    globalThis[name] = guard(name, globalThis[name]);
  }
