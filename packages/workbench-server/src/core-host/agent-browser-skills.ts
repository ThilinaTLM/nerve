// Kept at this path: the released migration `0002-agent-profiles` imports it.
import { NodeCliCommandRunner } from "./cli-skills.js";

export class NodeAgentBrowserCommandRunner extends NodeCliCommandRunner {
  constructor() {
    super("agent-browser");
  }
}
