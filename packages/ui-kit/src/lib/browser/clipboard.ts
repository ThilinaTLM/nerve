/**
 * Where clipboard writes go. Defaults to the web Clipboard API; a host whose
 * web clipboard is unreliable (the Electron desktop shell) installs its own
 * with `setClipboardBackend` at startup, and every ui-kit copy action uses it.
 */
export type ClipboardBackend = {
  writeText?: (text: string) => Promise<void>;
  /** Receives PNG bytes. */
  writeImage?: (png: Uint8Array) => Promise<void>;
};

let backend: ClipboardBackend = {};

export function setClipboardBackend(next: ClipboardBackend): void {
  backend = next;
}

export async function writeClipboardText(text: string): Promise<void> {
  if (backend.writeText) {
    await backend.writeText(text);
    return;
  }
  const clipboardApi = globalThis.navigator?.clipboard;
  if (clipboardApi?.writeText) {
    await clipboardApi.writeText(text);
    return;
  }

  throw new Error("Clipboard API is not available.");
}

/** Copies an image. Clipboards reliably accept PNG only, so other formats
 * are converted through a canvas first. */
export async function writeClipboardImage(source: Blob): Promise<void> {
  const png = source.type === "image/png" ? source : await toPng(source);
  if (backend.writeImage) {
    await backend.writeImage(new Uint8Array(await png.arrayBuffer()));
    return;
  }
  const clipboardApi = globalThis.navigator?.clipboard;
  if (!clipboardApi?.write || typeof ClipboardItem === "undefined")
    throw new Error("Clipboard API is not available.");
  await clipboardApi.write([new ClipboardItem({ "image/png": png })]);
}

/**
 * The bytes behind an image `src`. `data:` URLs are decoded here: the app's
 * Content Security Policy (`connect-src`) does not allow fetching them.
 */
export async function blobFromSource(src: string): Promise<Blob> {
  const data = /^data:([^;,]*)((?:;[^;,]*)*?)(;base64)?,(.*)$/s.exec(src);
  if (!data) {
    const response = await fetch(src);
    if (!response.ok) throw new Error(`Could not load ${src}.`);
    return response.blob();
  }
  const [, type = "", , base64, payload = ""] = data;
  if (!base64) return new Blob([decodeURIComponent(payload)], { type });
  const binary = atob(payload);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1)
    bytes[index] = binary.charCodeAt(index);
  return new Blob([bytes], { type });
}

async function toPng(source: Blob): Promise<Blob> {
  const bitmap = await createImageBitmap(source);
  try {
    const canvas = document.createElement("canvas");
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext("2d");
    if (!context) throw new Error("Canvas is not available.");
    context.drawImage(bitmap, 0, 0);
    return await new Promise<Blob>((resolve, reject) =>
      canvas.toBlob(
        (blob) =>
          blob ? resolve(blob) : reject(new Error("Image conversion failed.")),
        "image/png",
      ),
    );
  } finally {
    bitmap.close();
  }
}
