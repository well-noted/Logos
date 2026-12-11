import { type LandCtx } from "./context";

/** The clouds of dust drifting over the natural look when the air is thick. */
export function DustLayer({ c }: { c: LandCtx }) {
  const { showingRef, hazeNow, clouds } = c;
  return (
    <>
      {clouds > 0 && !showingRef && <div class="ls3d-dust" aria-hidden="true" style={{ opacity: Math.min(1, 0.35 + hazeNow * 0.65) }}>
        {Array.from({ length: clouds }, (_, i) => <span style={{ top: `${8 + ((i * 37) % 80)}%`, animationDelay: `${-((i * 7.3) % 24)}s`, animationDuration: `${20 + ((i * 5) % 11)}s`, width: `${18 + ((i * 13) % 16)}%` }} />)}
      </div>}
    </>
  );
}
