// The Interface tab and the Background menu on a fake host, for looking at them in a browser:
// `?theme=dark` picks a theme, `?default=%23rrggbb` sets the Settings default, `?own=%23rrggbb`
// gives the model its own background, `?settings=1` opens Settings at the default's row. The fake host edits the model's code in memory the way
// `Sessions::set_background` does (a comment line); it runs no model.

import "../../src/styles.css";
import { render } from "preact";
import { model, refreshTheme, settings, settingsOpen } from "../../src/state";
import { SettingsDialog } from "../../src/settings/settings";
import { InterfaceTab } from "../../src/interface/tab";
import { applyResult } from "../../src/interface/editor";
import { stripBackground } from "../../src/interface/background";
import { installHost, quietHandlers, widget as w } from "../host";

const q = new URLSearchParams(location.search);
const TAG = "; @interface-background";

installHost({
  model_set_background: (a) => {
    const m = model.value!;
    const base = stripBackground(m.code).replace(/\n+$/, "\n");
    const code = a.color ? `${base}\n${TAG} ${a.color}\n` : base;
    applyResult({ widgets: m.widgets, dirty: true, globalsChanged: false, canUndo: true, canRedo: false, code, info: m.info });
    return null;
  },
  settings_set: (a) => { settings.value = (a.settings as typeof settings.value | undefined) ?? settings.value; return null; },
  ...quietHandlers,
});

settings.value = { ...settings.value, theme: q.get("theme") ?? "light", interfaceBackground: q.get("default") };
refreshTheme();
if (q.get("settings")) settingsOpen.value = "interface-background";
model.value = {
  id: 1, path: "C:/demo/Demo.nlogox", name: "Demo.nlogox", info: "", compiled: true, errors: [], dirty: false,
  code: `to setup\n  clear-all\nend\n${q.get("own") ? `\n${TAG} ${q.get("own")}\n` : ""}`,
  widgets: [
    w(0, "button", 10, 10, 80, 40, "setup", { kind: "button", source: "setup", forever: false, agentKind: "Observer", disableUntilTicks: false }),
    w(1, "slider", 10, 60, 170, 50, "n", { kind: "slider", variable: "n", min: "0", max: "100", step: "1", value: 40, vertical: false }),
    w(2, "note", 200, 10, 260, 60, null, { kind: "note", text: "A note sits directly on the background.", fontSize: 12, markdown: false }),
    w(3, "monitor", 200, 80, 120, 45, "ticks", { kind: "monitor", source: "ticks", precision: 0, fontSize: 12 }),
  ],
};

render(
  <div style="display: flex; flex-direction: column; height: 100vh; background: var(--bg-panel); color: var(--text)">
    <InterfaceTab />
    {q.get("settings") && <SettingsDialog />}
  </div>,
  document.getElementById("app")!,
);
