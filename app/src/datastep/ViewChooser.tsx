// The one-time chooser at the top of a user's first data panel, for people who have not yet chosen a view
// (the setup wizard asks everyone else). Pressing a card selects it; each button records a choice, so the
// chooser never returns: Use By era, Use By source, and the quiet Not now (keeps By era). The selection
// only marks which "Use" button is the primary one; what is stored is what the pressed button says. The
// data-step hosts mount it; it shows nothing when no choice is due.

import { useState } from "preact/hooks";
import { S } from "./strings";
import { usePlaceDataView } from "./placeview";
import { ViewOptions } from "./ViewOptions";
import type { PlaceDataView } from "./placeviewlogic";
import { primaryUseButton } from "./viewoptionslogic";
import "./datastep.css";

export function ViewChooser() {
  const { chooserDue, answerChooser } = usePlaceDataView();
  const [selected, setSelected] = useState<PlaceDataView>("eras");
  if (!chooserDue) return null;
  const primary = primaryUseButton(selected);
  return (
    <section class="ds-chooser" aria-labelledby="ds-chooser-h" data-tour="datastep.view-chooser">
      <h2 id="ds-chooser-h">{S["chooser.title"]}</h2>
      <p>{S["chooser.intro"]}</p>
      <ViewOptions value={selected} onPick={setSelected} tagDefault label={S["wizard.dataview.group_label"]} name="ds-chooser" />
      <p class="muted">{S["view.same_data"]}</p>
      <div class="ds-chooser-actions">
        <button type="button" class={primary === "era" ? "btn primary" : "btn"} onClick={() => void answerChooser("era")}>{S["chooser.keep_era"]}</button>
        <button type="button" class={primary === "source" ? "btn primary" : "btn"} onClick={() => void answerChooser("source")}>{S["chooser.use_source"]}</button>
        <span class="ds-grow" />
        <button type="button" class="link-btn" onClick={() => void answerChooser("not-now")}>{S["chooser.not_now"]}</button>
      </div>
      <p class="muted">{S["chooser.change_later"]}</p>
    </section>
  );
}
