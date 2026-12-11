// The one-time chooser at the top of a user's first data panel, for people who have not yet chosen a view
// (the setup wizard asks everyone else). Each button records a choice, so it never returns:
// Use By era, Use By source, and the quiet Not now (keeps By era). The data-step hosts mount it; it shows
// nothing when no choice is due.

import { S } from "./strings";
import { usePlaceDataView } from "./placeview";
import { ViewOptions } from "./ViewOptions";
import "./datastep.css";

export function ViewChooser() {
  const { chooserDue, answerChooser } = usePlaceDataView();
  if (!chooserDue) return null;
  return (
    <section class="ds-chooser" aria-labelledby="ds-chooser-h" data-tour="datastep.view-chooser">
      <h2 id="ds-chooser-h">{S["chooser.title"]}</h2>
      <p>{S["chooser.intro"]}</p>
      <ViewOptions value="eras" tagDefault label={S["wizard.dataview.group_label"]} name="ds-chooser" />
      <p class="muted">{S["view.same_data"]}</p>
      <div class="ds-chooser-actions">
        <button type="button" class="btn primary" onClick={() => void answerChooser("era")}>{S["chooser.keep_era"]}</button>
        <button type="button" class="btn" onClick={() => void answerChooser("source")}>{S["chooser.use_source"]}</button>
        <span class="ds-grow" />
        <button type="button" class="link-btn" onClick={() => void answerChooser("not-now")}>{S["chooser.not_now"]}</button>
      </div>
      <p class="muted">{S["chooser.change_later"]}</p>
    </section>
  );
}
