import { Text, Select, Field, hex } from "./support";
import { type LegendCtx } from "./context";

/** The key's lines, each with its color and words. */
export function ColorsTab({ c }: { c: LegendCtx }) {
  const { props, doc, tab, edit, cv, setCv, values, focusKey, keyName, setKeyLabel, setKeyColor, mine, unnamed, editClass } = c;
  return (
    <>
      {tab === "colors" && <>
        <p class="lp-help">Each line of the key on the map is a box here, in the same order. Type a new name and the key changes as you type. Click a color square to change the color.</p>
        {props.keyRows.length === 0 && <p class="lp-help">The key shows on the plain-language view of the map (Look: Natural).</p>}
        {props.keyRows.map((r) => {
          const f = focusKey !== null && r.edit && keyName(r.edit) === focusKey;
          const colorable = r.edit && r.edit.kind !== "agents" && r.edit.kind !== "river";
          return (
            <div class={`lp-keyrow${f ? " lp-focus" : ""}`} key={r.key} data-tour={`landscape.key-${r.key}`}>
              {colorable ? <input class="lp-color" type="color" aria-label={`The color of "${r.label}"`} value={hex(r.color)}
                onChange={(e) => setKeyColor(r.edit!, (e.target as HTMLInputElement).value, r.label)} />
                : <span class="lp-sw" style={{ background: `rgb(${r.color.join(",")})` }} />}
              {r.edit ? <Text wide label={`What the key calls this: ${r.label}`} value={r.label} select={!!f}
                onLive={(x) => props.onPreview({ key: r.key, label: x })} onCommit={(x) => { setKeyLabel(r.edit!, x, r.label); props.onPreview(null); }} />
                : <span class="lp-fixed" title="The map writes this line itself">{r.label}</span>}
            </div>
          );
        })}
        <details class="lp-sub-d" open={unnamed.length > 0 && values !== undefined && mine.length === 0}>
          <summary>Kinds of land not in the key yet{values ? ` (${unnamed.length})` : ""}</summary>
          <Field caption="Sort the land into kinds by" help="A number the model keeps for every square of the map, such as its kind of land. Leave it unless the colors look wrong.">
            <Select label="What the map is colored by" value={cv} options={props.patchVars.map((n) => ({ value: n, label: n }))} onChange={setCv} />
          </Field>
          <button class="wt-btn" aria-pressed={props.picking !== null} onClick={() => props.setPicking(props.picking ? null : cv)}>{props.picking ? "Now click the map… (press here to cancel)" : "Not sure which is which? Click the map"}</button>
          {values === undefined && <p class="lp-help">Reading the values…</p>}
          {values === null && <p class="lp-help">This number takes too many values to name them one by one.</p>}
          {unnamed.map((v) => {
            const sw = props.swatchFor(cv, v);
            return (
              <div class={`lp-keyrow${focusKey === `class:${cv.toLowerCase()}:${v}` ? " lp-focus" : ""}`} key={v}>
                {sw ? <span class="lp-sw" style={{ background: `rgb(${sw.join(",")})` }} /> : <span class="lp-sw lp-sw-none" />}
                <span class="lp-value" title="The number the model uses for this kind of land">{v}</span>
                <Text label={`What to call the patches where ${cv} is ${v}`} placeholder="Name it to add it to the key" value="" onCommit={(x) => editClass(v, { label: x })} />
              </div>
            );
          })}
          <label class="lp-check"><input type="checkbox" checked={doc.look} onChange={(e) => edit((d) => { d.look = (e.target as HTMLInputElement).checked; }, { key: "look", text: "the plain-language view first" })} /> Open this model's 3D map in the plain-language view</label>
        </details>
      </>}
    </>
  );
}
