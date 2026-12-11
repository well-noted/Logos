// Events from the local API inside the app: edits a client made to an open
// model, Apply, and the Activity entries of every write and refusal. The client's name is
// the actor.

import { on } from "../ipc";
import { type Change, addNotice } from "./approvals";
import { applyResult } from "../interface/editor";
import { refreshExperiments } from "../experiments/panel";
import { withLocation } from "../editor/procedurelocation";
import { addActivity, model, notApplied, problems } from "../state";

/** The last edit a client made, so its Activity entry (which arrives just after) carries the
 * change. */
let lastEdit: { actor: string; change: Change; time: number } | null = null;

export function listenToApi() {
  on("model-edited", (e) => {
    if (e.model !== model.value?.id) return;
    applyResult(e.edit);
    refreshExperiments();
    // A notice, not a toast: it waits in the tray, and the user can open it to see the change.
    // The user's own changes made through Logos (adding the LLM bridge) were reviewed already.
    if (e.actor !== "user") addNotice(e.actor, e.summary || "Changed the model", e.change);
    lastEdit = { actor: e.actor, change: e.change, time: Date.now() };
  });
  on("model-applied", (e) => {
    if (e.model !== model.value?.id) return;
    notApplied.value = !e.compiled;
    problems.value = e.errors.map((x) => ({ text: withLocation(x.message, model.value?.code ?? "", x.detail ? undefined : x.span), source: x.detail || "code", span: x.detail ? undefined : x.span }));
  });
  on("api-activity", (e) => {
    const what = e.outcome === "done" ? e.summary : `${e.summary} (${e.outcome})`;
    const change = e.outcome === "done" && lastEdit && lastEdit.actor === e.actor && Date.now() - lastEdit.time < 5000
      ? lastEdit.change : undefined;
    if (change) lastEdit = null;
    addActivity(what, e.actor, change);
  });
}
