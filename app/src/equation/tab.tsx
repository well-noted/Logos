// The Equation in code tab (Model > Add to this model > Add an equation to my code…): choose an
// equation from the Module Library, say which of the model's patch variables it reads and where
// its result goes, preview what applying adds to the model, and apply it as one undo step. It is
// the counterpart of the Environmental modules tab (ecology.tsx), whose styles it shares. The host
// commands are behind host.ts.

import { useEffect, useRef, useState } from "preact/hooks";
import { ElementList } from "../editor/diffview";
import { addActivity, applyCode, model, notApplied, saveCopyThenRetry, showToast } from "../state";
import { PanelError } from "../toolpanels/writedenied";
import { equationApply, equationCatalog, equationError, equationPreview, equationState } from "./host";
import {
  alreadyApplied, appliedWords, argumentRequired, buildParams, callText, callInSetupDisabledReason, canApply, defaultForm, fileText, footerText,
  groupBySubject, kindOf, listOrder, pageOnlyText, problems, sameNumbersText, statusChip, statusText, UNDO_LINE, unavailableText,
} from "./logic";
import { requestedEquation } from "./open";
import type { EquationApplied, EquationCatalog, EquationDesc, EquationForm, EquationPreview, EquationState } from "./types";
import { $t } from "../i18n";

