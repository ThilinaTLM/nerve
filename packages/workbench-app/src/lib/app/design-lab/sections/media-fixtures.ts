/*
 * Media for the MediaPlayer specimens, generated in the browser so the lab
 * needs no daemon or binary fixtures: a WAV tone, a short canvas recording,
 * and bytes that no decoder accepts (the error state).
 */

/** A soft two-tone WAV (mono, 16-bit PCM) as a blob URL. */
export function toneWavUrl(seconds = 6, sampleRate = 22_050): string {
  const samples = Math.round(seconds * sampleRate);
  const buffer = new ArrayBuffer(44 + samples * 2);
  const view = new DataView(buffer);
  const ascii = (offset: number, text: string) => {
    for (let index = 0; index < text.length; index++)
      view.setUint8(offset + index, text.charCodeAt(index));
  };
  ascii(0, "RIFF");
  view.setUint32(4, 36 + samples * 2, true);
  ascii(8, "WAVE");
  ascii(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  ascii(36, "data");
  view.setUint32(40, samples * 2, true);
  for (let index = 0; index < samples; index++) {
    const time = index / sampleRate;
    const frequency = Math.floor(time) % 2 === 0 ? 440 : 660;
    const envelope = Math.min(1, (time % 1) * 20, (1 - (time % 1)) * 20);
    const value = Math.sin(2 * Math.PI * frequency * time) * envelope * 0.2;
    view.setInt16(44 + index * 2, Math.round(value * 0x7fff), true);
  }
  return URL.createObjectURL(new Blob([buffer], { type: "audio/wav" }));
}

/**
 * Records a few seconds of an animated canvas to WebM. Resolves undefined
 * where `MediaRecorder` or canvas capture is missing.
 */
export async function recordedVideoUrl(
  seconds = 4,
): Promise<string | undefined> {
  if (typeof MediaRecorder === "undefined") return undefined;
  const canvas = document.createElement("canvas");
  canvas.width = 640;
  canvas.height = 360;
  const context = canvas.getContext("2d");
  if (!context || !canvas.captureStream) return undefined;
  const style = getComputedStyle(document.documentElement);
  const primary = style.getPropertyValue("--primary").trim() || "steelblue";
  const stream = canvas.captureStream(30);
  const recorder = new MediaRecorder(stream, { mimeType: "video/webm" });
  const chunks: Blob[] = [];
  recorder.ondataavailable = (event) => chunks.push(event.data);
  const done = new Promise<void>(
    (resolve) => (recorder.onstop = () => resolve()),
  );
  const started = performance.now();
  let frame: number;
  const draw = () => {
    const elapsed = (performance.now() - started) / 1000;
    context.fillStyle = "#111";
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.fillStyle = primary;
    const x =
      ((elapsed / seconds) * (canvas.width + 120)) % (canvas.width + 120);
    context.fillRect(x - 120, 140, 120, 80);
    context.fillStyle = "#eee";
    context.font = "28px sans-serif";
    context.fillText(`${elapsed.toFixed(1)} s`, 24, 48);
    if (elapsed < seconds) frame = requestAnimationFrame(draw);
    else recorder.stop();
  };
  recorder.start();
  frame = requestAnimationFrame(draw);
  await done;
  cancelAnimationFrame(frame);
  for (const track of stream.getTracks()) track.stop();
  return URL.createObjectURL(new Blob(chunks, { type: "video/webm" }));
}

/** Bytes labelled as MP4 that no decoder accepts. */
export function brokenVideoUrl(): string {
  return URL.createObjectURL(
    new Blob([new Uint8Array(256).fill(7)], { type: "video/mp4" }),
  );
}
