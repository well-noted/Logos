// The language model servers the user approved: `llm:` asks once for each (host and port) and
// the answer is kept in Settings as `llmApprovedHosts`, never in a model's folder.

/** The server a consent question names ("... to HOST:PORT (Provider)."), or null. */
export function serverInPrompt(prompt: string): string | null {
  const m = /send text to (\S+) \(/.exec(prompt);
  return m ? m[1].toLowerCase() : null;
}

/** The approved servers in a settings value: text entries only. */
export function approvedServers(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((s): s is string => typeof s === "string" && s.trim() !== "") : [];
}

/** The list with `server` added once. */
export function withServer(list: string[], server: string): string[] {
  return list.includes(server) ? list : [...list, server];
}
