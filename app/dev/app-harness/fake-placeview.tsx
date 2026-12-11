// The data-step view toggle on the harness. Add `&features=model-new-from-place` and one of:
//   `&placeview=wizard`    the setup wizard, taken to About you (the fifth step); `wizard-done` to the Done step
//   `&placeview=settings`  Settings opens on Real places
//   `&placeview=chooser`   a demo data card with the one-time chooser above it (no choice stored)
//   `&placeview=switch`    the same demo card with a choice stored: the in-step switch only
//   `&placeview=switch-sources`  as switch, with By source stored
// The demo card stands in for the real data-step views.

import { render } from "preact";
import { ViewChooser } from "../../src/datastep/ViewChooser";
import { ViewSwitch } from "../../src/datastep/ViewSwitch";
import { usePlaceDataView } from "../../src/datastep/placeview";
import { settingsOpen } from "../../src/state";
import { walkthroughOpen } from "../../src/firstrun/setup";

const mode = new URLSearchParams(location.search).get("placeview");

if (mode) {
  const internals = (window as any).__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  internals.invoke = async (cmd: string, args: any) => {
    const r = await invoke(cmd, args);
    if (cmd !== "settings_get") return r;
    const s = { ...r };
    if (mode.startsWith("wizard")) { s.walkthrough = 0; delete s.placeDataView; }
    else if (mode === "chooser") delete s.placeDataView;
    else if (mode === "switch") s.placeDataView = "eras";
    else if (mode === "switch-sources") s.placeDataView = "sources";
    return s;
  };

  // The wizard: answer the AI step and go on to About you, the fifth step.
  if (mode === "wizard" || mode === "wizard-done") {
    const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
    const next = () => document.querySelector<HTMLElement>(".wt-foot .btn.primary")?.click();
    const at = () => document.querySelector(".wt-steps li.current")?.textContent ?? "";
    void (async () => {
      await wait(1200);
      walkthroughOpen.value = true;
      const target = mode === "wizard" ? "About you" : "Done";
      for (let i = 0; i < 40; i++) {
        await wait(250);
        if (at().includes(target)) break;
        for (const g of document.querySelectorAll<HTMLElement>(".wt-onoff")) {
          if (!g.querySelector('[aria-checked="true"]')) { g.querySelector<HTMLElement>("button")?.click(); await wait(150); }
        }
        await wait(100);
        next();
      }
      await wait(300);
      document.querySelector<HTMLElement>(".wt-body")?.scrollTo(0, 0);
    })();
  }

  if (mode === "settings") setTimeout(() => { settingsOpen.value = "places"; }, 1500);

  if (mode === "chooser" || mode.startsWith("switch")) {
    const Demo = () => {
      const { view, setView } = usePlaceDataView();
      return (
        <div style="position: fixed; left: 40px; top: 90px; width: 640px; z-index: 40; display: grid; gap: 12px; font-size: 13px">
          <ViewChooser />
          <div style="border: 1px solid var(--border); border-radius: 6px; background: var(--bg-panel); padding: 10px 12px; display: grid; gap: 8px">
            <div style="display: flex; align-items: center; gap: 10px">
              <strong style="flex: 1">Data for Morton County 1935</strong>
              <ViewSwitch value={view} onChange={(v) => void setView(v)} />
            </div>
            <div style="height: 40px; border: 1px dashed var(--border); border-radius: 4px; color: var(--text-muted); display: flex; align-items: center; padding: 0 8px">
              {view === "eras" ? "The Era view goes here" : "The Source view goes here"}
            </div>
          </div>
        </div>
      );
    };
    setTimeout(() => {
      const host = document.createElement("div");
      document.body.append(host);
      render(<Demo />, host);
    }, 1500);
  }
}
