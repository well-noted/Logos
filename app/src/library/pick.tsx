// The two panels' side of handing a module over from the Module Library. A module picked on its library page waits in
// `modulePick`; the panel (Agent behavior or Environmental modules) takes it when it has loaded, chooses
// it, and shows a banner. Nothing changes in the model until Apply there. Kept here so the panels need
// a hook, a banner and a link, not a rewrite.

import { useEffect, useState } from "preact/hooks";
import "./library.css";
import { modulePick, openLibrary, type ModulePick } from "./open";

/** Takes the module picked for `panel`, once the panel `ready`: calls `choose(id)` and returns the pick to show. */
export function usePick(panel: ModulePick["panel"], ready: boolean, choose: (id: string) => void): [ModulePick | null, () => void] {
  const [picked, setPicked] = useState<ModulePick | null>(null);
  const waiting = modulePick.value;
  useEffect(() => {
    const p = modulePick.peek();
    if (!ready || !p || p.panel !== panel) return;
    modulePick.value = null;
    choose(p.id);
    setPicked(p);
  }, [ready, waiting]);
  return [picked, () => setPicked(null)];
}

/** The banner on a panel that opened with a module chosen. `note` says what Apply would replace, when it would. */
export function PickBanner({ pick, onDismiss, note }: { pick: ModulePick; onDismiss: () => void; note?: string | null }) {
  return (
    <div class="ml-pick" role="status" data-testid="module-pick">
      <span class="grow">
        Picked in the Module Library: <b>{pick.name}</b>. Check the settings, then Apply; nothing changes in the model until you do.
        {note && <> <span class="muted">{note}</span></>}
      </span>
      <button class="link-btn" onClick={() => openLibrary({ module: pick.id })}>Learn more in the Module Library</button>
      <button class="link-btn" onClick={onDismiss}>Dismiss</button>
    </div>
  );
}

/** A quiet link from a panel's reference line to the module's page. */
export function LearnMore({ id }: { id: string }) {
  return <button class="link-btn ml-learn" onClick={() => openLibrary({ module: id })}>Learn more in the Module Library ›</button>;
}
