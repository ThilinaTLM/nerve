/* eslint-disable @typescript-eslint/no-explicit-any -- the frames and provider bodies are untyped JSON */
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after } from "node:test";
import { FrameDecoder } from "../../src/frames.js";
import { type Handler, Peer } from "../../src/rpc.js";
import { check, checkFrame } from "./schema.js";

const root = fileURLToPath(new URL("../..", import.meta.url));
let bundle: string | undefined;

/** Builds the real bundle once per test file and runs it from a temp folder. */
function bundlePath(): string {
  if (!bundle) {
    const out = mkdtempSync(join(tmpdir(), "nerve-pi-sidecar-"));
    execFileSync(process.execPath, [join(root, "build.mjs"), out]);
    bundle = join(out, "main.js");
    // Not `after`: inside a test that would remove the bundle when it ends.
    process.on("exit", () => rmSync(out, { recursive: true, force: true }));
  }
  return bundle;
}

type Credential = Record<string, unknown> & { type: string };

/** The server's side of the protocol, with in-memory stores. */
export async function startSidecar(
  options: {
    env?: Record<string, string>;
    hello?: false | Record<string, unknown>;
    credentials?: Record<string, Credential>;
  } = {},
) {
  const credentials = new Map(Object.entries(options.credentials ?? {}));
  const catalogs = new Map<string, unknown>();
  const leases = new Map<string, { provider: string; release(): void }>();
  const tails = new Map<string, Promise<void>>();
  const log = {
    requests: [] as string[],
    writes: [] as string[],
    prompts: [] as unknown[],
    stderr: "",
  };
  let nextLease = 1;
  // eslint-disable-next-line @typescript-eslint/no-unused-vars -- names the answer's parameter
  let answerPrompt = (_prompt: unknown): string | Promise<string> => "code";

  const lock = async (provider: string) => {
    const previous = tails.get(provider) ?? Promise.resolve();
    let release!: () => void;
    tails.set(provider, new Promise<void>((resolve) => (release = resolve)));
    await previous;
    return release;
  };
  const read = (provider: string) => ({
    credential: credentials.get(provider) ?? null,
  });

  const handlers: Record<string, (params: never) => unknown> = {
    "cred.read": ({ provider }: { provider: string }) => read(provider),
    "cred.list": () =>
      [...credentials].map(([provider, { type }]) => ({ provider, type })),
    "cred.lock": async ({ provider }: { provider: string }) => {
      const release = await lock(provider);
      const lease = `lease-${nextLease++}`;
      leases.set(lease, { provider, release });
      return { lease, ...read(provider) };
    },
    "cred.commit": (params: {
      lease: string;
      credential: Credential | null;
    }) => {
      const lease = leases.get(params.lease);
      assert.ok(lease, "unknown lease");
      leases.delete(params.lease);
      if (params.credential) {
        credentials.set(lease.provider, params.credential);
        log.writes.push(lease.provider);
      }
      lease.release();
      return read(lease.provider);
    },
    "cred.delete": ({ provider }: { provider: string }) => {
      credentials.delete(provider);
      return {};
    },
    "models.read": ({ provider }: { provider: string }) => ({
      entry: catalogs.get(provider) ?? null,
    }),
    "models.write": (params: { provider: string; entry: unknown }) => {
      catalogs.set(params.provider, params.entry);
      return {};
    },
    "models.delete": ({ provider }: { provider: string }) => {
      catalogs.delete(provider);
      return {};
    },
    prompt: async (params: { prompt: unknown }) => {
      log.prompts.push(params.prompt);
      return { value: await answerPrompt(params.prompt) };
    },
  };
  const checked: Record<string, Handler> = Object.fromEntries(
    Object.entries(handlers).map(([method, handler]) => [
      method,
      (async (params: never) => {
        log.requests.push(method);
        check(method, "params", params);
        const result = await handler(params);
        check(method, "result", result);
        return result;
      }) as Handler,
    ]),
  );

  // Network settings of the developer's machine must not reach the fake servers.
  const env = Object.fromEntries(
    Object.entries(process.env).filter(
      ([name]) => !/proxy|_API_KEY|^ANTHROPIC|^AWS_|^PI_/i.test(name),
    ),
  );
  const child = spawn(process.execPath, [bundlePath()], {
    env: { ...env, ...options.env },
    stdio: ["pipe", "pipe", "pipe"],
  });
  const exited = new Promise<number | null>((resolve) =>
    child.on("exit", (code) => resolve(code)),
  );
  child.stderr.on("data", (chunk) => (log.stderr += String(chunk)));
  const decoder = new FrameDecoder();
  child.stdout.on("data", (chunk: Buffer) => {
    for (const frame of decoder.push(chunk)) checkFrame(frame);
  });
  const input = new PassThrough();
  child.stdout.pipe(input);
  const peer = new Peer(
    input,
    child.stdin,
    checked,
    () => {},
    (error) => assert.fail(error),
  );
  peer.start();
  child.on("close", (code) =>
    peer.close(new Error(`The sidecar exited (${code}): ${log.stderr}`)),
  );
  after(() => void child.kill("SIGKILL"));

  const call = async <T = any>(
    method: string,
    params: unknown = {},
    signal?: AbortSignal,
    onEvent?: (event: any) => void,
  ): Promise<T> => {
    check(method, "params", params);
    const events: unknown[] = [];
    const result = await peer.request(method, params, signal, (event) => {
      events.push(event);
      onEvent?.(event);
    });
    for (const event of events) check(method, "event", event);
    check(method, "result", result);
    return result as T;
  };

  const hello =
    options.hello === false
      ? undefined
      : await call("hello", {
          protocol: 1,
          version: "test",
          devBench: false,
          testProviders: true,
          oauthRefresh: true,
          ...options.hello,
        });

  return {
    call,
    hello,
    child,
    exited,
    credentials,
    catalogs,
    log,
    leases,
    onPrompt: (answer: typeof answerPrompt) => (answerPrompt = answer),
  };
}
