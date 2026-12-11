import { useState } from "preact/hooks";
import { type AddRequest } from "../plan";
import { type RemoveRequest } from "../remove";
import { type SetRequest } from "../setup";

/** The dialogs the Flowchart opens, each with the request that opened it. */
export function useChartDialogs() {
  const [adding, setAdding] = useState<AddRequest | null>(null);
  const [building, setBuilding] = useState(false);
  const [linking2Code, setLinking2Code] = useState(false);
  const [removing, setRemoving] = useState<RemoveRequest | null>(null);
  // The box that adds a chart written as text, with the text it opens with (import.tsx).
  const [importing, setImporting] = useState<string | null>(null);
  const [setting, setSetting] = useState<SetRequest | null>(null);
  return { adding, setAdding, building, setBuilding, linking2Code, setLinking2Code, removing, setRemoving, importing, setImporting, setting, setSetting };
}
