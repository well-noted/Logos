import { useEffect, useRef, useState } from "preact/hooks";
import { type S6 } from "./context";

/** Fading the foot of the panel's body while there is more to scroll to. */
export function useBodyFade(c: Pick<S6, "tab">) {
  const { tab } = c;
  // ---- the scroll fade: a soft edge at the foot of the tab while more is below ----
  const body = useRef<HTMLDivElement>(null);

  const [more, setMore] = useState(false);

  const measure = () => { const b = body.current; setMore(!!b && b.scrollHeight - b.scrollTop - b.clientHeight > 8); };

  useEffect(() => { measure(); const b = body.current; if (!b) return; const ro = new ResizeObserver(measure); ro.observe(b); if (b.firstElementChild) ro.observe(b.firstElementChild); return () => ro.disconnect(); }, [tab]);
  return { body, more, measure };
}
