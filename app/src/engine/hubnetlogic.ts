// What the HubNet panel says: the server a model's hubnet-reset started on the native
// engine, its clients, and the question before one is kicked.

/** The model's HubNet server (PROTOCOL.md, workspace.hubnet): no port before hubnet-reset or once it stopped. */
export interface HubNetServer { port: number | null; server: string | null; clients: string[] }

/** What a kicked client's HubNet Client is told: the text NetLogo's hubnet-kick-all-clients sends. */
export const KICKED = "Kicked from Control Center.";

const count = (n: number) => n === 0 ? "no clients" : n === 1 ? "1 client" : `${n} clients`;

/** The status bar's item, shown only while a server runs. */
export function hubnetSummary(h: HubNetServer | null | undefined): { text: string; title: string } | null {
  if (!h || h.port === null) return null;
  return {
    text: `HubNet · port ${h.port} · ${count(h.clients.length)}`,
    title: "The model's HubNet server (click to see the clients)",
  };
}

/** The panel's lines about the server. */
export function serverLines(h: HubNetServer): { label: string; value: string }[] {
  return [
    { label: "Server name", value: h.server ?? "" },
    { label: "Port", value: String(h.port ?? "") },
  ];
}

/** The panel's words when no one is logged in. */
export const NO_CLIENTS = "No one has logged in yet. Students open the HubNet Client, pick this server from its list"
  + " (or type this computer's address and the port) and log in with a name.";

/** The confirmation before a client is kicked. */
export function kickQuestion(name: string): { title: string; message: string; okLabel: string } {
  return {
    title: `Kick ${name}?`,
    message: `${name}'s HubNet Client is disconnected and shows "${KICKED}" The model gets ${name}'s exit message. `
      + `${name} can log in again.`,
    okLabel: "Kick",
  };
}
