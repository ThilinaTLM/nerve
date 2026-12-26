{
  const before = new Set(Object.getOwnPropertyNames(globalThis));
__PRELUDE__
  const code = (error) => {
    if (error !== null && typeof error === "object" && error.code === undefined) {
      try { error.code = "BAD_REQUEST"; } catch {}
    }
    return error;
  };
  const wrap = (value) => {
    if (typeof value === "function") {
      const wrapped = function (...args) {
        let result;
        try { result = value.apply(this, args); } catch (error) { throw code(error); }
        return result && typeof result.then === "function" ? result.then(undefined, (error) => { throw code(error); }) : result;
      };
      for (const key of Object.keys(value)) wrapped[key] = wrap(value[key]);
      return wrapped;
    }
    if (value !== null && typeof value === "object" && Object.getPrototypeOf(value) === Object.prototype) {
      for (const key of Object.keys(value)) {
        try { value[key] = wrap(value[key]); } catch {}
      }
    }
    return value;
  };
  for (const name of Object.getOwnPropertyNames(globalThis)) {
    if (!before.has(name)) globalThis[name] = wrap(globalThis[name]);
  }
}