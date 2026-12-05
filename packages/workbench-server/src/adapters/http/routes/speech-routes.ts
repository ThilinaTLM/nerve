import { Hono } from "hono";
import {
  SPEECH_STREAM_CONTENT_TYPE,
  encodeSpeechEndFrame,
  encodeSpeechErrorFrame,
  encodeSpeechHeaderFrame,
  encodeSpeechMarkFrame,
  encodeSpeechPcmFrame,
  speechSynthesizeRequestSchema,
} from "@nervekit/contracts/speech";
import type { ServerAdapterContexts } from "../../contexts.js";
import { ApplicationError } from "../../../core/application-error.js";
import { HttpError } from "../errors.js";
import { routeHandler } from "../responses.js";

type SpeechRoutesContext = ServerAdapterContexts["http"]["speech"];

export function createSpeechRoutes(state: SpeechRoutesContext): Hono {
  const app = new Hono();

  app.post(
    "/speech/synthesize",
    routeHandler(async (c) => {
      const body = await c.req.json().catch(() => undefined);
      const parsed = speechSynthesizeRequestSchema.safeParse(body);
      if (!parsed.success) {
        throw new HttpError(
          400,
          "INVALID_REQUEST",
          parsed.error.issues[0]?.message ?? "Invalid speech request.",
        );
      }
      const signal = c.req.raw.signal;
      const session = await state.speech.open({ ...parsed.data, signal });
      const iterator = session.chunks()[Symbol.asyncIterator]();
      let started = false;
      // Set on cancel or end: nothing may be enqueued or closed after it.
      let closed = false;
      const stream = new ReadableStream<Uint8Array>({
        async pull(controller) {
          try {
            if (!started) {
              started = true;
              controller.enqueue(
                encodeSpeechHeaderFrame({
                  sampleRate: session.sampleRate,
                  channels: 1,
                  format: "s16le",
                }),
              );
              return;
            }
            const next = await iterator.next();
            if (closed) return;
            if (next.done) {
              closed = true;
              session.close();
              controller.enqueue(encodeSpeechEndFrame());
              controller.close();
              return;
            }
            const { start, end, samples } = next.value;
            if (start !== undefined && end !== undefined) {
              controller.enqueue(encodeSpeechMarkFrame(start, end));
            }
            controller.enqueue(encodeSpeechPcmFrame(samples));
          } catch (error) {
            session.close();
            if (closed) return;
            closed = true;
            if (!signal.aborted) {
              controller.enqueue(
                encodeSpeechErrorFrame({
                  code:
                    error instanceof ApplicationError
                      ? error.code
                      : "SPEECH_FAILED",
                  message:
                    error instanceof Error ? error.message : String(error),
                }),
              );
            }
            controller.close();
          }
        },
        async cancel() {
          closed = true;
          session.close();
          await iterator.return?.().catch(() => undefined);
        },
      });
      return new Response(stream, {
        headers: {
          "Content-Type": SPEECH_STREAM_CONTENT_TYPE,
          "Cache-Control": "no-store",
        },
      });
    }),
  );

  return app;
}
