// The generated reference files of `configure-nerve`, written into a staged copy
// of the skill: `tsx write-skill-references.ts <skill-directory>`.
import { resolve } from "node:path";
import { writeSkillReferenceAssets } from "./skill-reference-assets.ts";

const [directory] = process.argv.slice(2);
if (!directory)
  throw new Error("usage: write-skill-references.ts <skill-directory>");
await writeSkillReferenceAssets(resolve(directory));
