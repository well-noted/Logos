// File > Publish with evidence…, only in a build with the
// `llm-and-publishing` feature: packages the model with its evidence in CoMSES's layout, as an RO-Crate or
// both, then offers the routes. Logos uploads nothing to CoMSES (the person follows the
// checklist on CoMSES's page) and never publishes on Zenodo (it leaves a draft).

import { signal } from "@preact/signals";
import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { openPath, revealItemInDir } from "@tauri-apps/plugin-opener";
import { errorText } from "../ipc";
import { addActivity, model, showToast } from "../state";
import { confirmDialog } from "../shell/dialog";
import { open as openUrl } from "../links";
import { featureOn } from "../features";
import { FORMS, type PastResults, type PublishForm, firstChosen, missingText, zenodoPackage } from "./logic";
import { $t } from "../i18n";

export const publishOpen = signal(false);

const COMSES_ADD = "https://www.comses.net/codebases/add/";

export function openPublish() {
  if (featureOn("llm-and-publishing") && model.value) publishOpen.value = true;
}

interface Described {
  description: {
    title: string; version: string; license: string | null; resultsLicense: string | null;
    authors: { name: string; orcid?: string }[]; derivedFrom: { title: string; license: string | null } | null;
  };
  missing: { defaulted: string[]; required: string[] };
}

interface Packaged {
  packages: { layout: string; dir: string; files: unknown[]; bytes: number }[];
  checklist: string | null;
  licenses: { sentence: string };
  missing: { required: string[] };
  warnings: string[];
  repository: { dir: string; tag: string; next: string[] } | null;
}

interface GithubDefaults { owner: string | null; repo: string; problem: string | null }
interface Pushed { url: string; releaseUrl: string | null; private: boolean }

interface Draft { id: string; html: string; files: string[] }

