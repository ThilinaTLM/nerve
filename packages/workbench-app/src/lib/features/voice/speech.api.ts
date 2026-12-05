import type { PackState } from "@nervekit/contracts/packs";
import type {
  SpeechStatus,
  SpeechSynthesizeRequest,
} from "@nervekit/contracts/speech";
import { requestWorkbench } from "$lib/application/startup/workbench-connection";
import {
  ApiRequestError,
  normalizeApiPathForFetch,
  parseApiErrorBody,
} from "$lib/platform/http/api-client";

export async function listPacks(): Promise<PackState[]> {
  return (await requestWorkbench("packs.list", {})).packs;
}

export async function installPack(id: string): Promise<PackState> {
  return (await requestWorkbench("packs.install", { id })).pack;
}

export async function cancelPack(id: string): Promise<PackState> {
  return (await requestWorkbench("packs.cancel", { id })).pack;
}

export async function removePack(id: string): Promise<PackState> {
  return (await requestWorkbench("packs.remove", { id })).pack;
}

export async function getSpeechStatus(): Promise<SpeechStatus> {
  return (await requestWorkbench("speech.status", {})).status;
}

export async function unloadSpeech(): Promise<SpeechStatus> {
  return (await requestWorkbench("speech.unload", {})).status;
}

/**
 * `POST /api/speech/synthesize`: resolves to the streaming body once the
 * daemon accepted the request; errors before streaming are HTTP errors.
 */
export async function synthesizeSpeech(
  request: SpeechSynthesizeRequest,
  signal?: AbortSignal,
): Promise<ReadableStream<Uint8Array>> {
  const response = await fetch(
    normalizeApiPathForFetch("/api/speech/synthesize"),
    {
      method: "POST",
      credentials: "same-origin",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(request),
      signal,
    },
  );
  if (!response.ok) {
    const body = await response.text().catch(() => "");
    const error = parseApiErrorBody(body);
    throw new ApiRequestError(
      response.status,
      error.code,
      error.message || response.statusText || "Speech synthesis failed.",
    );
  }
  if (!response.body) throw new Error("The speech response had no body.");
  return response.body;
}
