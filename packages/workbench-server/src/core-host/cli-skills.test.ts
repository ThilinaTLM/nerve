import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { describe, it } from "node:test";
import {
  agentBrowserSkillSpec,
  browserValetSkillSpec,
  CliSkillCatalog,
  type CliCommandRunner,
} from "./cli-skills.js";

const descriptions: Record<string, string> = {
  core: "Core browser automation guide.",
  dogfood: "Explore and test a web application.",
  agentcore: "Run on AWS Bedrock AgentCore cloud browsers.",
  slack: "Interact with Slack workspaces.",
  "vercel-sandbox": "Run inside Vercel Sandbox microVMs.",
  "protected-vercel-deployments": "Access protected Vercel deployments.",
};

const skillFile = (name: string) =>
  `---\nname: ${name}\ndescription: ${descriptions[name]}\nallowed-tools: Bash(x:*)\n---\n\n# ${name}\n\nname: keep\n`;

const agentBrowser: CliCommandRunner = {
  async run(args) {
    if (args.length === 2) {
      return JSON.stringify({
        data: Object.entries(descriptions).map(([name, description]) => ({
          name,
          description,
        })),
      });
    }
    return skillFile(args[2]);
  },
};

const browserValet: CliCommandRunner = {
  async run(args) {
    if (args[1] === "list") {
      return ["core", "dogfood"]
        .map((name) => `${name}\t${descriptions[name]}`)
        .join("\n");
    }
    return skillFile(args[2]);
  },
};

void describe("CliSkillCatalog", () => {
  void it("hides Agent Browser skills tied to a specific hosted environment", async () => {
    const catalog = new CliSkillCatalog(agentBrowserSkillSpec, agentBrowser);
    try {
      await catalog.initialize();
      assert.deepEqual(
        catalog.availableSkills.map((skill) => skill.name),
        ["core", "dogfood"],
      );
    } finally {
      await catalog.shutdown();
    }
  });

  void it("prefixes Browser Valet skill names so they do not collide with Agent Browser's", async () => {
    const catalog = new CliSkillCatalog(browserValetSkillSpec, browserValet);
    try {
      await catalog.initialize();
      assert.deepEqual(
        catalog.availableSkills.map(({ name, source }) => [name, source]),
        [
          ["bvl-core", "browserValet"],
          ["bvl-dogfood", "browserValet"],
        ],
      );
      const staged = await readFile(catalog.skills[0].filePath, "utf8");
      assert.match(staged, /^---\nname: bvl-core\n/);
      assert.match(staged, /\nname: keep\n$/);
    } finally {
      await catalog.shutdown();
    }
  });

  void it("is empty when the CLI is not installed", async () => {
    const missing: CliCommandRunner = {
      run: () => Promise.reject(Object.assign(new Error(), { code: "ENOENT" })),
    };
    const catalog = new CliSkillCatalog(browserValetSkillSpec, missing);
    await catalog.initialize();
    assert.deepEqual(catalog.skills, []);
  });
});