export function PublishDialog() {
  const m = model.value;
  const [described, setDescribed] = useState<Described | null>(null);
  const [past, setPast] = useState<PastResults[]>([]);
  const [chosen, setChosen] = useState<string[]>([]);
  /** The runs kept with the model (`runs/<name>/`), and those ticked to go in: all of them to begin with. */
  const [keptRuns, setKeptRuns] = useState<{ folder: string; name: string }[]>([]);
  const [runsChosen, setRunsChosen] = useState<string[]>([]);
  const [form, setForm] = useState<PublishForm>("comses");
  const [github, setGithub] = useState(false);
  const [working, setWorking] = useState(false);
  const [done, setDone] = useState<Packaged | null>(null);
  const [sandbox, setSandbox] = useState(true);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [ghOwner, setGhOwner] = useState("");
  const [ghRepo, setGhRepo] = useState("");
  const [ghRelease, setGhRelease] = useState(false);
  const [ghProblem, setGhProblem] = useState("");
  const [pushed, setPushed] = useState<Pushed | null>(null);
  const [error, setError] = useState("");
  const close = () => { publishOpen.value = false; };

  useEffect(() => {
    if (!m) return;
    invoke<Described>("publish_describe", { id: m.id }).then(setDescribed).catch((e) => setError(errorText(e)));
    invoke<PastResults[]>("results_past", { id: m.id })
      .then((p) => { setPast(p); setChosen(firstChosen(p)); })
      .catch(() => {});
    invoke<{ kind: string; folder: string; name: string }[]>("landscape_runs", { id: m.id })
      .then((rs) => { const k = (rs ?? []).filter((r) => r.kind === "kept"); setKeptRuns(k); setRunsChosen(k.map((r) => r.folder)); })
      .catch(() => { setKeptRuns([]); setRunsChosen([]); });
  }, [m?.id]);
  if (!m) return null;

  const make = async () => {
    setWorking(true);
    setError("");
    try {
      const r = await invoke<Packaged>("publish_package", { id: m.id, form, results: chosen, runs: runsChosen, github: github && form !== "ro-crate" });
      setDone(r);
      if (r.repository) {
        invoke<GithubDefaults>("publish_github_defaults", { id: m.id })
          .then((g) => { setGhOwner(g.owner ?? ""); setGhRepo(g.repo); setGhProblem(g.problem ?? ""); })
          .catch((e) => setGhProblem(errorText(e)));
      }
      addActivity(`Packaged ${described?.description.title ?? "the model"} for publishing: ${r.packages.map((p) => p.dir).join(", ")}`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking(false);
    }
  };

  const toZenodo = async () => {
    const pkg = done && zenodoPackage(done.packages);
    if (!pkg) return;
    const where = sandbox ? "Zenodo's sandbox (sandbox.zenodo.org)" : "Zenodo";
    const ok = await confirmDialog({
      title: "Make a Zenodo draft?",
      message: `Logos will upload ${pkg} as one zip to ${where} with its description, using the token stored for it, and leave it a draft. Nothing is published: you review it and publish it on Zenodo yourself.`,
      okLabel: "Make the draft",
    });
    if (!ok.ok) return;
    setWorking(true);
    setError("");
    try {
      const d = await invoke<Draft>("publish_zenodo", { package: pkg, sandbox });
      setDraft(d);
      addActivity(`Made Zenodo draft ${d.id} (not published): ${d.html}`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking(false);
    }
  };

  const toGithub = async () => {
    const repo = done?.repository;
    const pkg = done?.packages.find((p) => p.layout === "comses");
    if (!repo || !pkg) return;
    const ok = await confirmDialog({
      title: "Push to GitHub?",
      message: `Logos will create the PRIVATE repository ${ghOwner}/${ghRepo} on GitHub with your own gh login, and push the branch main and the tag ${repo.tag} from ${repo.dir} to it${ghRelease ? ", then make a GitHub release of the tag with the package zip attached" : ""}. Nothing is made public: to do that, change the repository's visibility on GitHub yourself.`,
      okLabel: "Create and push",
    });
    if (!ok.ok) return;
    setWorking(true);
    setError("");
    try {
      const r = await invoke<Pushed>("publish_github_push", { id: m.id, package: pkg.dir, repository: repo.dir, tag: repo.tag, owner: ghOwner, repo: ghRepo, release: ghRelease });
      setPushed(r);
      addActivity(`Pushed ${repo.tag} to the private GitHub repository ${ghOwner}/${ghRepo}: ${r.url}`);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setWorking(false);
    }
  };

  const d = described?.description;
  const toggle = (dir: string) => setChosen((c) => (c.includes(dir) ? c.filter((x) => x !== dir) : [...c, dir]));
  return (
    <div class="overlay" onClick={close} onKeyDown={(e) => { if (e.key === "Escape") close(); }}>
      <div class="settings confirm" role="dialog" aria-modal="true" aria-labelledby="pub-h" onClick={(e) => e.stopPropagation()} style="max-width: 640px">
        <header><h2 id="pub-h">Publish with evidence</h2></header>
        <div class="body">
          {d && (
            <p style="margin: 0">
              <strong>{d.title}</strong> {d.version}, by {d.authors.length ? d.authors.map((a) => a.name).join(", ") : "no authors named yet"}.
              {" "}The model's license: {d.license ?? "not chosen"}. The results' license: {d.resultsLicense ?? "none (unlicensed)"}.
              {d.derivedFrom && ` Based on ${d.derivedFrom.title}${d.derivedFrom.license ? `, licensed ${d.derivedFrom.license}` : ""}; its attribution travels with the package.`}
            </p>
          )}
          {described && described.missing.required.length > 0 && <p class="muted" style="margin: 0">{missingText(described.missing.required)}</p>}
          {!done && (
            <>
              <fieldset style="border: none; padding: 0; margin: 0">
                <legend>Package as</legend>
                {FORMS.map((f) => (
                  <label key={f.form} style="display: block">
                    <input type="radio" name="pub-form" checked={form === f.form} onChange={() => setForm(f.form)} /> {f.label}: <span class="muted">{f.detail}</span>
                  </label>
                ))}
              </fieldset>
              <fieldset style="border: none; padding: 0; margin: 0">
                <legend>Results to include</legend>
                {past.length === 0 && <p class="muted" style="margin: 0">No results yet: run an experiment first, so the package has evidence of its runs.</p>}
                {past.map((r) => (
                  <label key={r.dir} style="display: block">
                    <input type="checkbox" checked={chosen.includes(r.dir)} onChange={() => toggle(r.dir)} /> {r.experiment} <span class="muted">{r.started ?? r.dir}</span>
                  </label>
                ))}
              </fieldset>
              {keptRuns.length > 0 && <fieldset style="border: none; padding: 0; margin: 0">
                <legend>Kept runs to include</legend>
                <p class="muted" style="margin: 0">Runs kept with the model on its 3D tab. Each goes in as a dataset of its own; the runs the model's authors made always go in.</p>
                {keptRuns.map((r) => (
                  <label key={r.folder} style="display: block">
                    <input type="checkbox" checked={runsChosen.includes(r.folder)} onChange={() => setRunsChosen((c) => (c.includes(r.folder) ? c.filter((x) => x !== r.folder) : [...c, r.folder]))} /> {r.name} <span class="muted">{r.folder}</span>
                  </label>
                ))}
              </fieldset>}
              <label style={form === "ro-crate" ? "opacity: 0.5" : ""}>
                <input type="checkbox" checked={github && form !== "ro-crate"} disabled={form === "ro-crate"} onChange={(e) => setGithub((e.target as HTMLInputElement).checked)} />{" "}
                Also make a git repository for CoMSES's GitHub import (committed and tagged here; pushing it to GitHub is a separate, confirmed step)
              </label>
              <div class="actions" style="justify-content: flex-end">
                <button class="btn" onClick={close}>Cancel</button>
                <button class="btn primary" disabled={working || !described} onClick={() => void make()}>{working ? "Packaging…" : "Make the packages"}</button>
              </div>
            </>
          )}
          {done && (
            <>
              <ul style="margin: 0">
                {done.packages.map((p) => (
                  <li key={p.dir}>
                    {p.layout === "comses" ? "CoMSES's layout" : "RO-Crate"}: {p.files.length} files{" "}
                    <button class="link-btn" onClick={() => void revealItemInDir(p.dir).catch(() => {})}>Show</button>
                  </li>
                ))}
              </ul>
              <p style="margin: 0">{done.licenses.sentence}</p>
              {done.warnings.length > 0 && (
                <ul class="muted" style="margin: 0">{done.warnings.map((w) => <li key={w}>{w}</li>)}</ul>
              )}
              {done.checklist && (
                <p style="margin: 0">
                  To upload to CoMSES, follow the checklist and fill in its page:{" "}
                  <button class="link-btn" onClick={() => void openPath(done.checklist!).catch(() => showToast($t("publish.can_t_open_the_checklist")))}>Open the checklist</button>{" "}
                  <button class="link-btn" onClick={() => openUrl(COMSES_ADD)}>Open CoMSES's page</button>
                </p>
              )}
              {done.repository && (
                <div>
                  <p style="margin: 0">A git repository with the tag {done.repository.tag} is ready. Next:</p>
                  <ol style="margin: 0">{done.repository.next.map((s) => <li key={s}>{s}</li>)}</ol>
                </div>
              )}
              {done.repository && !pushed && (
                <fieldset style="border: none; padding: 0; margin: 0">
                  <legend>Push to GitHub (private)</legend>
                  <p class="muted" style="margin: 0">Uses your own GitHub login through gh; Logos never sees a token. The repository is created private. To make it public, change its visibility on GitHub yourself.</p>
                  {ghProblem && <p style="margin: 0">{ghProblem}</p>}
                  <p style="margin: 0">
                    <label>Owner <input value={ghOwner} onInput={(e) => setGhOwner((e.target as HTMLInputElement).value)} /></label>{" / "}
                    <label>Repository <input value={ghRepo} onInput={(e) => setGhRepo((e.target as HTMLInputElement).value)} /></label>
                  </p>
                  <label style="display: block"><input type="checkbox" checked={ghRelease} onChange={(e) => setGhRelease((e.target as HTMLInputElement).checked)} /> Also make a GitHub release of {done.repository.tag} with the package zip attached</label>
                  <button class="btn small" disabled={working || !ghOwner.trim() || !ghRepo.trim()} onClick={() => void toGithub()}>Create the private repository and push…</button>
                </fieldset>
              )}
              {pushed && (
                <p style="margin: 0">
                  Pushed to the private repository{" "}
                  <button class="link-btn" onClick={() => openUrl(pushed.url)}>{pushed.url}</button>.
                  {pushed.releaseUrl && <>{" "}<button class="link-btn" onClick={() => openUrl(pushed.releaseUrl!)}>Open the release</button></>}
                  {" "}It is private: to make it public (CoMSES imports public repositories only), change its visibility on GitHub.
                </p>
              )}
              {!draft && (
                <p style="margin: 0">
                  <label><input type="checkbox" checked={sandbox} onChange={(e) => setSandbox((e.target as HTMLInputElement).checked)} /> Zenodo's sandbox (for a trial)</label>{" "}
                  <button class="btn small" disabled={working} onClick={() => void toZenodo()}>Make a Zenodo draft…</button>
                </p>
              )}
              {draft && (
                <p style="margin: 0">
                  Draft {draft.id} is on Zenodo, not published.{" "}
                  <button class="link-btn" onClick={() => openUrl(draft.html)}>Review and publish it on Zenodo</button>
                </p>
              )}
              <div class="actions" style="justify-content: flex-end">
                <button class="btn primary" onClick={close}>Close</button>
              </div>
            </>
          )}
          {error && <p role="alert" style="margin: 0; color: var(--error, #c00)">{error}</p>}
        </div>
      </div>
    </div>
  );
}
