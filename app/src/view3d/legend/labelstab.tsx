import { Text, Field } from "./support";
import { type LegendCtx } from "./context";

/** The place labels, and placing one by a click on the map. */
export function LabelsTab({ c }: { c: LegendCtx }) {
  const { props, doc, tab, edit, openLabel, setOpenLabel } = c;
  return (
    <>
      {tab === "labels" && <>
        <p class="lp-help">A name pinned to a place, with an optional line people see when they point at it.</p>
        {!props.canPlace && <p class="lp-help">This map has no real-world position yet, so labels cannot be placed on it.</p>}
        <button class={`wt-btn${props.placing ? " go" : ""} lp-add`} disabled={!props.canPlace} aria-pressed={props.placing} data-tour="landscape.add-label" onClick={() => props.setPlacing(!props.placing)}>
          {props.placing ? "Now click the map… (Esc cancels)" : "+ Add a label"}</button>
        {doc.places.map((p, i) => {
          const open = openLabel === i;
          return (
            <div class={`lp-card${open ? " lp-open" : ""}`} key={i} data-tour={`landscape.label-${i}`}>
              <div class="lp-cardtop"><b>{open && i === doc.places.length - 1 && p.label === "New place" ? "Your new label" : p.label}</b>
                <span class="lp-acts">
                  {!open && <button class="lp-mini" onClick={() => setOpenLabel(i)}>Edit</button>}
                  <button class="lp-mini" onClick={() => { edit((d) => { d.places.splice(i, 1); }, { key: `place-rm:${i}:${Date.now()}`, text: `the label "${p.label}" removed` }); setOpenLabel(null); }}>Remove</button>
                </span></div>
              {open ? <>
                <Field caption="Name on the map">
                  <Text wide label="The label's name on the map" placeholder="Type the label's name" value={p.label} select={p.label === "New place"}
                    onLive={(x) => props.onPreview({ place: i, label: x, note: p.note })}
                    onCommit={(x) => { edit((d) => { if (d.places[i]) { if (x.trim()) d.places[i].label = x; else d.places.splice(i, 1); } }, { key: `place:${i}`, text: `a label, "${x}"` }); props.onPreview(null); }} />
                </Field>
                <Field caption="What people see when they point at or tap it (optional)">
                  <Text wide label="What people see when they point at or tap the label" placeholder="For example: a railroad town founded in 1913" value={p.note ?? ""}
                    onLive={(x) => props.onPreview({ place: i, label: p.label, note: x || null })}
                    onCommit={(x) => { edit((d) => { if (d.places[i]) d.places[i].note = x.trim() || null; }, { key: `place-note:${i}`, text: `a line for "${p.label}"` }); props.onPreview(null); }} />
                </Field>
                <span class="lp-ok">✓ The map shows it as you type: it is lit on the map now.{p.note ? " The ⓘ beside the name means it has a line of explanation." : ""}</span>
                <button class="lp-mini" onClick={() => setOpenLabel(null)}>Done</button>
              </> : <span class="lp-help">{p.note ? p.note : "No line of explanation yet."}</span>}
            </div>
          );
        })}
      </>}
    </>
  );
}
