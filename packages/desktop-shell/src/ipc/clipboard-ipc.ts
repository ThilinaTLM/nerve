import {
  clipboard,
  ClipboardItem,
  ipcMain,
  nativeImage,
} from "../platform/electron/electron-api.js";

export function registerClipboardIpc(): void {
  ipcMain.handle("desktop.clipboard.readText", () => clipboard.readText());
  ipcMain.handle("desktop.clipboard.writeText", async (_event, text) => {
    if (typeof text !== "string") {
      throw new Error("desktop.clipboard.writeText expects a string.");
    }
    await clipboard.writeText(text);
    return { ok: true };
  });
  // PNG bytes; the renderer's web Clipboard API is unreliable in Electron
  // (Wayland especially), so images take the same native path as text.
  ipcMain.handle("desktop.clipboard.writeImage", async (_event, png) => {
    if (!ArrayBuffer.isView(png)) {
      throw new Error("desktop.clipboard.writeImage expects PNG bytes.");
    }
    // A copy: owns a plain ArrayBuffer, as Blob requires.
    const bytes = new Uint8Array(
      new Uint8Array(png.buffer, png.byteOffset, png.byteLength),
    );
    if (nativeImage.createFromBuffer(Buffer.from(bytes)).isEmpty()) {
      throw new Error("desktop.clipboard.writeImage could not decode the PNG.");
    }
    await clipboard.write([
      new ClipboardItem({
        "image/png": new Blob([bytes], { type: "image/png" }),
      }),
    ]);
    return { ok: true };
  });
}
