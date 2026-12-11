import { barPatched, barTop, layoutNote, sizeOf, tidy } from "../text";
import { BAR_HEIGHT, NoteBar, NoteEditor, isNote, liveNote, notePreview } from "../textui";
import { type Block } from "../types";
import { type FlowCtx } from "./context";

/** The format bar over the selected note or the text being typed, and the editor. */
export function NoteOverlay({ c }: { c: FlowCtx }) {
  const {
    proposedBlock, noteDetails, setNoteDetails, picked, noteEdit, words, setWords, editorApi, zoom, host, screen, byId, top, pos, edit,
    removeSelected, editNote, wholeNote, finishNote, sel
  } = c;
  return (
    <>
      {(() => {
        // The format bar over the selected note or the text being typed, and the editor.
        // Several notes picked: one bar beside them all, whose styles each note takes.
        const notes = !noteEdit && picked.length > 1 ? picked.map((id) => byId.get(id)).filter((b): b is Block => isNote(b) && !proposedBlock(b.id)) : [];
        if (notes.length > 0) {
          const rs = notes.map((b) => ({ ...pos(b), w: b.width, h: b.height }));
          const x0 = Math.min(...rs.map((r) => r.x)), y0 = Math.min(...rs.map((r) => r.y));
          const x1 = Math.max(...rs.map((r) => r.x + r.w)), y1 = Math.max(...rs.map((r) => r.y + r.h));
          const s = screen({ x: x0, y: y0 });
          const others = top.filter((o) => !picked.includes(o.id)).map((o) => { const q = screen(pos(o)); return { x: q.left, y: q.top, w: o.width * zoom, h: o.height * zoom }; });
          const barY = barTop({ x: s.left, y: s.top, w: (x1 - x0) * zoom, h: (y1 - y0) * zoom }, others, { w: 640, h: BAR_HEIGHT }, host.current?.clientHeight ?? 600);
          return (
            <NoteBar left={Math.max(4, s.left)} top={barY} style={liveNote(notes[0]).style}
              // A new size grows each note from its own, by as much as the first one's.
              onPatch={(p) => void edit(notes.map((b) => ({ op: "change" as const, id: b.id, style: tidy(barPatched(liveNote(b).style, p, sizeOf(liveNote(notes[0]).style))) })))}
              onRemove={() => void removeSelected()} />
          );
        }
        const nb = noteEdit ? (noteEdit.id ? byId.get(noteEdit.id) : undefined) : isNote(sel) && picked.length < 2 && !proposedBlock(sel.id) ? sel : undefined;
        if (!noteEdit && !nb) return null;
        const at = nb ? pos(nb) : { x: noteEdit!.x, y: noteEdit!.y };
        // While a note is typed, its saved style (or the one just set): its draft carries the
        // editor's own words and runs, which come from here.
        const pv = notePreview.value;
        const style = nb ? (noteEdit ? (pv?.id === nb.id ? pv.style : nb.style ?? {}) : liveNote(nb).style) : noteEdit!.style;
        const s = screen(at);
        const h = nb ? nb.height : layoutNote("x", style).h;
        // Beside the note, never over it: above, or below when above is out of
        // view or covers more blocks.
        const others = top.filter((o) => o.id !== nb?.id).map((o) => { const q = screen(pos(o)); return { x: q.left, y: q.top, w: o.width * zoom, h: o.height * zoom }; });
        const barY = barTop({ x: s.left, y: s.top, w: (nb?.width ?? 0) * zoom, h: h * zoom }, others, { w: 640, h: BAR_HEIGHT }, host.current?.clientHeight ?? 600);
        const id = noteEdit ? noteEdit.id : nb!.id;
        return (
          <>
            <NoteBar left={Math.max(4, s.left)} top={barY} style={style} words={noteEdit ? words : null}
              onPatch={(p) => { if (noteEdit && editorApi.current) editorApi.current.format(p); else wholeNote(id, p); }}
              onEdit={!noteEdit && nb ? () => editNote(nb) : undefined}
              onKind={!noteEdit && nb ? (k) => void edit([{ op: "change", id: nb.id, kind: k }]) : undefined}
              onDetails={!noteEdit && nb ? () => setNoteDetails(!noteDetails) : undefined} details={noteDetails}
              onRemove={!noteEdit && nb ? () => void removeSelected() : undefined} />
            {noteEdit && (
              <NoteEditor key={noteEdit.id ?? `new ${noteEdit.x},${noteEdit.y}`} req={{ ...noteEdit, style }} left={s.left} top={s.top} zoom={zoom}
                api={editorApi} onWords={setWords} onWhole={(p) => wholeNote(noteEdit.id, p)} onDone={(t) => void finishNote(noteEdit, t)} />
            )}
          </>
        );
      })()}
    </>
  );
}
