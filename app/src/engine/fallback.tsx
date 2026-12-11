// The offer to reopen the open model on NetLogo when a run on the native engine stops where
// NetLogo would not: a bar above the documents, as for a change on disk. Without
// NetLogo the bar says it is needed instead.

import { signal } from "@preact/signals";
import { useState } from "preact/hooks";
import { offerText, type NetLogoOffer } from "./enginelabel";
import { on } from "../ipc";
import { GetNetLogo } from "./getnetlogo";
import { addLog, model, reopenOnNetLogo } from "../state";

/** The latest offer for the open model that the user hasn't answered. */
export const netlogoOffer = signal<{ model: number; offer: NetLogoOffer } | null>(null);

export function listenToFallback() {
  on("model-netlogo-offer", (e) => {
    if (e.model !== model.value?.id) return;
    netlogoOffer.value = e;
    addLog("error", `The native engine stopped: ${e.offer.reason}`);
  });
}

export function NetLogoOfferBanner() {
  const o = netlogoOffer.value;
  const m = model.value;
  const [busy, setBusy] = useState(false);
  if (!o || !m || o.model !== m.id) return null;
  const { text, canReopen } = offerText(o.offer, "model");
  const dismiss = () => { netlogoOffer.value = null; };
  return (
    <div class="disk-banner" role="alert">
      <span class="msg">{text}</span>
      <span class="actions">
        {canReopen && (
          <button class="btn primary" disabled={busy} onClick={async () => {
            setBusy(true);
            if (await reopenOnNetLogo()) dismiss();
            setBusy(false);
          }}>{busy ? "Reopening…" : "Reopen on NetLogo"}</button>
        )}
        {!canReopen && <GetNetLogo note={false} />}
        <button class="btn" onClick={dismiss}>{canReopen ? "Not now" : "Close"}</button>
      </span>
    </div>
  );
}
