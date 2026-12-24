// Lists that the reference computes, read by importing its TypeScript source.
import { mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

/** `@nervekit/*` exports point at `dist`, which may not be built: map them to `src`. */
async function sourcePaths(reference: string) {
  const paths: Record<string, string[]> = {};
  for (const directory of await readdir(join(reference, "packages"))) {
    const root = join(reference, "packages", directory);
    let manifest: { name?: string; exports?: Record<string, unknown> };
    try {
      manifest = JSON.parse(
        await readFile(join(root, "package.json"), "utf8"),
      ) as typeof manifest;
    } catch {
      continue;
    }
    for (const [subpath, target] of Object.entries(manifest.exports ?? {})) {
      const file =
        typeof target === "string"
          ? target
          : (target as { import?: string }).import;
      if (!manifest.name || !file?.startsWith("./dist/")) continue;
      paths[join(manifest.name, subpath)] = [
        join(root, file.replace("./dist/", "src/").replace(/\.js$/, ".ts")),
      ];
    }
  }
  return paths;
}

export async function runtimeLists(reference: string) {
  const temporary = await mkdtemp(join(tmpdir(), "nerve-inventory-"));
  try {
    const tsconfig = join(temporary, "tsconfig.json");
    await writeFile(
      tsconfig,
      JSON.stringify({
        compilerOptions: { paths: await sourcePaths(reference) },
      }),
    );
    const require = createRequire(join(reference, "package.json"));
    const tsx = (await import(
      pathToFileURL(require.resolve("tsx/esm/api")).href
    )) as { register(options: { tsconfig: string }): () => Promise<void> };
    const unregister = tsx.register({ tsconfig });
    try {
      return await collect(reference);
    } finally {
      await unregister();
    }
  } finally {
    await rm(temporary, { recursive: true, force: true });
  }
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Loose = any;

async function collect(reference: string) {
  const load = async (path: string): Promise<Loose> =>
    import(pathToFileURL(join(reference, "packages", path)).href);
  const { z } = (await import(
    pathToFileURL(
      createRequire(join(reference, "packages/contracts/package.json")).resolve(
        "zod",
      ),
    ).href
  )) as Loose;
  const schema = (value: Loose) =>
    z.toJSONSchema(value, {
      io: "input",
      unrepresentable: "any",
      cycles: "ref",
      reused: "inline",
    });

  const operations = (
    await load("contracts/src/operations/catalog.ts")
  ).allOperationDefinitions();
  const events = (
    await load("contracts/src/events/catalog.ts")
  ).allPublicEventDefinitions();
  const routing = await load("contracts/src/events/event-routing.ts");
  const catalog = await load("tools/src/catalog/index.ts");
  const quickScript = await load("tools/src/quick-script/registry.ts");
  const quickScriptTool = await load("tools/src/quick-script/tool.ts");
  const { builtinExtensions } = await load("extensions/src/index.ts");
  const assets = await load("extensions/src/assets-source.ts");
  const registry = quickScript.createQuickScriptRegistry(builtinExtensions, {
    readExtensionAsset: assets.readBuiltinExtensionAsset,
  });
  const settings = await load("contracts/src/domains/settings/settings.ts");
  const application = await load(
    "contracts/src/domains/settings/application-configuration.ts",
  );
  const suggestions = await load(
    "workbench-server/src/domains/prompt-suggestions/prompt-suggestion-builtins.ts",
  );
  const profiles = await load(
    "workbench-server/src/infrastructure/configuration/agent-configuration/builtins/index.ts",
  );

  const tools = new Map<string, Loose>();
  for (const definition of [
    ...catalog.coreToolDefinitions,
    ...catalog.orchestrationToolDefinitions,
    quickScriptTool.createQuickScriptToolDefinition(registry),
  ] as Loose[])
    tools.set(definition.name, { ...definition, owner: "builtin" });
  for (const { definition, extension } of registry.tools)
    tools.set(definition.name, { ...definition, owner: extension.id });

  return {
    operations: operations.map((operation: Loose) => ({
      name: operation.method,
      kind: operation.kind,
      capability: operation.requiredCapability,
      invocationScope: operation.invocationScope,
      roles: operation.allowedTargetRoles,
      trustedResult: operation.trustedResult,
      params: schema(operation.paramsSchema),
      result: schema(operation.resultSchema),
    })),
    events: events.map((event: Loose) => ({
      name: event.name,
      delivery: event.delivery,
      supersedable: event.supersedable,
      scope: event.scope,
    })),
    "stream-types": [
      routing.WORKSPACE_STREAM,
      routing.conversationStream("<conversationId>"),
    ].map((name) => ({ name })),
    tools: [...tools.values()].map((tool) => ({
      name: tool.name,
      owner: tool.owner,
      description: tool.description,
      parameters: tool.parameters,
    })),
    "quick-script-methods": registry.namespaces.flatMap((namespace: Loose) =>
      namespace.methods.map((method: Loose) => ({
        name: `${method.product}.${method.path}`,
        risk: method.risk,
        owner: namespace.owner,
        signature: method.signature,
      })),
    ),
    "settings-keys": [
      ...keys(schema(settings.settingsSchema)),
      ...keys(schema(application.applicationSettingsSchema), "application."),
    ].map((key) => ({ key })),
    "prompt-suggestions": suggestions.builtinPromptSuggestionDefinitions(),
    profiles: Object.entries(profiles.bundledAgentProfiles).map(
      ([name, text]) => ({ name, text }),
    ),
  };
}

function keys(node: Loose, prefix = ""): string[] {
  const own = Object.entries(node?.properties ?? {}).flatMap(
    ([name, child]) => [
      `${prefix}${name}`,
      ...keys(child, `${prefix}${name}.`),
    ],
  );
  const branches = [...(node?.anyOf ?? []), ...(node?.oneOf ?? [])];
  return [
    ...new Set([
      ...own,
      ...branches.flatMap((branch: Loose) => keys(branch, prefix)),
    ]),
  ];
}
