import { useEffect, useRef } from "preact/hooks";
import { noteChange } from "../legendlogic";
import { type S3 } from "./context";

/** The Labels tab: the card open, lit on the map, and the names previewed there. */
export function useLabelCards(c: Pick<S3, "props" | "doc" | "tab" | "setTab" | "setChanges" | "setSaved" | "openLabel" | "setOpenLabel">) {
  const { props, doc, tab, setTab, setChanges, setSaved, openLabel, setOpenLabel } = c;
  const placesBefore = useRef(doc.places.length);

  useEffect(() => {
    // A label just placed on the map: its card opens, its name box is selected, and it is lit on the map.
    if (doc.places.length > placesBefore.current) { setTab("labels"); setOpenLabel(doc.places.length - 1); setChanges((c) => noteChange(c, { key: `place:${doc.places.length - 1}`, text: "a new label" })); setSaved(null); }
    placesBefore.current = doc.places.length;
  }, [doc.places.length]);

  useEffect(() => { props.onLit(tab === "labels" ? openLabel : null); }, [openLabel, tab]);

  useEffect(() => () => { props.onLit(null); props.onPreview(null); }, []);
}
