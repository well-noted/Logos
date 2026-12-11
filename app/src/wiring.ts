// Start-up wiring between independently built parts. Each part exposes an opener hook and imports nothing
// from the others; this one file registers the real openers. Imported once by main.tsx (and by the harness, so the harness
// exercises the same wiring; its fakes override an opener only when their own flag is on).
//
//   registerLibraryOpener   addhub/registry   the hub's "Browse the Module Library" links, Learn more, the menu
//   registerDataStepOpener  addhub/registry   registered by datastep/landstate.ts itself; imported here so it is never lazy
//   registerAddFileOpener   datastep/hooks    "Add mine…" on the Landscape tab's Data panel (opens AddFileDialog, host "land")
//   registerAddFileOpener   newplace/hooks    "Add mine…" on the New place page (AddFileDialog, host "picker")
//   registerAddPlaceOpener  addhub/registry   newplace/addplace.tsx: the Add a place page (model_set_place). A host without that command
//                                             answers "not in this build" when the page presses Add.

import { registerAddPlaceOpener, registerLibraryOpener } from "./addhub/registry";
import { openAddPlacePage } from "./newplace/addplace";
import { openLibrary } from "./library/open";
import "./datastep/landstate";
import { openAddFile } from "./datastep/AddFileDialog";
import { registerAddFileOpener as registerLandAddFile } from "./datastep/hooks";
import { loadWorldInfo } from "./datastep/host";
import { bumpLandWorld } from "./datastep/landstate";
import { registerAddFileOpener as registerPickerAddFile } from "./newplace/hooks";
import { model } from "./state";

registerLibraryOpener((t) => openLibrary(t));
registerAddPlaceOpener(() => openAddPlacePage());

registerLandAddFile((t) => {
  const m = model.value;
  if (!m) return;
  void (async () => {
    const worldInfo = await loadWorldInfo(m.id).catch(() => null);
    const r = await openAddFile({
      host: "land", worldInfo, modelId: m.id, modelName: m.name, saved: !!m.path,
      kind: t.layer ? (worldInfo?.layers.find((l) => l.name === t.layer)?.kind ?? null) : null,
    });
    if (r.kind === "added") bumpLandWorld();
  })();
});

registerPickerAddFile(async (c) => {
  const r = await openAddFile({ host: "picker", worldInfo: null, area: c.area, patchSizeM: c.patchSizeM });
  // The two PendingAddFile types are the same shape (newplace/logic.ts keeps the layer loose); widen the layer for the page.
  return r.kind === "pending" ? { ...r.entry, layer: { ...r.entry.layer } } : null;
});
