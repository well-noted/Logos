// The HubNet panel: for a model on the native engine whose hubnet-reset started a server,
// a status bar item that opens a small panel with the server's name and port, the clients
// logged in, and Kick. The clients' plots and NetLogo's local client stay out.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { confirmDialog } from "../shell/dialog";
import { errorText, on } from "../ipc";
import { hubnetSummary, kickQuestion, NO_CLIENTS, serverLines, type HubNetServer } from "./hubnetlogic";
import { addActivity, showToast } from "../state";

/** The open model's HubNet server: read when the model opens, then kept by the host's events. */
function useHubNet(id: number): HubNetServer | null {
  const [h, setH] = useState<HubNetServer | null>(null);
  useEffect(() => {
    let live = true;
    setH(null);
    invoke<HubNetServer | null>("model_hubnet", { id }).then((v) => { if (live) setH(v); }).catch(() => {});
    const un = on("model-hubnet", (e) => { if (live && e.model === id) setH(e.hubnet); });
    return () => { live = false; void un.then((f) => f()); };
  }, [id]);
  return h;
}

export function HubNetStatus({ id }: { id: number }) {
  const h = useHubNet(id);
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) setOpen(false); };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);
  const summary = hubnetSummary(h);
  if (!h || !summary) return null;
  const kick = async (name: string) => {
    const r = await confirmDialog(kickQuestion(name));
    if (!r.ok) return;
    try {
      await invoke("model_hubnet_kick", { id, client: name });
      addActivity(`Kicked ${name} off the HubNet server`);
    } catch (e) {
      showToast(`Couldn't kick ${name}: ${errorText(e)}`);
    }
  };
  return (
    <span class="status-pop" ref={ref}>
      <button class="status-btn" aria-expanded={open} onClick={() => setOpen(!open)} title={summary.title}>
        {summary.text}
      </button>
      {open && (
        <div class="pop hubnet" role="dialog" aria-label="HubNet">
          <dl>
            {serverLines(h).map((l) => <><dt>{l.label}</dt><dd>{l.value}</dd></>)}
          </dl>
          {h.clients.length === 0 ? <p class="muted small">{NO_CLIENTS}</p> : (
            <ul aria-label="Clients">
              {h.clients.map((name) => (
                <li><b>{name}</b>
                  <button class="btn small" aria-label={`Kick ${name}`} onClick={() => void kick(name)}>Kick</button>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
    </span>
  );
}
