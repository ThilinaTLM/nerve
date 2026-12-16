import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { AvailableSkill } from "@nervekit/contracts/skills";
import {
  type ExecutableRunResult,
  locateExecutable,
  type ResolvedExecutable,
  runExecutable,
} from "@nervekit/tools/execution";
import {
  loadSkills,
  type Skill,
  validateDescription,
  validateName,
} from "@nervekit/harness/resources";
import { NodeExecutionEnv } from "@nervekit/harness/node";

const commandTimeoutMs = 15_000;
const commandMaxBuffer = 4 * 1024 * 1024;

export interface CliCommandRunner {
  run(args: readonly string[]): Promise<string>;
}

/** Runs one CLI found on the daemon host's PATH. */
export class NodeCliCommandRunner implements CliCommandRunner {
  constructor(
    private readonly command: string,
    private readonly locate: (
      command: string,
    ) => Promise<ResolvedExecutable | undefined> = locateExecutable,
    private readonly execute: (
      executable: ResolvedExecutable,
      args: readonly string[],
      options: { timeoutMs: number; maxBuffer: number },
    ) => Promise<ExecutableRunResult> = runExecutable,
  ) {}

  async run(args: readonly string[]): Promise<string> {
    const executable = await this.locate(this.command);
    if (!executable) {
      throw Object.assign(new Error(`${this.command} executable not found`), {
        code: "ENOENT",
      });
    }
    const result = await this.execute(executable, args, {
      timeoutMs: commandTimeoutMs,
      maxBuffer: commandMaxBuffer,
    });
    if (result.error) throw result.error;
    if (result.timedOut) {
      throw Object.assign(new Error(`${this.command} command timed out`), {
        code: "ETIMEDOUT",
      });
    }
    if (result.status !== 0) {
      throw new Error(
        result.stderr.trim() ||
          `${this.command} exited with status ${String(result.status)}`,
      );
    }
    return result.stdout;
  }
}

interface CliSkillSummary {
  name: string;
  description: string;
}

/** How one browser CLI lists and prints the skills it bundles. */
export interface CliSkillSpec {
  source: "agentBrowser" | "browserValet";
  /** Executable name on PATH. */
  command: string;
  /** Product name for errors and logs. */
  label: string;
  listArgs: readonly string[];
  parseList(output: string): { name: string; description: string }[];
  getArgs(name: string): readonly string[];
  /** CLI skill names left out of the catalog. */
  hidden?: ReadonlySet<string>;
  /** Name Nerve shows the agent; distinct from other sources' names. */
  skillName?(cliName: string): string;
}

/** The skills of the Agent Browser CLI (`agent-browser`). */
export const agentBrowserSkillSpec: CliSkillSpec = {
  source: "agentBrowser",
  command: "agent-browser",
  label: "Agent Browser",
  listArgs: ["skills", "--json"],
  parseList: (output) => {
    const parsed = JSON.parse(output) as unknown;
    if (!parsed || typeof parsed !== "object" || !("data" in parsed)) {
      throw new Error("Invalid Agent Browser skill catalog response");
    }
    const data = (parsed as { data?: unknown }).data;
    if (!Array.isArray(data)) {
      throw new Error("Invalid Agent Browser skill catalog data");
    }
    return data.map((value) => {
      if (!value || typeof value !== "object") {
        throw new Error("Invalid Agent Browser skill catalog entry");
      }
      const { name, description } = value as Record<string, unknown>;
      return { name: String(name), description: String(description) };
    });
  },
  getArgs: (name) => ["skills", "get", name, "--full"],
  // Guidance tied to one hosted environment (AWS AgentCore, Vercel, Slack),
  // hidden so the catalog stays focused on general browser work.
  hidden: new Set([
    "agentcore",
    "protected-vercel-deployments",
    "slack",
    "vercel-sandbox",
  ]),
};

/** The skills of the Browser Valet CLI (`bvl`). Its names mirror Agent Browser's
 * (`core`, `dogfood`), so they get a `bvl-` prefix. */
export const browserValetSkillSpec: CliSkillSpec = {
  source: "browserValet",
  command: "bvl",
  label: "Browser Valet",
  listArgs: ["skills", "list"],
  parseList: (output) =>
    output
      .split(/\r?\n/)
      .filter((line) => line.trim() !== "")
      .map((line) => {
        const tab = line.indexOf("\t");
        if (tab < 0) throw new Error("Invalid Browser Valet skill list entry");
        return {
          name: line.slice(0, tab).trim(),
          description: line.slice(tab + 1).trim(),
        };
      }),
  getArgs: (name) => ["skills", "get", name, "--full"],
  skillName: (name) => `bvl-${name}`,
};

/** Skills a browser CLI bundles, staged as SKILL.md files in a temp folder. */
export class CliSkillCatalog {
  #skills: Skill[] = [];
  #tempRoot?: string;
  #initialized = false;
  readonly #runner: CliCommandRunner;

  constructor(
    readonly spec: CliSkillSpec,
    runner?: CliCommandRunner,
  ) {
    this.#runner = runner ?? new NodeCliCommandRunner(spec.command);
  }

