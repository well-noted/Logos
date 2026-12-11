import { compassVector, isReader } from "../../landscape/publicview";
import { COMPASS, Text, Select, Field, choose, NO_WATER } from "./support";
import { type LegendCtx } from "./context";

/** The river and the canals: where the water is, and what names it. */
export function RiverTab({ c }: { c: LegendCtx }) {
  const {
    props, doc, riverGuess, tab, edit, w, riverMode, canalsOn, setCanalsAsked, showCanals, riverOpen, setRiverOpen, ownRule, setWater,
    reporter, setReporter, reporterBad
  } = c;
  return (
    <>
      {tab === "water" && <>
        <b>Is there a river?</b>
        {riverOpen || riverMode === "none" ? (
          <div class="lp-radios" role="radiogroup" aria-label="Is there a river?">
            {[
              { m: "none", t: "No river on this map", sub: "Nothing is drawn as water." },
              { m: "number", t: "Yes: draw it where water gathers", sub: "Drawn at once from the model's own land. You can change it.", tag: ownRule ? undefined : "Easiest" },
              ownRule
                ? { m: "rule", t: "Yes: the model's own river", sub: "Drawn by a rule the model's author wrote. Best kept as it is.", tag: "Keep it" }
                : { m: "rule", t: "Yes: from a rule in NetLogo code", sub: "For people who write the model's code.", tag: "Advanced" },
            ].map((o) => (
              <button class={`lp-opt${riverMode === o.m ? " on" : ""}`} role="radio" aria-checked={riverMode === o.m} data-tour={`landscape.river-${o.m}`} onClick={() => {
                if (o.m === "none") edit((d) => { d.riverWhere = null; if (d.water) { d.water = { ...d.water, river: null, above: 0 }; if (!d.water.canal && !d.water.order && !d.water.flow && !d.water.names) d.water = null; } }, { key: "river", text: "no river on the map" });
                else if (o.m === "number") { const v = riverGuess ?? props.patchVars[0] ?? null; edit((d) => { d.riverWhere = null; d.water = { ...(d.water ?? NO_WATER), river: v, above: d.water?.above || 0.2 }; }, { key: "river", text: `the river drawn where water gathers (${v})` }); setRiverOpen(false); }
                else { edit((d) => { d.riverWhere = { reporter: reporter && isReader(reporter) ? reporter : "ifelse-value (is-agentset? river) [ ifelse-value (member? self river) [ 1 ] [ 0 ] ] [ 0 ]", dir: d.riverWhere?.dir ?? null }; setReporter(d.riverWhere.reporter); }, { key: "river", text: "the river from a rule" }); setRiverOpen(false); }
              }}><span class="lp-rd" /><span>{o.t}{o.tag && <span class={`lp-tag${o.tag === "Advanced" ? " grey" : ""}`}>{o.tag}</span>}</span><small>{o.sub}</small></button>
            ))}
          </div>
        ) : (
          <div class="lp-group lp-done">
            <span class="lp-ok">✓ {riverMode === "number" ? `River drawn where water gathers, from the model's "${w.river}"` : ownRule ? "The model's own river, drawn by its author's rule" : "River drawn from a rule"}</span>
            <button class="lp-mini" onClick={() => setRiverOpen(true)}>Change</button>
          </div>
        )}
        {riverMode === "number" && <p class="lp-help">Look at the map. If the blue is in the wrong place, draw it from something else:{" "}
          <Select label="The number that is high where the river is" value={w.river ?? ""} options={props.patchVars.map((n) => ({ value: n, label: n }))} onChange={(x) => setWater({ river: x }, `the river drawn from ${x}`)} /></p>}
        {riverMode === "rule" && <details class="lp-sub-d" data-tour="landscape.river-rule"><summary>The rule, for people who write the model's code</summary>
          <Field caption="The rule" help="A NetLogo reporter that gives 1 on river squares and 0 elsewhere. It may only read the model, never change it.">
            <Text multiline label="A NetLogo reporter that only reads, run for each square" value={reporter} onCommit={(x) => { setReporter(x); if (isReader(x)) edit((d) => { d.riverWhere = { reporter: x, dir: d.riverWhere?.dir ?? null }; }, { key: "river-rule", text: "the river's rule" }); }} />
          </Field>
          {reporterBad && <p class="lp-bad">That can only read the model, not change it, and has to be one line.</p>}
          <Field caption="The river runs toward the (its ripples drift that way)">
            <Select label="The way the river runs" value={doc.riverWhere?.dir ?? ""} options={choose(COMPASS, "(do not show)")} onChange={(x) => edit((d) => { if (d.riverWhere) d.riverWhere = { ...d.riverWhere, dir: x && compassVector(x) ? x : null }; }, { key: "river-dir", text: "the way the river runs" })} />
          </Field>
        </details>}
        <b class="lp-q">Canals</b>
        {riverMode !== "none" && <p class="lp-help">The river stays as it is whatever you choose here.</p>}
        <div class="lp-radios" role="radiogroup" aria-label="Canals" data-tour="landscape.canals">
          <button class={`lp-opt${!showCanals ? " on" : ""}`} role="radio" aria-checked={!showCanals} onClick={() => { setCanalsAsked(false); if (canalsOn) setWater({ canal: null, order: null, flow: null, names: null }, "no canals on the map"); }}><span class="lp-rd" /><span>No canals on the map</span><small>{!showCanals ? "Selected. Only the river is drawn." : "Only the river is drawn."}</small></button>
          <button class={`lp-opt${showCanals ? " on" : ""}`} role="radio" aria-checked={showCanals} onClick={() => setCanalsAsked(true)}><span class="lp-rd" /><span>Draw the model's canals too</span></button>
        </div>
        {showCanals && <div class="lp-group">
          <Field caption="Each canal's number" help="The canal's number on each square where there is a canal, 0 elsewhere."><Select label="Each canal's number" value={w.canal ?? ""} options={choose(props.patchVars)} onChange={(x) => setWater({ canal: x || null }, "the canals' numbers")} /></Field>
          <Field caption="Place along the canal" help="How far each square is along its canal, from where the water comes in."><Select label="Place along the canal" value={w.order ?? ""} options={choose(props.patchVars)} onChange={(x) => setWater({ order: x || null }, "the place along each canal")} /></Field>
          <Field caption="Water in the canal (optional)"><Select label="Water in the canal" value={w.flow ?? ""} options={choose(props.patchVars)} onChange={(x) => setWater({ flow: x || null }, "the water in the canals")} /></Field>
          <Field caption="The canals' names (optional)" help="A list of names the model keeps, in the order of the canals' numbers."><Select label="The canals' names" value={w.names ?? ""} options={choose(props.settingVars)} onChange={(x) => setWater({ names: x || null }, "the canals' names")} /></Field>
        </div>}
        {riverMode !== "none" && <details class="lp-sub-d" data-tour="landscape.river-optional">
          <summary>Optional: the river's name and how wide to draw it</summary>
          <Field caption="The river's name on the map"><Text wide label="The river's name on the map" placeholder="For example: Onk Akimel (Salt River)" value={doc.riverLabel ?? ""} onCommit={(x) => edit((d) => { d.riverLabel = x.trim() || null; }, { key: "river-name", text: `the river named "${x}"` })} /></Field>
          {riverMode === "number" && <Field caption={`How wide to draw it: ${w.above <= 0.15 ? "wide" : w.above <= 0.25 ? "medium" : "narrow"}`}>
            <span class="lp-range"><span>Narrower</span><input type="range" min="0.05" max="0.6" step="0.05" value={0.65 - (w.above || 0.2)} aria-label="How wide to draw the river"
              onChange={(e) => setWater({ above: Math.round((0.65 - Number((e.target as HTMLInputElement).value)) * 100) / 100 }, "how wide the river is drawn")} /><span>Wider</span></span>
          </Field>}
        </details>}
      </>}
    </>
  );
}
