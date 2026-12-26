import { randomUUID } from "node:crypto";
import { RpcError } from "./rpc.js";

const USER_AGENT =
  "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

export type TranscribeParams = {
  url: string;
  accessToken: string;
  accountId: string;
  fields: [name: string, value: string][];
  fileName: string;
  mimeType: string;
  audio: Buffer;
};

/**
 * ChatGPT's dictation request. ChatGPT refuses other HTTP clients, so it is
 * sent from here. The server owns the credential, the fields and the meaning
 * of the response.
 */
export async function transcribeWithChatGpt(
  params: TranscribeParams,
  signal: AbortSignal,
): Promise<{ status: number; statusText: string; body: string }> {
  const form = new FormData();
  form.append(
    "file",
    new Blob([new Uint8Array(params.audio)], { type: params.mimeType }),
    params.fileName,
  );
  for (const [name, value] of params.fields) form.append(name, value);
  let response: Response;
  try {
    response = await fetch(params.url, {
      method: "POST",
      signal,
      headers: {
        Authorization: `Bearer ${params.accessToken}`,
        "User-Agent": USER_AGENT,
        Accept: "*/*",
        "Accept-Language": "en-US,en;q=0.9",
        Origin: "https://chatgpt.com",
        Referer: "https://chatgpt.com/",
        "oai-language": "en-US",
        "oai-device-id": randomUUID(),
        "chatgpt-account-id": params.accountId,
        "sec-ch-ua": '"Chromium";v="131", "Not(A:Brand";v="24"',
        "sec-ch-ua-mobile": "?0",
        "sec-ch-ua-platform": '"Linux"',
        "sec-fetch-dest": "empty",
        "sec-fetch-mode": "cors",
        "sec-fetch-site": "same-origin",
      },
      body: form,
    });
  } catch (error) {
    signal.throwIfAborted();
    throw new RpcError("provider", (error as Error).message);
  }
  const body = await response.text().catch((error: unknown) => {
    signal.throwIfAborted();
    if (response.ok) throw new RpcError("provider", (error as Error).message);
    return "";
  });
  return { status: response.status, statusText: response.statusText, body };
}
