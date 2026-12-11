import { useEffect } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../../ipc";
import { theme } from "../../state";
import { $t } from "../../i18n";
import { hexRgb } from "./support";
import { type S6 } from "./context";

/** The scene: made when the tab opens and dropped when it closes, with the look it is given. */
export function useSceneLifecycle(c: Pick<S6, "m" | "setStatus" | "natural" | "tilted" | "showArrows" | "redraw" | "host" | "scene">) {
  const { m, setStatus, natural, tilted, showArrows, redraw, host, scene } = c;
  // The scene, made when the tab opens and dropped when it closes.
  useEffect(() => {
    let gone = false;
    (async () => {
      const mod = await import("../scene");
      if (gone || !host.current) return;
      if (!mod.LandscapeScene.supported()) { setStatus($t("landscape3d.this_computer_s_web_view")); return; }
      scene.current = new mod.LandscapeScene(host.current);
      scene.current.setDefaultTilt(natural && !tilted ? 15 : 49);
      applyLook();
      redraw((n) => n + 1);
    })().catch((e) => setStatus(errorText(e)));
    return () => { gone = true; scene.current?.dispose(); scene.current = null; };
  }, []);

  // While the tab is open, a model with no monitors still streams its ticks during a run (the host observes `ticks` for it).
  useEffect(() => {
    if (!m) return;
    const id = m.id;
    void invoke("model_watch_ticks", { id, on: true }).catch(() => {});
    return () => { void invoke("model_watch_ticks", { id, on: false }).catch(() => {}); };
  }, [m?.id]);

  function applyLook() {
    const t = theme.value;
    scene.current?.setLook({ background: t.tokens.bgPanel, noData: hexRgb(t.tokens.bgPanel), dark: !!t.dark });
  }

  useEffect(applyLook, [theme.value]);

  useEffect(() => { scene.current?.setDefaultTilt(natural && !tilted ? 15 : 49); }, [natural, tilted]);

  useEffect(() => { scene.current?.setShowArrows(showArrows); }, [showArrows]);
}
