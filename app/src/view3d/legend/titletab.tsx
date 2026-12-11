import { OPS, isSwitch, ruleLine, shadowedBy } from "../legendlogic";
import { Text, Select, Field } from "./support";
import { type LegendCtx } from "./context";

/** The title, the settings it shows, the counts and the cases. */
export function TitleTab({ c }: { c: LegendCtx }) {
  const {
    props, doc, plain, tab, edit, now, win, editRule, setEditRule, newRule, setNewRule, setTryName, tryValue, setTryValue, ruleVars,
    numberNames, tryN, tried, setRule, moveRule
  } = c;
  return (
    <>
      {tab === "title" && <>
        <div class="lp-now" data-tour="landscape.title-now">
          <div class="lp-e">Right now{props.when ? `, ${props.when}` : ""}, the title says</div>
          <div class="lp-name">{win ? doc.scenarios[win.index].label : "(nothing: no rule matches)"}</div>
          <div class="lp-why">{win ? `Because of rule ${win.index + 1}: ${plain(doc.scenarios[win.index].name)} is ${isSwitch(doc.scenarios[win.index].name) ? (win.value ? "on" : "off") : win.value}.` : "Add a rule, or change one so it matches."}</div>
        </div>
        {numberNames.length > 0 && doc.scenarios.length > 0 && <div class="lp-group lp-try" data-tour="landscape.title-try">
          <div class="lp-sent"><b>Try it:</b> with <Select label="The setting to try" value={tryN} options={[...new Set([...doc.scenarios.filter((s) => !isSwitch(s.name)).map((s) => s.name), ...numberNames])].map((n) => ({ value: n, label: plain(n) }))} onChange={setTryName} />
            at <input class="lp-text lp-num" type="text" inputMode="decimal" aria-label="A number to try" value={tryValue} onInput={(e) => setTryValue((e.target as HTMLInputElement).value)} /></div>
          <div class="lp-res">{tried === undefined ? "Type a number: the answer shows here." : tried ? <>The title would say <b>{doc.scenarios[tried.index].label}</b> (rule {tried.index + 1}).</> : "No rule would match: there would be no title line."}</div>
        </div>}
        <div class="lp-rhead"><div><b>Rules for the title ({doc.scenarios.length})</b><p class="lp-help">The first rule from the top that matches sets the title.</p></div>
          <button class="wt-btn" disabled={!ruleVars.length} data-tour="landscape.add-rule" onClick={() => {
            const name = doc.scenarios.find((x) => !isSwitch(x.name))?.name ?? numberNames[0] ?? ruleVars[0] ?? "";
            const nowV = now.get(name);
            const start = isSwitch(name) ? (nowV === 1 ? 0 : 1) : Number.isFinite(nowV) ? Math.floor(nowV as number) + 1 : 1;
            edit((d) => { d.scenarios.unshift({ name, op: isSwitch(name) ? "=" : ">=", value: start, label: "A new title" }); }, { key: `rule-new:${Date.now()}`, text: "a new title rule" });
            setNewRule(0); setEditRule(0);
          }}>+ Add a rule</button></div>
        {doc.scenarios.map((r, i) => {
          const sh = shadowedBy(doc.scenarios, i), open = editRule === i, wins = win?.index === i;
          if (!open) return (
            <div class={`lp-rline${wins ? " wins" : ""}`} key={i} data-tour={`landscape.rule-${i}`}>
              <span class="lp-n">{i + 1}</span>
              <span class="lp-txt">{ruleLine(r, plain)} {wins && <span class="lp-tag">Sets the title now</span>}
                {sh >= 0 && <span class="lp-warn">Never used: rule {sh + 1} matches first. <button class="lp-link" onClick={() => moveRule(i, sh)}>Move it above rule {sh + 1}</button></span>}</span>
              <span class="lp-acts">
                <button class="lp-mini" disabled={i === 0} aria-label={`Move rule ${i + 1} up`} onClick={() => moveRule(i, i - 1)}>↑</button>
                <button class="lp-mini" disabled={i === doc.scenarios.length - 1} aria-label={`Move rule ${i + 1} down`} onClick={() => moveRule(i + 1, i)}>↓</button>
                <button class="lp-mini" onClick={() => { setEditRule(i); setNewRule(null); }}>Edit</button>
              </span>
            </div>
          );
          return (
            <div class={`lp-rule${wins ? " wins" : ""}`} key={i} data-tour={`landscape.rule-${i}`}>
              {newRule === i && <div class="lp-newtag">Your new rule. It goes first, so it sets the title whenever it matches. It starts just above the value now, so the title stays as it is until you set the number.</div>}
              <div class="lp-sent">When <Select label="The setting" value={r.name} options={ruleVars.map((n) => ({ value: n, label: plain(n) }))}
                onChange={(x) => setRule(i, { name: x, ...(isSwitch(x) ? { op: "=", value: 1 } : {}) }, `rule ${i + 1}: ${plain(x)}`)} /></div>
              <div class="lp-sent">
                {isSwitch(r.name)
                  ? <Select label="On or off" value={r.value >= 1 ? "1" : "0"} options={[{ value: "1", label: "is on" }, { value: "0", label: "is off" }]} onChange={(x) => setRule(i, { op: "=", value: Number(x) }, `rule ${i + 1}: is ${x === "1" ? "on" : "off"}`)} />
                  : <><Select label="When it" value={r.op} options={OPS.map((o) => ({ value: o.op, label: o.label }))} onChange={(x) => setRule(i, { op: x }, `rule ${i + 1}`)} />
                    <Text label="The number" value={String(r.value)} onCommit={(x) => { const n = Number(x); if (Number.isFinite(n)) setRule(i, { value: n }, `rule ${i + 1}: ${n}`); }} /></>}
                , the title says:</div>
              <Text wide label="What the title says" placeholder="For example: A dry year" value={r.label} select={newRule === i && r.label === "A new title"}
                onCommit={(x) => { if (x.trim()) setRule(i, { label: x }, `rule ${i + 1}: "${x}"`); }} />
              {wins && <div class="lp-ok">✓ This rule sets the title now</div>}
              {sh >= 0 && <><div class="lp-warn">Rule {sh + 1} matches first, so this one is never used.</div><button class="wt-btn go" onClick={() => moveRule(i, sh)}>↑ Move it above rule {sh + 1}</button></>}
              <div class="lp-acts"><button class="lp-mini" onClick={() => { setEditRule(null); setNewRule(null); }}>Done</button>
                <button class="lp-mini" onClick={() => { edit((d) => { d.scenarios.splice(i, 1); }, { key: `rule-rm:${Date.now()}`, text: `rule ${i + 1} removed` }); setEditRule(null); setNewRule(null); }}>Remove this rule</button></div>
            </div>
          );
        })}
        <details class="lp-sub-d">
          <summary>What the title shows ({doc.shows.length})</summary>
          <p class="lp-help">A setting's value under the title, such as "River flow: 8", with a note that gives the number a scale.</p>
          {doc.shows.map((s, i) => (
            <div class="lp-card" key={i}>
              <Field caption="The setting"><Select label="The setting" value={s.name} options={props.settingVars.map((n) => ({ value: n, label: n }))} onChange={(x) => edit((d) => { if (d.shows[i]) d.shows[i].name = x; }, { key: `show:${i}`, text: `the title shows ${x}` })} /></Field>
              <Field caption="What to call it"><Text wide label="What to call it" value={s.label} onCommit={(x) => edit((d) => { if (d.shows[i]) { if (x.trim()) d.shows[i].label = x; else d.shows.splice(i, 1); } }, { key: `show:${i}`, text: `"${x}" in the title` })} /></Field>
              <Field caption="A note that gives the number a scale (optional)"><Text wide label="A note that gives the number a scale" value={s.note ?? ""} onCommit={(x) => edit((d) => { if (d.shows[i]) d.shows[i].note = x.trim() || null; }, { key: `show-note:${i}`, text: `a note for "${s.label}"` })} /></Field>
              <button class="lp-mini" onClick={() => edit((d) => { d.shows.splice(i, 1); }, { key: `show-rm:${Date.now()}`, text: `"${s.label}" no longer in the title` })}>Remove</button>
            </div>
          ))}
          <button class="wt-btn" disabled={!props.settingVars.length} onClick={() => edit((d) => { const n = props.settingVars[0] ?? ""; d.shows.push({ name: n, label: n.replace(/[-_]+/g, " "), note: null }); }, { key: `show-new:${Date.now()}`, text: "a setting in the title" })}>Show a setting</button>
        </details>
      </>}
    </>
  );
}
