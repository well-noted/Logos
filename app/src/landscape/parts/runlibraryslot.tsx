import { RunLibrary } from "../runlibrarypanel";
import { plainName } from "../../view3d/legendlogic";
import { type LandCtx } from "./context";

/** The run library, opened from the bar or from Compare. */
export function RunLibrarySlot({ c }: { c: LandCtx }) {
  const {
    m, meta, kept, setKept, lastKept, setLastKept, libraryOpen, setLibraryOpen, libraryFrom, libraryRefresh, setLibraryRefresh, solo,
    setOther, otherNow, setComparing, loadReference, compareWith, calAnchor, widgetDefaults
  } = c;
  return (
    <>
      {libraryOpen && m && <RunLibrary modelId={m.id} modelDir={m.path ? m.path.replace(/[\\/][^\\/]*$/, "") : null} from={libraryFrom} justKept={lastKept}
        unit={calAnchor ? "month" : "step"} plain={(n) => plainName(n, meta.shows)} refresh={libraryRefresh} defaults={widgetDefaults}
        onOpen={(r) => void compareWith(r.folder, r.name, true)} onCompare={(r) => void compareWith(r.folder, r.name)}
        onChanged={(old, now, name) => {
          if (kept?.folder === old) setKept(now && name ? { folder: now, name } : null);
          if (lastKept === old) setLastKept(now);
          if (otherNow.current?.folder === old) { if (now && name) void compareWith(now, name, solo); else { setComparing(false); setOther(null); void loadReference(); } }
          setLibraryRefresh((n) => n + 1);
        }}
        onClose={() => setLibraryOpen(false)} />}
    </>
  );
}
