// What the libraries expect from Node that QuickJS does not have.
globalThis.process ??= { env: {} };
globalThis.TextEncoder ??= class TextEncoder {
  encode(text) {
    const escaped = encodeURIComponent(String(text).toWellFormed());
    const bytes = [];
    for (let i = 0; i < escaped.length; i++) {
      if (escaped[i] === "%") {
        bytes.push(Number.parseInt(escaped.slice(i + 1, i + 3), 16));
        i += 2;
      } else bytes.push(escaped.charCodeAt(i));
    }
    return Uint8Array.from(bytes);
  }
};