export function EquationDoc() {
  const m = model.value;
  const wanted = requestedEquation.value;
  const [catalog, setCatalog] = useState<EquationCatalog | null>(null);
  const [st, setSt] = useState<EquationState | null>(null);
  const [sel, setSel] = useState("");
  const [forms, setForms] = useState<Record<string, EquationForm>>({});
  const [tab, setTab] = useState<"settings" | "changes">("settings");
  const [preview, setPreview] = useState<EquationPreview | null>(null);
  const [done, setDone] = useState<EquationApplied | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  /** Counts loads, so an older answer never replaces a newer one. */
  const loads = useRef(0);

  const load = async () => {
    const mm = model.value;
    if (!mm) return;
    const seq = ++loads.current;
    try {
      const s = await equationState(mm.id);
      if (seq === loads.current) { setSt(s); setError(null); }
    } catch (e) { if (seq === loads.current) setError(equationError(e)); }
  };

  useEffect(() => {
    equationCatalog().then(setCatalog).catch((e) => setCatalogError(equationError(e)));
  }, []);

  // The model's code changing (Undo, an edit in the Code tab) can change what the equations see.
  useEffect(() => { void load(); }, [m?.id, m?.code]);

  // The equation a caller named, else the first one that can be put in code.
  useEffect(() => {
    if (!catalog) return;
    const ordered = listOrder(catalog.equations);
    if (wanted && ordered.some((e) => e.id === wanted)) {
      setSel(wanted); requestedEquation.value = null; setTab("settings"); setDone(null); setPreview(null);
    } else if (!sel && ordered.length > 0) setSel(ordered[0].id);
  }, [catalog, wanted]);

  const desc = catalog?.equations.find((e) => e.id === sel);
  const entry = st?.equations.find((e) => e.id === sel);
  const form = desc && st ? forms[sel] ?? defaultForm(desc, entry, st.patchVariables) : null;
  const kind = desc ? kindOf(desc) : "patch-layer";
  const blockers = desc && form && st ? problems(desc, form, st) : [];
  const finished = !!desc && !!form && alreadyApplied(entry, form);
  const formKey = JSON.stringify(form);

  // The preview follows the settings being edited, when they are complete: on the Changes tab,
  // and for a reporter on its settings too, whose call is the host's (the preview's callTemplate).
  useEffect(() => {
    if (!m || !desc || !form || (tab !== "changes" && kind !== "reporter") || !canApply(desc)) return;
    if (blockers.length > 0) { setPreview(null); return; }
    let live = true;
    const t = setTimeout(() => {
      equationPreview(m.id, buildParams(desc, form))
        .then((p) => { if (live) { setPreview(p); setError(null); } })
        .catch((e) => { if (live) { setPreview(null); setError(equationError(e)); } });
    }, 250);
    return () => { live = false; clearTimeout(t); };
  }, [m?.id, sel, formKey, tab, blockers.length]);

  if (!m) return <div class="doc-page"><p class="muted">Open a model to add an equation to its code.</p></div>;
  if (!catalog || !st) return <div class="doc-page"><p class="muted">{catalogError ?? error ?? "Loading…"}</p></div>;

  const groups = groupBySubject(catalog.equations);
  const setForm = (patch: Partial<EquationForm>) => {
    if (!form) return;
    setForms({ ...forms, [sel]: { ...form, ...patch } });
    setDone(null);
  };
  const pick = (id: string) => { setSel(id); setPreview(null); setDone(null); setError(null); };

  const finish = (r: EquationApplied, where: string) => {
    if (r.state && Array.isArray(r.state.equations)) setSt(r.state); else void load();
    setDone(r);
    setPreview(null);
    setError(null);
    addActivity(`${r.summary || `Added ${r.procedure}`}${where}`);
    showToast(r.summary || `Added ${r.procedure} to the model`);
  };

  const apply = async () => {
    if (!desc || !form) return;
    setBusy(true);
    try { finish(await equationApply(m.id, buildParams(desc, form)), ""); } catch (e) { setError(equationError(e)); }
    setBusy(false);
  };

  /** The write was refused (a read-only place): a copy in the user's folder, then Apply there. */
  const applyThere = async () => {
    if (!desc || !form) return;
    const params = buildParams(desc, form);
    setBusy(true);
    const made = await saveCopyThenRetry(async () => {
      const nm = model.value;
      if (!nm) return;
      finish(await equationApply(nm.id, params), ", in the copy");
    }, { id: "equation", kind: "equation" });
    if (made) { setError(null); await load(); }
    setBusy(false);
  };

  const reason = !desc ? null
    : !desc.available ? unavailableText(desc)
    : kind === "page-only" ? pageOnlyText(desc)
    : finished ? (kind === "reporter"
        ? "Already in the model: its library file is included. The values above change the call shown; copy it into your code (Apply writes nothing more)."
        : "Already in the model under this name, with these settings. Tick the box Call it at the end of setup to add the call, or copy the call into your code.")
    : blockers[0] ?? null;
  const setupWhy = callInSetupDisabledReason(st.hasSetup);

  return (
    <div class="doc-page bh eco eq" data-tour="equation.page">
      <header class="bh-head">
        <div>
          <h2>Equation in code</h2>
          <p class="muted small">
            Equations from the Module Library, written into your model's code as plain NetLogo: a library file beside the model, and either a
            procedure that fills a patch variable or a reporter you call yourself. The model still runs in NetLogo without Logos.
          </p>
        </div>
      </header>

      <div class="subtabs bh-tabs" role="tablist">
        <button role="tab" data-tour="equation.tab-settings" aria-selected={tab === "settings"} onClick={() => setTab("settings")}>Equation and settings</button>
        {(!desc || kind !== "page-only") && (
          <button role="tab" data-tour="equation.tab-changes" aria-selected={tab === "changes"} onClick={() => setTab("changes")}>Changes to the model</button>
        )}
      </div>

      {error && <PanelError error={error} busy={busy} onCopy={() => void applyThere()} />}

      {done && (
        <div class="eq-done" role="status" data-tour="equation.done">
          <strong>{done.summary || `Added ${done.procedure} to the model.`}</strong>
          <ul class="small">
            {done.files.map((f) => <li><span class="mono">{f.name}</span> {f.wrote ? "copied beside the model" : "was already there, kept"}</li>)}
            {done.addedVariables.length > 0 && <li>Patch variable added: <span class="mono">{done.addedVariables.join(", ")}</span></li>}
            {done.kind === "reporter"
              ? <li>Reporter available: <span class="mono">{done.procedure}</span>{done.callTemplate && <> &mdash; call it as <code>{done.callTemplate}</code></>}</li>
              : <li>Procedure added: <span class="mono">{done.procedure}</span></li>}
            {done.setupCall && <li>Call added to setup: <span class="mono">{done.setupCall}</span></li>}
            {done.notes.map((n) => <li>{n}</li>)}
          </ul>
          <p class="muted small">{UNDO_LINE}</p>
        </div>
      )}

      {tab === "settings" && (
        <div class="bh-rule">
          <section class="bh-paradigms" aria-label="Equations" data-tour="equation.list">
            {groups.map((g) => (
              <div class="eq-subject" data-subject={g.subject}>
                <h3 class="eq-subject-head">{g.subject}</h3>
                {g.topics.map((t) => (
                  <div class="eq-topic">
                    {t.topic && <h4 class="eq-topic-head muted small">{t.topic}</h4>}
                    {t.equations.map((e) => {
                      const on = e.id === sel;
                      const applied = st.equations.find((x) => x.id === e.id)?.applied;
                      return (
                        <button class={"bh-paradigm" + (on ? " selected" : "") + (e.available ? "" : " eq-gray")} aria-pressed={on}
                          aria-disabled={e.available ? undefined : "true"} data-equation={e.id} onClick={() => pick(e.id)}>
                          <strong>{e.label}<StatusChip e={e} />{applied && <small class="eq-tag">In the model</small>}</strong>
                          <span>{e.available ? e.description : (e.unavailableReason || "Not available yet.")}</span>
                        </button>
                      );
                    })}
                  </div>
                ))}
              </div>
            ))}
          </section>

          {desc && form && (
            <section class="bh-details">
              <div class="bh-section">
                <h3>{desc.label}</h3>
                <p>{desc.description}</p>
                <p class="muted small">{desc.reference.trim() || "No citation recorded."}</p>
                <p class="small" data-tour="equation.status"><StatusChip e={desc} /> <span class="muted">{statusText(desc.status)}</span></p>
                {desc.evidence && <p class="muted small" data-tour="equation.evidence">Basis: {desc.evidence}</p>}
                {desc.source && <p class="muted small" data-tour="equation.source">Source: {desc.source}</p>}
              </div>

              {!desc.available ? (
                <div class="bh-section">
                  <p class="eq-unavailable" role="note" data-tour="equation.unavailable">{unavailableText(desc)}</p>
                  <p class="muted small">Nothing is added to the model for this equation yet.</p>
                </div>
              ) : kind === "page-only" ? (
                <PageOnlyView e={desc} />
              ) : kind === "reporter" ? (
                <ReporterPane e={desc} form={form} entry={entry} call={blockers.length === 0 ? preview?.callTemplate ?? null : null} onArgs={(args) => setForm({ args })} />
              ) : (
                <>
                  <div class="bh-section" data-tour="equation.files">
                    <h4>Files it brings</h4>
                    {desc.files.length === 0 ? <p class="muted small">None: the procedure is the whole equation.</p> : (
                      <ul class="eco-list small">
                        {desc.files.map((f) => {
                          const s = entry?.files.find((x) => x.name === f);
                          return <li><span class="mono">{f}</span>{s && <span class="muted"> &mdash; {fileText(s)}</span>}</li>;
                        })}
                      </ul>
                    )}
                  </div>

                  <div class="bh-section" data-tour="equation.inputs">
                    <h4>What it reads</h4>
                    <p class="muted small">Each input is one of the model's patch variables, in the unit shown.</p>
                    <table class="bh-options">
                      <thead><tr><th>Input</th><th>Patch variable</th></tr></thead>
                      <tbody>
                        {desc.inputs.map((i) => {
                          const value = form.inputs[i.name] ?? "";
                          const found = entry?.inputs.find((x) => x.name === i.name)?.found;
                          const hint = found === true || typeof found === "string" ? "Found in your model." : null;
                          return (
                            <tr>
                              <td>
                                <span class="mono">{i.name}</span> <span class="muted small">({i.unit})</span>
                                <div class="muted small">{i.description}</div>
                              </td>
                              <td>
                                <select value={value} aria-label={`Patch variable for ${i.name}`} data-tour={`equation.input.${i.name}`}
                                  onChange={(e) => setForm({ inputs: { ...form.inputs, [i.name]: (e.target as HTMLSelectElement).value } })}>
                                  <option value="">{st.patchVariables.length ? "Choose a patch variable" : "No patch variables in the model"}</option>
                                  {st.patchVariables.map((v) => <option value={v}>{v}</option>)}
                                </select>
                                {value
                                  ? (hint ? <div class="muted small">{hint}</div> : null)
                                  : <div class="bh-warn small">Not found in your model: choose one{st.patchVariables.length ? "" : ", or add it to patches-own first"}.</div>}
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>

                  {desc.result && (
                    <div class="bh-section" data-tour="equation.result">
                      <h4>Where the result goes</h4>
                      <label class="eq-field">
                        <span>Result variable <span class="muted small">({desc.result.unit})</span></span>
                        <input type="text" class="mono" value={form.result} placeholder={desc.result.name} aria-label="Result variable"
                          onInput={(e) => setForm({ result: (e.target as HTMLInputElement).value })} />
                      </label>
                      <p class="muted small">{desc.result.description}</p>
                      {entry?.resultDeclared && <p class="muted small">The model already declares this variable, so it is not declared again.</p>}
                    </div>
                  )}

                  <div class="bh-section" data-tour="equation.procedure">
                    <h4>The procedure</h4>
                    <label class="eq-field">
                      <span>Procedure name</span>
                      <input type="text" class="mono" value={form.procedure} placeholder={desc.procedure} aria-label="Procedure name"
                        onInput={(e) => setForm({ procedure: (e.target as HTMLInputElement).value })} />
                    </label>
                    <p class="muted small">Run it with <code>{form.procedure.trim() || desc.procedure}</code> wherever the model needs the result.</p>
                  </div>

                  {desc.arguments.length > 0 && (
                    <div class="bh-section" data-tour="equation.arguments">
                      <h4>Values it takes</h4>
                      <p class="muted small">Each value is a NetLogo expression. Those without a starting value are needed only when the call goes in setup.</p>
                      <table class="bh-options">
                        <thead><tr><th>Value</th><th>NetLogo expression</th></tr></thead>
                        <tbody>
                          {desc.arguments.map((a) => {
                            const need = argumentRequired(a.default, form.callInSetup);
                            const empty = !(form.args[a.name] ?? "").trim();
                            return (
                              <tr>
                                <td>
                                  <span class="mono">{a.name}</span> <span class="muted small">{a.unit ? `(${a.unit})` : ""}</span>
                                  <div class="muted small">{a.description}</div>
                                </td>
                                <td>
                                  <input type="text" class="mono" value={form.args[a.name] ?? ""} placeholder={a.default ?? "needed for the call in setup"} aria-label={`Value for ${a.name}`}
                                    onInput={(e) => setForm({ args: { ...form.args, [a.name]: (e.target as HTMLInputElement).value } })} />
                                  {need && empty && <div class="bh-warn small">Needed for the call in setup.</div>}
                                  {!need && empty && argumentRequired(a.default, true) && <div class="muted small">No value yet: the call you write must give one, for example <code>{callText(desc, { ...form, args: { ...form.args, [a.name]: "…" } })}</code>.</div>}
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>
                  )}

                  <div class="bh-section" data-tour="equation.setup">
                    <h4>In the model</h4>
                    <label class="bh-inline">
                      <input type="checkbox" checked={form.callInSetup && !setupWhy} disabled={!!setupWhy} data-tour="equation.call-in-setup"
                        onChange={(e) => setForm({ callInSetup: (e.target as HTMLInputElement).checked })} />
                      Call it at the end of setup
                    </label>
                    {setupWhy
                      ? <p class="muted small" data-tour="equation.setup-why">{setupWhy}</p>
                      : <p class="muted small">Adds <code>{form.procedure.trim() || desc.procedure}</code> as the last line of <code>setup</code>. Left off, the model calls it where it needs it.</p>}
                    {entry?.applied && (
                      <p class="small">Already in this model as <span class="mono">{entry.procedure}</span>{entry.called ? ", called in setup" : ", not called in setup"}.</p>
                    )}
                  </div>
                </>
              )}
            </section>
          )}
        </div>
      )}

      {tab === "changes" && (
        <div class="bh-code" data-tour="equation.changes">
          {!desc ? null : !desc.available ? <p class="eq-unavailable">{unavailableText(desc)}</p>
            : kind === "page-only" ? <p class="muted">{pageOnlyText(desc)}</p>
            : blockers.length > 0 ? (
              <>
                <p class="muted">The changes can be shown once these are settled:</p>
                <ul class="small">{blockers.map((b) => <li>{b}</li>)}</ul>
              </>
            )
            : !preview ? <p class="muted">{error ? "Nothing can be shown for these settings." : "Working out the changes…"}</p>
            : <PreviewView p={preview} />}
        </div>
      )}

      <footer class="bh-foot">
        <span class="muted small" data-tour="equation.state">
          {reason && !done ? reason : done ? appliedWords(done, form?.callInSetup ?? false) : footerText(finished, form?.callInSetup ?? false, kind)}
          {done && notApplied.value ? " The code changed but is not running yet: press Apply code changes." : ""}
          <br />{UNDO_LINE}
        </span>
        {done && notApplied.value && <button class="btn" onClick={() => void applyCode()}>Apply code changes</button>}
        {finished && desc && form && canApply(desc) && (
          <button class="btn" title={callText(desc, form)} onClick={() => { void navigator.clipboard?.writeText(callText(desc, form)); showToast(`Copied: ${callText(desc, form)}`); }}>Copy the call</button>
        )}
        {tab === "settings" && desc && canApply(desc) && <button class="btn" onClick={() => setTab("changes")}>Review changes</button>}
        {kind !== "page-only" && (
          <button class="btn primary" data-tour="equation.apply" disabled={busy || !desc?.available || finished || blockers.length > 0} onClick={() => void apply()}>
            {busy ? "Applying…" : "Apply"}
          </button>
        )}
      </footer>
    </div>
  );
}

function PreviewView({ p }: { p: EquationPreview }) {
  const same = sameNumbersText(p.sameNumbers);
  return (
    <>
      <p>{p.summary}</p>
      <p><span class={"eq-badge" + (same.same ? " ok" : "")} data-tour="equation.same-numbers">{same.text}</span></p>
      <h4>{p.kind === "reporter" ? "The reporter in the library file" : "The procedure added to the model"}</h4>
      <pre class="bh-nls mono">{p.procedureText}</pre>
      {p.kind === "reporter" && p.callTemplate && (
        <>
          <h4>How you call it</h4>
          <pre class="bh-nls mono" data-tour="equation.call-preview">{p.callTemplate}</pre>
          <p class="muted small">Nothing is inserted into your procedures; put the call where the model needs it.</p>
        </>
      )}
      {p.setupCall && (
        <>
          <h4>The call added to setup</h4>
          <pre class="bh-nls mono">{p.setupCall}</pre>
        </>
      )}
      {p.addedVariables.length > 0 && <p class="small">New patch variable: <span class="mono">{p.addedVariables.join(", ")}</span></p>}
      <h4>Files beside the model</h4>
      <ul class="eco-list small">
        {p.files.map((f) => (
          <li>
            <span class="mono">{f.name}</span> <span class={"eq-tag" + (f.status === "different" ? " warn" : "")}>{f.action}</span>{" "}
            <span class="muted">{fileText(f)}</span>
          </li>
        ))}
      </ul>
      {p.notes.length > 0 && <ul class="eco-list small">{p.notes.map((n) => <li>{n}</li>)}</ul>}
      <h4>The model's code</h4>
      {!p.change || p.change.unchanged ? <p class="muted small">No changes to the model file.</p> : <ElementList elements={p.change.elements ?? []} />}
    </>
  );
}

function StatusChip({ e }: { e: EquationDesc }) {
  return <small class={"eq-chip eq-chip-" + (e.status ?? "none")} title={statusText(e.status)} data-status={e.status}>{statusChip(e.status)}</small>;
}

/** The settings of a reporter: the library file, what it takes (unit, default), what it returns, and the call a model writes. */
/** `call` is the host's call for these values (its preview), or null while it is not known or a value is missing: the catalog's template, with the names, is shown then. */
function ReporterPane({ e, form, entry, call, onArgs }: {
  e: EquationDesc; form: EquationForm; entry: EquationState["equations"][number] | undefined; call: string | null; onArgs: (args: Record<string, string>) => void;
}) {
  const shown = call ?? e.callTemplate ?? "";
  return (
    <>
      <div class="bh-section" data-tour="equation.files">
        <h4>Files it brings</h4>
        <ul class="eco-list small">
          {e.files.map((f) => {
            const s = entry?.files.find((x) => x.name === f);
            return <li><span class="mono">{f}</span>{s && <span class="muted"> &mdash; {fileText(s)}</span>}</li>;
          })}
        </ul>
        <p class="muted small">Applying copies {e.files.length > 1 ? "these files" : "this file"} beside the model and adds the include. The reporter <code>{e.reporter}</code> is then ready to call.</p>
      </div>

      <div class="bh-section" data-tour="equation.arguments">
        <h4>Values it takes</h4>
        <p class="muted small">In the order a call lists them. Each value is a NetLogo expression; leave one empty to use its starting value. One with no starting value must be given.</p>
        <table class="bh-options">
          <thead><tr><th>Value</th><th>Unit</th><th>Starting value</th><th>NetLogo expression</th></tr></thead>
          <tbody>
            {e.arguments.map((a) => (
              <tr>
                <td><span class="mono">{a.name}</span><div class="muted small">{a.description}</div></td>
                <td class="small">{a.unit || "none"}</td>
                <td class="small mono">{a.default ?? "none"}</td>
                <td>
                  <input type="text" class="mono" value={form.args[a.name] ?? ""} placeholder={a.default ?? a.name} aria-label={`Value for ${a.name}`}
                    onInput={(ev) => onArgs({ ...form.args, [a.name]: (ev.target as HTMLInputElement).value })} />
                  {argumentRequired(a.default, false, "reporter") && !(form.args[a.name] ?? "").trim() && <div class="bh-warn small">Needed: it has no starting value.</div>}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      {e.returns && (
        <div class="bh-section" data-tour="equation.returns">
          <h4>What it gives back</h4>
          <p><span class="mono">{e.returns.name}</span>{e.returns.unit && <span class="muted small"> ({e.returns.unit})</span>}</p>
          <p class="muted small">{e.returns.description}</p>
        </div>
      )}

      <div class="bh-section" data-tour="equation.call">
        <h4>The call</h4>
        <pre class="bh-nls mono" data-tour="equation.call-template">{shown}</pre>
        <p class="muted small">Put this where the model needs the number. Applying does not edit your procedures.</p>
        {e.usesRandom && <p class="muted small">This reporter draws random numbers; the order of the draws is stated in the code.</p>}
        {e.sameNumbers && <p><span class="eq-badge ok" data-tour="equation.same-numbers">{e.sameNumbers}</span></p>}
        {entry?.applied && <p class="small">Already in this model{entry.called ? ", and the model's code calls it" : ", but nothing in the model's code calls it yet"}.</p>}
      </div>
    </>
  );
}

/** A code-only equation: what it is, where it comes from, and the code to copy. No Apply. */
function PageOnlyView({ e }: { e: EquationDesc }) {
  const code = e.code ?? "";
  return (
    <>
      <div class="bh-section" data-tour="equation.context">
        <h4>About this equation</h4>
        <p>{e.description}</p>
        {e.reference.trim() && <p class="muted small">{e.reference.trim()}</p>}
        <p class="muted small">{pageOnlyText(e)}</p>
      </div>
      <div class="bh-section" data-tour="equation.code">
        <h4>The code</h4>
        {code ? (
          <>
            <pre class="bh-nls mono">{code}</pre>
            <button class="btn" onClick={() => { void navigator.clipboard?.writeText(code); showToast($t("equation.tab.copied_the_code")); }}>Copy the code</button>
          </>
        ) : <p class="muted small">The code for this equation is not ready yet.</p>}
      </div>
    </>
  );
}
