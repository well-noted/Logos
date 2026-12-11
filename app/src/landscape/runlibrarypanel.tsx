// The run library ("Kept runs") on the 3D tab: the runs kept with Keep this run and the model authors' runs, in one panel the size and
// look of Legend and labels. Each run: a picture, its name, when it was kept, how long it ran, its settings, and its start number (the
// random seed) under Details; Open, Compare with, Rename, Show in folder and Delete (with a confirm; it removes only that run's folder).
// A run made with an earlier version of the model says so and offers Make it again. Logic: runlibrary.ts.

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { errorText } from "../ipc";
import { changedSettings, keptWhen, lengthWords, readEntry, settingsLine, sortRuns, type RunEntry } from "./runlibrary";
import { $t } from "../i18n";

export interface RunLibraryProps {
  modelId: number;
  /** The model file's folder, for Show in folder. */
  modelDir: string | null;
  /** Opened from Compare: choosing a run is the point, so Compare with is the main action. */
  from: "toolbar" | "compare";
  /** The folder of a run kept just now, tagged in the list. */
  justKept: string | null;
  /** What one step is called ("month"), and the model's plain names for its settings. */
  unit: string;
  plain: (name: string) => string;
  /** The model's own settings: a run's card lists only those it changed. */
  defaults: Record<string, number | boolean | string>;
  /** A number that changes when the list should be read again (a run was kept). */
  refresh: number;
  onOpen: (r: RunEntry) => void;
  onCompare: (r: RunEntry) => void;
  /** A run renamed or deleted (the 3D tab forgets a compare with it). */
  onChanged: (old: string, now: string | null, name: string | null) => void;
  onClose: () => void;
}

function Picture({ id, folder, has }: { id: number; folder: string; has: boolean }) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (!has) return;
    let u: string | null = null, gone = false;
    void invoke<string | ArrayBuffer | number[] | null>("landscape_run_picture_get", { id, folder }).then((b) => {
      if (gone || !b) return;
      // The host answers with a data URL (`data:image/png;base64,…`).
      if (typeof b === "string") { setUrl(b); return; }
      const bytes = b instanceof ArrayBuffer ? new Uint8Array(b) : Uint8Array.from(b);
      u = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
      setUrl(u);
    }).catch(() => {});
    return () => { gone = true; if (u) URL.revokeObjectURL(u); };
  }, [id, folder, has]);
  return url ? <img class="rl-pic" src={url} alt={$t("runlibrarypanel.the_land_at_the_end_of")} /> : <span class="rl-pic rl-nopic">{$t("runlibrarypanel.no_picture")}</span>;
}

