// The list of the model's own gis layers for the Landscape tab (see gislayerslogic.ts): a toggle and a color for
// each, what could not be shown, and a way to add a file the model builds the name of at run time.

import { layersNote, type GisFiles, type GisLayer } from "./gislayerslogic";

export function GisLayersPanel({ files, layers, error, onToggle, onAddFile, onClose }: {
  files: GisFiles | null; layers: GisLayer[]; error: string | null;
  onToggle: (path: string, visible: boolean) => void; onAddFile: () => void; onClose: () => void;
}) {
  const note = layersNote(files, layers);
  return (
    <div class="ls3d-layers" role="group" aria-label="The model's gis layers">
      <div class="ls3d-layers-head"><b>Gis layers</b><button class="ls3d-layers-x" onClick={onClose} aria-label="Close the layer list">×</button></div>
      {layers.length === 0 && !error && <div class="ls3d-layers-note">The model loads no vector datasets that Logos could find.</div>}
      {layers.map((l) => (
        <label class="ls3d-layer" title={l.path}>
          <input type="checkbox" checked={l.visible} onChange={(e) => onToggle(l.path, (e.target as HTMLInputElement).checked)} />
          <span class="ls3d-sw" style={{ background: l.color }} />
          <span class="ls3d-layer-name">{l.name}</span>
          <span class="ls3d-layer-kind">{l.kind}, {l.features.toLocaleString("en-US")}</span>
          {l.note && <span class="ls3d-layer-assumed" title={l.note}>assumed CRS</span>}
        </label>
      ))}
      {layers.some((l) => l.note) && <div class="ls3d-layers-note">{layers.find((l) => l.note)!.note}</div>}
      {error && <div class="ls3d-layers-note ls3d-layers-error" role="alert">{error}</div>}
      {note && <div class="ls3d-layers-note">{note}</div>}
      <button class="ls3d-layers-add" onClick={onAddFile}>Add a file…</button>
    </div>
  );
}
