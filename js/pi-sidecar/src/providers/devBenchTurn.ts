import type { Message } from "@earendil-works/pi-ai";
import { DEV_BENCH_DEFAULT_DIR } from "./dev-bench-script.js";

function userText(message: Extract<Message, { role: "user" }>): string {
  if (typeof message.content === "string") return message.content;
  return message.content
    .flatMap((block) => (block.type === "text" ? [block.text] : []))
    .join("\n");
}

/** The turn to answer next plus the scratch folder, derived from the transcript alone. */
export function resolveDevBenchTurn(messages: readonly Message[]): {
  index: number;
  dir: string;
} {
  let index = 0;
  let dir = DEV_BENCH_DEFAULT_DIR;
  for (let i = messages.length - 1; i >= 0; i -= 1) {
    const message = messages[i];
    if (message.role === "user") {
      dir =
        userText(message).match(/qa-sandbox-(?:bench|burst|ask)-[\w-]+/)?.[0] ??
        dir;
      break;
    }
    if (message.role === "assistant") index += 1;
  }
  return { index, dir };
}
