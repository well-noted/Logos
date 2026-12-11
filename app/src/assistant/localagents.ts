// Local agents: the text Settings shows with a new key, kept apart
// from the component so it can be tested without the host.

/** The environment variable `logos mcp` reads a local agent's key from. */
export const KEY_ENV = "LOGOS_MCP_KEY";

/** The environment variable the Python client reads a key from when `connect` isn't given one
 * (scripts need one for a local-only project's data). */
export const CLIENT_KEY_ENV = "LOGOS_KEY";

/** How a Python script connects with the key. */
export function scriptLine(key: string): string {
  return `logos_client.connect("<model folder>", client="my-script", key="${key}")`;
}

/** An MCP server entry, in the `mcpServers` form most agents' settings use, that starts
 * `logos mcp` with the key. */
export function mcpEntry(key: string): string {
  return JSON.stringify({
    mcpServers: {
      logos: { command: "logos", args: ["mcp", "<model folder>"], env: { [KEY_ENV]: key } },
    },
  }, null, 2);
}

/** A name for a new local agent, or why it can't be used. */
export function checkAgentName(name: string, taken: string[]): string | null {
  const n = name.trim();
  if (!n) return "Name the agent, such as the program and its model (\"Continue with Ollama\").";
  if (taken.some((t) => t.trim().toLowerCase() === n.toLowerCase())) return `There is already a local agent named ${n}.`;
  return null;
}