export function RunLibrary(p: RunLibraryProps) {
  const [runs, setRuns] = useState<RunEntry[] | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [said, setSaid] = useState<{ ok: boolean; text: string } | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [newName, setNewName] = useState("");
  const [deleting, setDeleting] = useState<string | null>(null);
  const [making, setMaking] = useState<string | null>(null);
  const [details, setDetails] = useState<string | null>(null);
  const [allOf, setAllOf] = useState<string | null>(null);
  const load = async () => {
    try { setRuns(sortRuns(((await invoke<Record<string, unknown>[]>("landscape_runs", { id: p.modelId })) ?? []).map(readEntry))); setErr(null); }
    catch (e) { setRuns([]); setErr(errorText(e)); }
  };
  useEffect(() => { void load(); }, [p.modelId, p.refresh]);

  const rename = async (r: RunEntry) => {
    const name = newName.trim();
    setRenaming(null);
    if (!name || name === r.name) return;
    try {
      const folder = await invoke<string>("landscape_run_rename", { id: p.modelId, folder: r.folder, name });
      p.onChanged(r.folder, folder, name);
      setSaid({ ok: true, text: `Renamed "${name}". The new name is kept with the model.` });
      await load();
    } catch (e) { setSaid({ ok: false, text: errorText(e) }); }
  };
  const remove = async (r: RunEntry) => {
    setDeleting(null);
    try {
      await invoke("landscape_run_delete", { id: p.modelId, folder: r.folder });
      p.onChanged(r.folder, null, null);
      setSaid({ ok: true, text: `Deleted "${r.name}". The model and the other runs are as they were.` });
      await load();
    } catch (e) { setSaid({ ok: false, text: errorText(e) }); }
  };
  const again = async (r: RunEntry) => {
    setMaking(r.folder); setSaid(null);
    try {
      await invoke("landscape_run_remake", { id: p.modelId, folder: r.folder });
      setSaid({ ok: true, text: `"${r.name}" was made again in today's version of the model, with the same settings and start number.` });
      p.onChanged(r.folder, r.folder, r.name);
      await load();
    } catch (e) { setSaid({ ok: false, text: errorText(e) }); }
    setMaking(null);
  };
  const reveal = (r: RunEntry) => {
    if (!p.modelDir) return;
    const sep = p.modelDir.includes("\\") ? "\\" : "/";
    void revealItemInDir(`${p.modelDir}${sep}${r.folder.replace(/\//g, sep)}`).catch((e) => setSaid({ ok: false, text: errorText(e) }));
  };

  const kept = (runs ?? []).filter((r) => r.kind === "kept"), authors = (runs ?? []).filter((r) => r.kind === "reference");
  const card = (r: RunEntry) => {
    const main = p.from === "compare";
    return (
      <div class={`rl-card${r.stale ? " rl-stale" : ""}${p.justKept === r.folder ? " rl-new" : ""}`} key={r.folder} data-tour={`landscape.run-${r.kind}`}>
        <div class="rl-top">
          <Picture id={p.modelId} folder={r.folder} has={r.hasPicture} />
          <div class="rl-tx">
            {renaming === r.folder ? <>
              <input class="lp-text lp-wide" aria-label={$t("runlibrarypanel.the_run_s_new_name")} value={newName} ref={(el) => el?.focus()}
                onInput={(e) => setNewName((e.target as HTMLInputElement).value)}
                onKeyDown={(e) => { if (e.key === "Enter") void rename(r); if (e.key === "Escape") setRenaming(null); }} />
              <span class="rl-hint">Enter keeps the new name; Esc leaves it as it was.</span>
            </> : <b class="rl-name">{r.name}{p.justKept === r.folder && <span class="lp-tag">{$t("runlibrarypanel.just_kept")}</span>}{r.stale && <span class="lp-tag rl-amber">{$t("runlibrarypanel.earlier_version")}</span>}{r.olderStamp && <span class="lp-tag grey">{$t("runlibrarypanel.older_record")}</span>}</b>}
            <span>{keptWhen(r.created)} · {lengthWords(r.steps, p.unit)}</span>
            {Object.keys(r.settings).length > 0 && <span class="rl-set">{changedSettings(r.settings, p.defaults).length ? settingsLine(r.settings, p.plain, changedSettings(r.settings, p.defaults)) : "The model's own settings"}</span>}
            {details === r.folder
              ? <span class="rl-set">{$t("runlibrarypanel.start_number_the_random_seed")} <b>{r.seed ?? "not kept"}</b>. The same start number and settings give the same run, to the last number.
                {Object.keys(r.settings).length > 0 && (allOf === r.folder
                  ? <span class="rl-all">All its settings: {settingsLine(r.settings, p.plain)}</span>
                  : <button class="lp-link rl-more" onClick={() => setAllOf(r.folder)}>{$t("runlibrarypanel.show_all_its_settings")}</button>)}
                {" "}<button class="lp-link" onClick={() => setDetails(null)}>{$t("runlibrarypanel.less")}</button></span>
              : <button class="lp-link rl-more" onClick={() => setDetails(r.folder)}>{$t("runlibrarypanel.details")}</button>}
          </div>
        </div>
        {r.stale && <div class="rl-warn">
          <span>{$t("runlibrarypanel.made_with_an_earlier_version_of")}</span>
          {r.kind === "kept" && <><button class="wt-btn" disabled={making !== null} onClick={() => void again(r)}>{making === r.folder ? "Making it again… this takes a little while" : "Make it again"}</button>
            <small>{$t("runlibrarypanel.runs_it_again_in_today_s")}</small></>}
        </div>}
        {r.olderStamp && <div class="rl-warn">
          <span>{$t("runlibrarypanel.kept_by_an_older_logos_which")}</span>
          {r.kind === "kept" && <><button class="wt-btn" disabled={making !== null} onClick={() => void again(r)}>{making === r.folder ? "Making it again… this takes a little while" : "Make it again"}</button>
            <small>{$t("runlibrarypanel.runs_it_again_in_today_s")}</small></>}
        </div>}
        {deleting === r.folder ? (
          <div class="rl-confirm" role="alertdialog" aria-label={`Delete "${r.name}"?`}>
            <span><b>Delete "{r.name}"?</b> {$t("runlibrarypanel.this_removes_only_this_run_nothing")}</span>
            <span class="lp-acts"><button class="wt-btn" onClick={() => setDeleting(null)}>{$t("runlibrarypanel.cancel")}</button><button class="wt-btn rl-danger" onClick={() => void remove(r)}>{$t("runlibrarypanel.delete_this_run")}</button></span>
          </div>
        ) : (
          <div class="rl-acts">
            <button class={`wt-btn${main ? "" : " go"}`} data-tour="landscape.run-open" onClick={() => p.onOpen(r)} title={$t("runlibrarypanel.show_this_run_on_the_3d")}>{$t("runlibrarypanel.open")}</button>
            <button class={`wt-btn${main ? " go" : ""}`} data-tour="landscape.run-compare" onClick={() => p.onCompare(r)} title={$t("runlibrarypanel.side_by_side_with_your_run")}>{$t("runlibrarypanel.compare_with")}</button>
            {r.kind === "kept" && <button class="lp-mini" onClick={() => { setRenaming(r.folder); setNewName(r.name); }}>{$t("runlibrarypanel.rename")}</button>}
            <button class="lp-mini" disabled={!p.modelDir} onClick={() => reveal(r)}>{$t("runlibrarypanel.show_in_folder")}</button>
            {r.kind === "kept" && <button class="lp-mini" data-tour="landscape.run-delete" onClick={() => setDeleting(r.folder)}>{$t("runlibrarypanel.delete")}</button>}
          </div>
        )}
        {r.kind === "reference" && <span class="rl-hint">{$t("runlibrarypanel.comes_with_the_model_so_it")}</span>}
      </div>
    );
  };

  return (
    <aside class="lp rl" aria-label={$t("runlibrarypanel.kept_runs")} data-tour="landscape.library" data-tour-keep>
      <div class="lp-head"><b>{$t("runlibrarypanel.kept_runs")}</b><button class="lp-close" onClick={p.onClose} aria-label={$t("runlibrarypanel.close_this_panel")} title={$t("runlibrarypanel.close")}>×</button></div>
      <p class="lp-top">{$t("runlibrarypanel.runs_kept_with_this_model_in")}</p>
      {p.from === "compare" && <p class="rl-choose">{$t("runlibrarypanel.choose_a_run_to_see_beside")}</p>}
      <div class="lp-body"><div>
        {runs === null && <p class="lp-help">{$t("runlibrarypanel.reading_the_runs")}</p>}
        {err && <p class="lp-bad">{err}</p>}
        <b class="rl-h">Kept by you {runs && <span class="lp-help">({kept.length}{kept.length > 1 ? ", newest first" : ""})</span>}</b>
        {runs && kept.length === 0 && <p class="lp-help">{$t("runlibrarypanel.none_yet_at_the_end_of")} <b>{$t("runlibrarypanel.keep_this_run")}</b> {$t("runlibrarypanel.to_keep_it_here")}</p>}
        {kept.map(card)}
        {authors.length > 0 && <><b class="rl-h">{$t("runlibrarypanel.comes_with_the_model")}</b>{authors.map(card)}</>}
      </div></div>
      {said && <div class={`lp-savebar ${said.ok ? "lp-saved" : "lp-unsaved"}`} role="status"><span class="lp-state"><span class="lp-dot" />{said.text}</span></div>}
    </aside>
  );
}
