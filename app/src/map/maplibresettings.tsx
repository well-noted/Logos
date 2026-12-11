// The Settings entry for the optional MapLibre package (see maplibrelogic.ts and maplibre_pkg.rs).

import { useEffect, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../ipc";
import { Row, Section } from "../settings/settingrow";
import { showToast } from "../state";
import { forgetMapLibre } from "./maplibreloader";
import { packageOffer, type BasemapPackage } from "./basemaplogic";
import { installedText, offerText, updateText, type MapPackage } from "./maplibrelogic";
import { $t } from "../i18n";

export function MapLibreSection() {
  const [pkg, setPkg] = useState<MapPackage | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [packs, setPacks] = useState<BasemapPackage[]>([]);

  useEffect(() => { void invoke<MapPackage>("maplibre_status").then(setPkg).catch((e) => setMessage(errorText(e))); }, []);
  useEffect(() => { void invoke<BasemapPackage[]>("basemap_status").then(setPacks).catch(() => setPacks([])); }, []);

  async function run(what: string, f: () => Promise<void>) {
    setBusy(what);
    setMessage(null);
    try { await f(); } catch (e) { setMessage(errorText(e)); } finally { setBusy(null); }
  }

  const install = () => run($t("maplibresettings.downloading"), async () => {
    const p = await invoke<MapPackage>("maplibre_install");
    setPkg(p);
    setMessage($t("maplibresettings.installed_maplibre_version", { version: p.installed ?? "" }));
    showToast($t("maplibresettings.maplibre_installed"));
  });
  const remove = () => run($t("maplibresettings.removing"), async () => {
    setPkg(await invoke<MapPackage>("maplibre_remove"));
    forgetMapLibre();
    setMessage($t("maplibresettings.removed"));
  });
  const verify = () => run($t("plotedit.checking"), async () => {
    const n = await invoke<number>("maplibre_verify");
    setMessage($t("maplibresettings.all_n_files_match_what_was_installed", { n }));
  });
  const installPack = (p: BasemapPackage) => run($t("maplibresettings.downloading_name", { name: p.name }), async () => {
    setPacks(await invoke<BasemapPackage[]>("basemap_install", { id: p.id }));
    setMessage($t("maplibresettings.installed_name", { name: p.name }));
  });
  const removePack = (p: BasemapPackage) => run($t("maplibresettings.removing"), async () => {
    setPacks(await invoke<BasemapPackage[]>("basemap_remove", { id: p.id }));
    setMessage($t("maplibresettings.removed_name", { name: p.name }));
  });
  const check = () => run($t("maplibresettings.looking"), async () => {
    if (!pkg) return;
    setMessage(updateText(pkg, await invoke<string>("maplibre_latest")));
  });

  return (
    <Section title={$t("maplibresettings.map_backgrounds_maplibre")}>
      <Row id="maplibre" note={pkg ? offerText(pkg) : undefined}>
        <div class="actions" style="flex-wrap: wrap; gap: 6px">
          {pkg && !pkg.installed && <button class="btn" disabled={!!busy} onClick={() => void install()}>{$t("maplibresettings.download_and_install")}</button>}
          {pkg?.installed && <button class="btn" disabled={!!busy} onClick={() => void install()}>{$t("maplibresettings.reinstall")}</button>}
          {pkg?.installed && <button class="btn" disabled={!!busy} onClick={() => void verify()}>{$t("maplibresettings.check_files")}</button>}
          <button class="btn" disabled={!!busy || !pkg} onClick={() => void check()} title={$t("maplibresettings.asks_github_for_the_newest_maplibre")}>{$t("maplibresettings.check_for_updates")}</button>
          {pkg?.installed && <button class="btn" disabled={!!busy} onClick={() => void remove()}>{$t("settings.remove")}</button>}
        </div>
      </Row>
      <div class="set-note" role="status" aria-live="polite" style="margin: 4px 0 0">
        {busy ?? message ?? (pkg ? installedText(pkg) : "")}
      </div>
      {pkg?.installed && pkg.dir && <div class="set-note">{$t("maplibresettings.installed_in_dir", { dir: pkg.dir })}</div>}
      {packs.map((p) => (
        <Row id={`basemap-${p.id}`} note={packageOffer(p)}>
          <div class="actions" style="flex-wrap: wrap; gap: 6px">
            {!p.installed && <button class="btn" disabled={!!busy} onClick={() => void installPack(p)}>{$t("maplibresettings.download_and_install")}</button>}
            {p.installed && <span class="set-note" style="margin: 0 6px">{$t("maplibresettings.installed")}</span>}
            {p.installed && <button class="btn" disabled={!!busy} onClick={() => void removePack(p)}>{$t("settings.remove")}</button>}
          </div>
        </Row>
      ))}
    </Section>
  );
}
