import { randomUUID } from "node:crypto";
import type { TranscriptionModel } from "@nervekit/contracts/settings";
import { audioTranscriptionResponseSchema } from "@nervekit/contracts/transcription";
import { ApplicationError } from "../../core/application-error.js";
import {
  chatGptAccountIdFromAccessToken,
  type AuthManager,
} from "../auth/index.js";
import type {
  TranscriptionAudio,
  TranscriptionContext,
  TranscriptionEngine,
} from "./transcription-engine.js";

const CHATGPT_TRANSCRIBE_URL = "https://chatgpt.com/backend-api/transcribe";
export const OPENAI_CODEX_PROVIDER = "openai-codex";
const USER_AGENT =
  "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

export type TranscriptionRequestField = readonly [name: string, value: string];

export function transcriptionRequestFields(
  model: TranscriptionModel,
  settings: Pick<TranscriptionContext, "languages" | "vocabulary">,
): TranscriptionRequestField[] {
  const fields: TranscriptionRequestField[] = [["model", model]];
  if (model === "gpt-transcribe") {
    for (const language of settings.languages) {
      fields.push(["languages[]", language]);
    }
    for (const term of settings.vocabulary) {
      fields.push(["keywords[]", term]);
    }
    return fields;
  }

  const context: string[] = [];
  if (settings.languages.length > 0) {
    context.push(`Expected languages: ${settings.languages.join(", ")}.`);
  }
  if (settings.vocabulary.length > 0) {
    context.push(
      `Use these exact spellings when spoken: ${settings.vocabulary.join(", ")}.`,
    );
  }
  if (context.length > 0) fields.push(["prompt", context.join(" ")]);
  return fields;
}

async function transcribeWithChatGpt(
  auth: AuthManager,
  model: TranscriptionModel,
  input: TranscriptionAudio,
  context: TranscriptionContext,
): Promise<{ text: string }> {
  const { signal } = context;
  signal?.throwIfAborted();
  const credential = await auth.getCredential(OPENAI_CODEX_PROVIDER);
  signal?.throwIfAborted();
  if (credential?.type !== "oauth") {
    throw new ApplicationError(
      401,
      "CHATGPT_SUBSCRIPTION_AUTH_REQUIRED",
      "ChatGPT audio input is not configured. Connect the OpenAI Codex OAuth provider first.",
    );
  }

  const accessToken = await auth.getApiKey(OPENAI_CODEX_PROVIDER);
  signal?.throwIfAborted();
  if (!accessToken) {
    throw new ApplicationError(
      401,
      "CHATGPT_SUBSCRIPTION_AUTH_REQUIRED",
      "ChatGPT audio input is not configured. Connect the OpenAI Codex OAuth provider first.",
    );
  }

  const accountId = chatGptAccountIdFromAccessToken(accessToken);
  if (!accountId) {
    throw new ApplicationError(
      401,
      "CHATGPT_ACCOUNT_ID_MISSING",
      "Could not determine the ChatGPT account id from the stored OAuth access token. Reconnect OpenAI Codex auth.",
    );
  }

  const normalized = input.format;
  const durationMs = input.durationMs;
  const audioBuffer = new ArrayBuffer(input.data.byteLength);
  new Uint8Array(audioBuffer).set(input.data);
  const file = new Blob([audioBuffer], { type: normalized.mimeType });
  const form = new FormData();
  form.append("file", file, `whisper.${normalized.extension}`);
  form.append("duration_ms", String(Math.max(1, Math.round(durationMs))));
  for (const [name, value] of transcriptionRequestFields(model, context)) {
    form.append(name, value);
  }

  signal?.throwIfAborted();
  const response = await fetch(CHATGPT_TRANSCRIBE_URL, {
    method: "POST",
    signal,
    headers: {
      Authorization: `Bearer ${accessToken}`,
      "User-Agent": USER_AGENT,
      Accept: "*/*",
      "Accept-Language": "en-US,en;q=0.9",
      Origin: "https://chatgpt.com",
      Referer: "https://chatgpt.com/",
      "oai-language": "en-US",
      "oai-device-id": randomUUID(),
      "chatgpt-account-id": accountId,
      "sec-ch-ua": '"Chromium";v="131", "Not(A:Brand";v="24"',
      "sec-ch-ua-mobile": "?0",
      "sec-ch-ua-platform": '"Linux"',
      "sec-fetch-dest": "empty",
      "sec-fetch-mode": "cors",
      "sec-fetch-site": "same-origin",
    },
    body: form,
  });

  if (response.status === 401) {
    throw new ApplicationError(
      401,
      "CHATGPT_SUBSCRIPTION_AUTH_REJECTED",
      "ChatGPT rejected the stored OAuth token. Reconnect OpenAI Codex auth.",
    );
  }
  if (response.status === 429) {
    throw new ApplicationError(
      429,
      "TRANSCRIPTION_RATE_LIMITED",
      "ChatGPT transcription is rate limited. Try again shortly.",
    );
  }
  if (!response.ok) {
    const body = await response.text().catch((error: unknown) => {
      signal?.throwIfAborted();
      if (error instanceof Error && error.name === "AbortError") throw error;
      return "";
    });
    throw new ApplicationError(
      response.status,
      "TRANSCRIPTION_FAILED",
      `ChatGPT transcription failed (${response.status}): ${body || response.statusText}`,
    );
  }

  const parsed = audioTranscriptionResponseSchema.parse(await response.json());
  const text = parsed.text.trim();
  if (!text) {
    throw new ApplicationError(
      502,
      "EMPTY_TRANSCRIPTION",
      "ChatGPT returned an empty transcription.",
    );
  }
  return { text };
}

/** Transcription by ChatGPT's transcribe endpoint, with the signed-in ChatGPT account. */
export class ChatGptTranscriptionEngine implements TranscriptionEngine {
  constructor(
    private readonly auth: AuthManager,
    private readonly model: TranscriptionModel,
  ) {}

  transcribe(
    audio: TranscriptionAudio,
    context: TranscriptionContext,
  ): Promise<{ text: string }> {
    return transcribeWithChatGpt(this.auth, this.model, audio, context);
  }
}
