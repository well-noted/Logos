import { saveSettings } from "../../state";
import { BACKGROUNDS, DETAILS, FLAT, type BackgroundKind, cellsText, TURTLE_STYLES, type TurtleStyle } from "../logic";
import { STAND_MODES } from "../shapes";
import { setNamesOnMap } from "../../map/featurelabelsview";
import { closeLandData, landPanel, showLandPanel } from "../../datastep/landstate";
import { $t } from "../../i18n";
import { baseName } from "./support";
import { type LandCtx } from "./context";

/** The bar over the picture: the look, the height and color, the background, the turtles, and the buttons for panels. */
export function LandscapeBar({ c }: { c: LandCtx }) {
  const {
    size, names, heightVar, setHeightVar, colorVar, setColorVar, scale, setScale, cells, georef, bgKind, setBgKind, bgOpacity,
    setBgOpacity, bgPath, bgPrj, gisFiles, gisLayers, gisExtra, layersOpen, setLayersOpen, meta, setLook, natural, smooth, setSmooth,
    animate, setAnimate, tilted, setTilted, showArrows, setShowArrows, more, setMore, panelOpen, setPanelOpen, nameFile, namesOn,
    scaleTouched, showTurtles, setShowTurtles, turtleStyle, setTurtleStyle, stand, counts, setMapOn, mapInstalled, turtleCount, detail,
    scene, libraryOpen, setLibraryOpen, setLibraryFrom, keptCount, live, loadTerrain, pickBackground, pickProjection, showTurtlesAt,
    sample, pointAtName, chosen
  } = c;
  return (
    <div class="ls3d-bar" role="group" aria-label={$t("landscape3d.landscape_settings")}>
      {(!natural || more) && <label>{$t("landscape3d.height")} <select value={heightVar ?? ""} onChange={(e) => { chosen.current.height = null; setHeightVar((e.target as HTMLSelectElement).value); }}>
        <option value={FLAT}>{$t("landscape3d.flat_ground")}</option>
        {names.map((n) => <option value={n}>{n}</option>)}</select></label>}
      {(!natural || more) && <label>{$t("landscape3d.color")} <select value={colorVar ?? ""} onChange={(e) => { chosen.current.color = null; setColorVar((e.target as HTMLSelectElement).value); }}>
        {names.map((n) => <option value={n}>{n}</option>)}</select></label>}
      <label title={$t("landscape3d.natural_is_a_picture_anyone")}>{$t("landscape3d.look")} <select value={natural ? "natural" : "data"}
        onChange={(e) => setLook((e.target as HTMLSelectElement).value as "data" | "natural")}>
        <option value="natural">{$t("landscape3d.natural")}</option><option value="data">{$t("landscape3d.data")}</option></select></label>
      {natural && more && <label title={$t("landscape3d.smooths_away_straight_cuts_roads")}>{$t("landscape3d.smooth_terrain")} <select value={String(smooth)}
        onChange={(e) => setSmooth(+(e.target as HTMLSelectElement).value as 0 | 1 | 2)}>
        <option value="0">{$t("landscape3d.off")}</option><option value="1">{$t("landscape3d.light")}</option><option value="2">{$t("landscape3d.strong")}</option></select></label>}
      {natural && more && meta.water?.canal && <label title={$t("landscape3d.show_arrowheads_along_the_canals_over")}><input type="checkbox" checked={showArrows} onChange={(e) => setShowArrows((e.target as HTMLInputElement).checked)} /> {$t("landscape3d.show_arrows")}</label>}
      {natural && meta.water?.canal && <label title={$t("landscape3d.light_streaks_drift_along_the")}><input type="checkbox" checked={animate}
        onChange={(e) => setAnimate((e.target as HTMLInputElement).checked)} /> {$t("landscape3d.flow")}</label>}
      {natural && !!nameFile.file?.labels.length && <label title={$t("landscape3d.show_the_names_of_the")}>
        <input type="checkbox" checked={namesOn} onChange={(e) => { setNamesOnMap((e.target as HTMLInputElement).checked); pointAtName(null); }} /> {$t("landscape3d.names_on_the_map")}</label>}
      {(!natural || more) && <><label title={$t("landscape3d.height_scale_1_shows_the")}>{$t("landscape3d.height_scale")} <input type="range" min="0.05" max="4" step="0.05" value={scale}
        onInput={(e) => { scaleTouched.current = true; setScale(+(e.target as HTMLInputElement).value); }} aria-label={$t("landscape3d.height_scale")} /></label>
      <label title={$t("landscape3d.how_much_of_the_grid_to")}>{$t("landscape3d.detail")} <select value={detail}
        onChange={(e) => void saveSettings({ landscapeDetail: (e.target as HTMLSelectElement).value })}>
        {DETAILS.map((d) => <option value={d.id} title={d.hint}>{d.label}</option>)}</select></label>
      <label title={$t("landscape3d.what_to_draw_under_the_patch")}>{$t("landscape3d.background")} <select value={bgKind} onChange={(e) => {
        const k = (e.target as HTMLSelectElement).value as BackgroundKind;
        live.current.bgKind = k;
        setBgKind(k);
        if (k === "image" && !live.current.bgPath) void pickBackground();
      }}>{BACKGROUNDS.map((b) => <option value={b.id} title={b.hint}>{b.label}</option>)}</select></label>
      {bgKind === "image" && <>
        <button onClick={() => void pickBackground()} title={bgPath ?? $t("landscape3d.pick_a_picture_or_grid")}>{bgPath ? baseName(bgPath) : $t("landscape3d.choose")}</button>
        <button onClick={() => void pickProjection()} title={$t("landscape3d.the_coordinate_system_of_the_model")}>{bgPrj ? baseName(bgPrj) : $t("landscape3d.world_prj")}</button>
      </>}
      {bgKind !== "none" && <label title={$t("landscape3d.how_much_of_the_patch_colors")}>{$t("landscape3d.patch_colors")} <input type="range" min="0" max="1" step="0.05" value={bgOpacity}
        onInput={(e) => { const v = +(e.target as HTMLInputElement).value; live.current.bgOpacity = v; setBgOpacity(v); }} aria-label={$t("landscape3d.patch_color_opacity")} /></label>}
      <label title={$t("landscape3d.show_the_turtles_as_markers")}><input type="checkbox" checked={showTurtles} onChange={(e) => {
        const on = (e.target as HTMLInputElement).checked;
        live.current.showTurtles = on;
        setShowTurtles(on);
        if (on) void sample(); else showTurtlesAt(null);
      }} /> {$t("landscape3d.turtles")}{turtleCount ? ` (${turtleCount})` : ""}</label>
      {showTurtles && <label title={$t("landscape3d.how_turtles_are_drawn")}>{$t("landscape3d.turtle_look")} <select value={turtleStyle}
        onChange={(e) => setTurtleStyle((e.target as HTMLSelectElement).value as TurtleStyle)}>
        {TURTLE_STYLES.map((t) => <option value={t.id} title={t.hint}>{t.label}</option>)}</select></label>}
      {showTurtles && turtleStyle === "shapes" && <label title={$t("landscape3d.whether_shapes_stand_up_or_lie")}>{$t("landscape3d.stand_shapes")} <select value={stand}
        onChange={(e) => void saveSettings({ landscapeStand: (e.target as HTMLSelectElement).value })}>
        {STAND_MODES.map((t) => <option value={t.id} title={t.hint}>{t.label}</option>)}</select></label>}
      </>}
      {georef && (!natural || more) && (gisFiles?.files.length || gisFiles?.dynamic || gisExtra.length) ? <button onClick={() => setLayersOpen((o) => !o)} aria-expanded={layersOpen}
        title={$t("landscape3d.the_model_s_own_gis_vector")}>{$t("landscape3d.gis_layers")}{gisLayers.length ? ` (${gisLayers.length})` : ""}</button> : null}
      {georef && (!natural || more) && <button disabled={!mapInstalled} onClick={() => setMapOn(true)}
        title={mapInstalled ? $t("landscape3d.show_the_patch_colors_on") : $t("landscape3d.install_maplibre_in_settings_running")}>{$t("landscape3d.map")}</button>}
      <button data-tour="landscape.data" aria-pressed={landPanel.value.open} onClick={() => (landPanel.value.open ? closeLandData() : showLandPanel())} title={$t("landscape3d.what_the_land_knows_its_layers")}>{$t("landscape3d.data")}</button>
      <button onClick={() => { scene.current?.fit(); }} title={$t("landscape3d.back_to_the_whole_terrain")}>{$t("landscape3d.reset_view")}</button>
      {(!natural || more) && <button onClick={() => void loadTerrain()} title={$t("landscape3d.read_the_heights_again")}>{$t("landscape3d.reload_heights")}</button>}
      {natural && <button data-tour="landscape.runs" aria-pressed={libraryOpen} onClick={() => { setLibraryFrom("toolbar"); setPanelOpen(false); setLibraryOpen((o) => !o); }} title={$t("landscape3d.runs_kept_with_this_model_and")}>{$t("landscapeplayerbar.kept_runs")}{keptCount ? ` (${keptCount})` : ""}</button>}
      <button data-tour="landscape.legend" onClick={() => { setLibraryOpen(false); setPanelOpen((o) => !o); }} aria-pressed={panelOpen} title={$t("landscape3d.name_the_colors_the_water_and")}>{$t("landscape3d.legend_and_labels")}</button>
      {natural && <button data-tour="landscape.tilt" onClick={() => setTilted((t) => !t)} title={$t("landscape3d.switch_between_a_map_seen_from")}>{tilted ? $t("landscape3d.map_view") : $t("landscape3d.tilt_view")}</button>}
      {natural && <button onClick={() => setMore((o) => !o)} aria-expanded={more} title={$t("landscape3d.show_or_hide_the_settings_for")}>{more ? $t("landscape3d.fewer_options") : $t("landscape3d.more_options")}</button>}
      <span class="spacer" />
      <span class="ls3d-cells" ref={counts} style={{ display: natural ? "none" : undefined }} title={$t("landscape3d.turtles_drawn_as_solid_shapes_up")} />
      {!natural && <span class="ls3d-cells" aria-live="polite">{cells ? cellsText(cells.drawn, cells.total, size ? size.w * size.h : undefined) : ""}</span>}
    </div>
  );
}