  get skills(): readonly Skill[] {
    return this.#skills;
  }

  get availableSkills(): AvailableSkill[] {
    return this.#skills.map(({ name, description, filePath }) => ({
      name,
      description,
      filePath,
      source: this.spec.source,
    }));
  }

  get tempRoot(): string | undefined {
    return this.#tempRoot;
  }

  async initialize(): Promise<void> {
    if (this.#initialized) return;
    this.#initialized = true;
    const { spec } = this;
    const rename = spec.skillName ?? ((name: string) => name);

    let summaries: (CliSkillSummary & { cliName: string })[];
    try {
      summaries = validateSummaries(
        spec,
        spec
          .parseList(await this.#runner.run(spec.listArgs))
          .filter(({ name }) => !spec.hidden?.has(name))
          .map((entry) => ({
            ...entry,
            cliName: entry.name,
            name: rename(entry.name),
          })),
      );
    } catch (error) {
      if (isExecutableMissing(error)) return;
      throw error;
    }
    if (summaries.length === 0) return;

    const tempRoot = await mkdtemp(
      join(tmpdir(), `nerve-${spec.command}-skills-`),
    );
    this.#tempRoot = tempRoot;
    try {
      const stageResults = await Promise.allSettled(
        summaries.map(async ({ name, cliName }) => {
          const content = await this.#runner.run(spec.getArgs(cliName));
          const skillDir = join(tempRoot, name);
          await mkdir(skillDir);
          await writeFile(
            join(skillDir, "SKILL.md"),
            name === cliName ? content : renameFrontmatter(content, name),
            "utf8",
          );
        }),
      );
      const failedStage = stageResults.find(
        (result): result is PromiseRejectedResult =>
          result.status === "rejected",
      );
      if (failedStage) throw failedStage.reason;

      const loaded = await loadSkills(
        new NodeExecutionEnv({ cwd: tempRoot }),
        tempRoot,
      );
      const byName = new Map(loaded.skills.map((skill) => [skill.name, skill]));
      const missing = summaries
        .map(({ name }) => name)
        .filter((name) => !byName.has(name));
      if (loaded.diagnostics.length > 0 || missing.length > 0) {
        const details = [
          ...loaded.diagnostics.map(
            (diagnostic) => `${diagnostic.path}: ${diagnostic.message}`,
          ),
          ...missing.map((name) => `missing staged skill: ${name}`),
        ];
        throw new Error(
          `Could not load staged ${spec.label} skills: ${details.join("; ")}`,
        );
      }
      this.#skills = summaries.map(({ name }) => byName.get(name)!);
    } catch (error) {
      await this.#removeTempRoot();
      throw error;
    }
  }

  async shutdown(): Promise<void> {
    this.#skills = [];
    await this.#removeTempRoot();
  }

  async #removeTempRoot(): Promise<void> {
    const tempRoot = this.#tempRoot;
    this.#tempRoot = undefined;
    if (tempRoot) await rm(tempRoot, { recursive: true, force: true });
  }
}

/** Stages each catalog's skills at startup; a failing CLI only logs a warning. */
export async function initializeCliSkillCatalogs(
  catalogs: readonly CliSkillCatalog[],
  logger: {
    info(message: string, data: object): Promise<void>;
    warn(message: string, data: object): Promise<void>;
  },
): Promise<void> {
  const startedAt = performance.now();
  await Promise.all(
    catalogs.map(async (catalog) => {
      try {
        await catalog.initialize();
        const count = catalog.skills.length;
        if (count > 0)
          await logger.info(`${catalog.spec.label} skills initialized`, {
            durationMs: Math.round(performance.now() - startedAt),
            context: { count },
          });
      } catch (error) {
        await logger.warn(`${catalog.spec.label} skill discovery failed`, {
          error,
        });
      }
    }),
  );
}

function validateSummaries<T extends CliSkillSummary>(
  spec: CliSkillSpec,
  summaries: T[],
): T[] {
  for (const { name, description } of summaries) {
    if (validateName(name, name).length > 0) {
      throw new Error(`Invalid ${spec.label} skill name: ${name}`);
    }
    if (validateDescription(description).length > 0) {
      throw new Error(`Invalid ${spec.label} skill description: ${name}`);
    }
  }
  if (new Set(summaries.map(({ name }) => name)).size !== summaries.length) {
    throw new Error(`Duplicate ${spec.label} skill names`);
  }
  return summaries;
}

/** Replaces the `name:` line of the leading frontmatter block. */
function renameFrontmatter(content: string, name: string): string {
  const match = /^---\r?\n[\s\S]*?\r?\n---/.exec(content);
  if (!match) return content;
  const frontmatter = match[0].replace(/^name:.*$/m, () => `name: ${name}`);
  return frontmatter + content.slice(match[0].length);
}

function isExecutableMissing(error: unknown): boolean {
  return (
    typeof error === "object" &&
    error !== null &&
    "code" in error &&
    error.code === "ENOENT"
  );
}
