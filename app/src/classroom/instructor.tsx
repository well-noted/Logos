// What a preset locks for a student, the note saying so, and asking to unlock it.

import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { errorText } from "../ipc";
import { addActivity, instructorMode, model, saveSettings, settings, settingsOpen, showToast } from "../state";
import { confirmDialog } from "../shell/dialog";
import { rolesPatch } from "../roles/roles";
import { userRoles } from "../roles/userroles";
import { refreshExperiments } from "../experiments/panel";
import { MarkdownView } from "./mdeditor";
import { lockReason, outsideRange, rangeNote, unlockPrompt, withChoice } from "./logic";
import { presets, refreshPresets } from "./common";

/** Asked once: a model with presets made outside an assignment is an instructor's, so their
 * editing isn't hidden by surprise when instructor mode is off. */
let offered = false;

export async function offerInstructorMode(id: number) {
  if (offered || instructorMode.value || settings.value.instructorAsked === true || presets.value.length === 0) return;
  const view = await invoke<unknown>("assignment_view", { id }).catch(() => null);
  if (view || offered || model.value?.id !== id) return;
  offered = true;
  const r = await confirmDialog({
    title: "Add the Instructor role?",
    message: `${model.value.name} has presets, which set up experiments for students. The Instructor role shows New preset, editing and `
      + "deleting presets, and making and checking Logos assignments; without it the presets can only be started. "
      + "Settings › Roles and walkthroughs changes this later.",
    okLabel: "Add the Instructor role", cancelLabel: "Not now",
  });
  await saveSettings(r.ok ? rolesPatch([...userRoles(), "instructor"]) : { instructorAsked: true });
  if (r.ok) addActivity("Added the Instructor role");
}

/** In place of an instructor's page for someone without the Instructor role. */
export function InstructorOnly({ what }: { what: string }) {
  return (
    <div class="doc-page">
      <p class="muted">{what} with the Instructor role, which isn't among the roles you chose.</p>
      <button class="btn" onClick={() => { settingsOpen.value = "roles"; }}>Choose roles in Settings</button>
    </div>
  );
}

// ---- in the experiment editor ----------------------------------------------------------------

/** What the preset an experiment was made from sets, and what it locks. */
export function PresetNote({ preset, name, unlocked = [], chosen }: { preset: string; name: string; unlocked?: { name: string; at: string }[]; chosen?: string | null }) {
  const found = presets.value.find((x) => x.name === preset);
  useEffect(() => { refreshPresets(); }, [preset]);
  if (!found) return <p class="muted small" role="note">Made from the preset {preset}, which this model's settings no longer have; nothing is locked.</p>;
  const p = withChoice(found, chosen);
  return (
    <div class="cal-note" role="note" aria-label={`Preset ${p.name}`} style="margin-top: 10px">
      <strong>Made from the preset {p.name}{chosen ? `, varying ${chosen}, the setting you chose` : ""}.</strong>
      {p.instructions.trim() && <MarkdownView md={p.instructions} id={model.value!.id} class="small" />}
      {p.locked.length > 0 && <p class="small" style="margin: 4px 0">Locked, so every run of {name} compares the same thing: {p.locked.map((l) => `${l.name} = ${l.value}`).join(", ")}. A locked setting can still be changed: it asks first, and every report, notebook and run record made afterwards lists the change.</p>}
      {unlocked.length > 0 && <p class="small" style="margin: 4px 0; color: var(--warning)">Unlocked, deviating from the assignment: {unlocked.map((u) => `${u.name} (${u.at.replace("T", " ").slice(0, 16)})`).join(", ")}.</p>}
      {p.parameters.map((q) => rangeNote(p, q.name) && <p class="small" style="margin: 4px 0"><span class="mono">{q.name}</span>: {rangeNote(p, q.name)}</p>)}
    </div>
  );
}

/** Why `variable` is locked in the experiment, from its preset. */
export function presetLock(preset: string | null | undefined, variable: string, chosen?: string | null): string | null {
  const p = presets.value.find((x) => x.name === preset);
  return lockReason(p && withChoice(p, chosen), variable);
}

/** The values outside the range the experiment's preset allows `variable`. */
export function presetRange(preset: string | null | undefined, variable: string, values: string[], chosen?: string | null): string[] {
  const p = presets.value.find((x) => x.name === preset);
  return outsideRange(p && withChoice(p, chosen), variable, values);
}

/** Asks before a locked setting of `exp` is changed; on "Enable anyway", records the unlock
 * and says whether the change may go ahead. */
export async function askUnlock(exp: string, variable: string, why: string): Promise<boolean> {
  const m = model.value;
  if (!m) return false;
  const ok = await ask(unlockPrompt(variable, why),
    { title: "Locked by the assignment", kind: "warning", okLabel: "Enable anyway", cancelLabel: "Cancel" });
  if (!ok) return false;
  try {
    await invoke("experiment_unlock", { id: m.id, name: exp, variable });
    addActivity(`Unlocked ${variable} in ${exp}, deviating from the assignment`);
    await refreshExperiments();
    return true;
  } catch (er) {
    showToast(errorText(er));
    return false;
  }
}
