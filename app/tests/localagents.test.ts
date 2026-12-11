// Local agents in Settings: the MCP entry shown with a new key, and names.
import { test } from "node:test";
import assert from "node:assert/strict";
import { checkAgentName, CLIENT_KEY_ENV, KEY_ENV, mcpEntry, scriptLine } from "../src/assistant/localagents";

test("a script gives the key to connect, or in LOGOS_KEY (security review F-14)", () => {
  assert.equal(scriptLine("logos-local-abc"), 'logos_client.connect("<model folder>", client="my-script", key="logos-local-abc")');
  assert.equal(CLIENT_KEY_ENV, "LOGOS_KEY");
});

test("the MCP entry starts logos mcp with the key in its environment", () => {
  const entry = JSON.parse(mcpEntry("logos-local-abc"));
  const logos = entry.mcpServers.logos;
  assert.equal(logos.command, "logos");
  assert.deepEqual(logos.args, ["mcp", "<model folder>"]);
  assert.deepEqual(logos.env, { [KEY_ENV]: "logos-local-abc" });
  assert.equal(KEY_ENV, "LOGOS_MCP_KEY");
});

test("a local agent needs a name of its own", () => {
  assert.match(checkAgentName("  ", []) ?? "", /Name the agent/);
  assert.match(checkAgentName("ollama agent", ["Ollama Agent"]) ?? "", /already/);
  assert.equal(checkAgentName("Ollama agent", ["LM Studio"]), null);
});
