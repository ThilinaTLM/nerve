(() => {
  const hostCall = __hostCall;
  delete globalThis.__hostCall;
  const noop = () => {};
  globalThis.console = Object.freeze({
    log: noop, info: noop, warn: noop, error: noop, debug: noop, table: noop,
  });
  globalThis.host = Object.freeze({
    async call(method, args, invocation) {
      let json;
      try {
        json = await hostCall(String(method), JSON.stringify(args ?? null), invocation);
      } catch (message) {
        const error = new Error(String(message));
        error.name = "HostError";
        throw error;
      }
      return JSON.parse(json);
    },
  });
})();
