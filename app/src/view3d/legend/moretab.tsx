import { isReader } from "../../landscape/publicview";
import { Text, Select, Field } from "./support";
import { type LegendCtx } from "./context";

/** The saved run, the settings of the picture, and the lines this panel does not understand. */
export function MoreTab({ c }: { c: LegendCtx }) {
  const {
    props, doc, tab, edit, pendingCount, setPendingCount, recAt, setRecAt, refExtended, recBusy, setRecBusy, recSaid, setRecSaid, countBad
  } = c;
  return (
    <>
      {tab === "more" && <>
        <Field caption="The sentence under the title" help="The first sentences show; a button opens the rest.">
          <Text multiline label="The sentence under the title" placeholder="Fields watered by canals dug from a river…" value={doc.about ?? ""} onCommit={(x) => edit((d) => { d.about = x.trim() || null; }, { key: "about", text: "the sentence under the title" })} />
        </Field>
        <details class="lp-sub-d">
          <summary>Counts, such as "12 of 40 fields watered" ({doc.counts.length})</summary>
          <p class="lp-help">Worked out by two short NetLogo reporters that can only read the model.</p>
          {doc.counts.map((c, i) => (
            <div class="lp-card" key={i}><span>{c.label}: <code>{c.part}</code> of <code>{c.whole}</code></span>
              <button class="lp-mini" onClick={() => edit((d) => { d.counts.splice(i, 1); }, { key: `count-rm:${Date.now()}`, text: `the count "${c.label}" removed` })}>Remove</button></div>
          ))}
          <div class="lp-card">
            <Field caption="What is being counted"><Text wide label="What is being counted" placeholder="fields watered" value={pendingCount.label} onCommit={(x) => setPendingCount((p) => ({ ...p, label: x }))} /></Field>
            <Field caption="How many (a NetLogo reporter)"><Text wide label="How many: a NetLogo reporter that only reads" placeholder="count patches with [land-cover = 3]" value={pendingCount.part} onCommit={(x) => setPendingCount((p) => ({ ...p, part: x }))} /></Field>
            <Field caption="Out of how many (a NetLogo reporter)"><Text wide label="Out of how many: a NetLogo reporter" placeholder="count patches with [land-cover >= 1]" value={pendingCount.whole} onCommit={(x) => setPendingCount((p) => ({ ...p, whole: x }))} /></Field>
            {countBad && <p class="lp-bad">A count can only read the model: it cannot change anything, and has to be one line.</p>}
            <button class="wt-btn" disabled={!pendingCount.label.trim() || !isReader(pendingCount.part) || !isReader(pendingCount.whole)} onClick={() => { edit((d) => { d.counts.push({ label: pendingCount.label.trim(), part: pendingCount.part, whole: pendingCount.whole }); }, { key: `count-new:${Date.now()}`, text: `a count, "${pendingCount.label.trim()}"` }); setPendingCount({ label: "", part: "", whole: "" }); }}>Add this count</button>
          </div>
        </details>
        <details class="lp-sub-d">
          <summary>The run the model's authors made</summary>
          <p class="lp-help">A run of the model kept beside it as files by its authors (with soil conservation, say). Compare shows it beside your run; nothing is run again. Your own runs are kept with Keep this run, at the end of a run.</p>
          {doc.reference ? <>
            <Field caption="What it is called"><Text wide label="What the authors' run is called" value={doc.reference.label} onCommit={(x) => edit((d) => { if (d.reference && x.trim()) d.reference.label = x; }, { key: "ref-label", text: `the authors' run called "${x}"` })} /></Field>
            <Field caption="Its folder, inside the model's folder"><Text wide label="Its folder, inside the model's folder" value={doc.reference.folder} onCommit={(x) => edit((d) => { if (d.reference && x.trim() && !x.includes("..")) d.reference.folder = x.trim(); }, { key: "ref-folder", text: "the authors' run's folder" })} /></Field>
            {refExtended && <p class="lp-help">It is set up by the model's own line, which also gives the values to set{doc.reference.others.some((x) => x.startsWith("steps:")) ? ", how many steps to run" : ""}{doc.reference.others.some((x) => x.startsWith("seed:")) ? " and its start number (the random seed)" : ""}: <code>{[doc.reference.scenario, ...doc.reference.others].join(" ")}</code>. Change it in the Code tab; here you can make it again.</p>}
            {!refExtended && <Field caption="The setting that makes it a different case"><Select label="The setting that names the case" value={doc.reference.scenario} options={props.settingVars.map((n) => ({ value: n, label: n }))} onChange={(x) => edit((d) => { if (d.reference) d.reference.scenario = x; }, { key: "ref-scenario", text: "the authors' run's setting" })} /></Field>}
            <p class="lp-help">{!props.recording ? "Looking for it…" : !props.recording.found ? "It has not been made yet." : props.recording.stale ? "It was made from an earlier version of the model, so it may not match: make it again." : "It is there and matches the saved model."}</p>
            {!refExtended && <Field caption={`Make it with ${doc.reference.scenario} at`}><Text label="The value of the setting for the authors' run" placeholder={String(props.settingDefault(doc.reference.scenario) ?? "")} value={recAt} onCommit={setRecAt} /></Field>}
            <button class="wt-btn" disabled={recBusy} onClick={() => {
              const v = refExtended ? null : recAt.trim() ? Number(recAt) : props.settingDefault(doc.reference!.scenario);
              if (!refExtended && (v === null || !Number.isFinite(v))) { setRecSaid({ ok: false, text: "Give the number to make it at." }); return; }
              setRecBusy(true); setRecSaid(null);
              props.makeRecording(v).then((t) => setRecSaid({ ok: true, text: t })).catch((e) => setRecSaid({ ok: false, text: String(e?.message ?? e) })).finally(() => setRecBusy(false));
            }}>{recBusy ? "Making it… this takes a little while" : props.recording?.found ? "Make it again" : "Make it now"}</button>
            {props.recording?.unsaved && <p class="lp-bad">The model has changes that are not saved. Save it first: the run is made from the saved file.</p>}
            {recSaid && <p class={recSaid.ok ? "lp-help" : "lp-bad"} role="status">{recSaid.text}</p>}
            <button class="lp-mini" onClick={() => edit((d) => { d.reference = null; }, { key: "ref", text: "no authors' run" })}>Stop using it</button>
          </> : <button class="wt-btn" disabled={!props.settingVars.length} onClick={() => edit((d) => { d.reference = { label: "A usual year", folder: "reference/usual-year", scenario: props.settingVars[0] ?? "", others: [] }; }, { key: "ref", text: "an authors' run" })}>Add a run made by the model's authors</button>}
        </details>
        {doc.leftover.length > 0 && (
          <details class="lp-sub-d">
            <summary>Lines this panel does not understand ({doc.leftover.length})</summary>
            <p class="lp-help">These stay in the code exactly as they are. Remove one here, or edit it in the Code tab.</p>
            {doc.leftover.map((l, i) => (
              <div class="lp-left" key={l + i}><code>{l}</code><button class="lp-mini" onClick={() => edit((d) => { const j = d.leftover.indexOf(l); if (j >= 0) d.leftover.splice(j, 1); }, { key: `left:${i}:${Date.now()}`, text: "a line removed" })}>Remove</button></div>
            ))}
          </details>
        )}
      </>}
    </>
  );
}
