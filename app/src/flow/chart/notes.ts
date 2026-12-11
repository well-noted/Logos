import { nextConceptId } from "../shapes";
import { type NoteStyle, PLAIN_PAD, type TextRun, barPatched, layoutNote, sizeOf, tidy } from "../text";
import { type NoteEditRequest, liveNote, noteDraft, notePreview } from "../textui";
import { type Block, snap } from "../types";
import { type S6 } from "./context";

/** Text on the chart: editing a note in place, writing new text, and the styles of notes. */
export function useNoteEditing(c: Pick<S6,
  "d" | "select" | "setQuick" | "noteEdit" | "setNoteEdit" | "setWords" | "host" | "byId" | "pos" | "edit">) {
  const { d, select, setQuick, noteEdit, setNoteEdit, setWords, host, byId, pos, edit } = c;
  /** Edits a note's words in place. */
  const editNote = (b: Block) => {
    select(b.id);
    setNoteEdit({ id: b.id, x: pos(b).x, y: pos(b).y, text: b.name, style: b.style ?? {} });
  };
  /** Starts text where the user double-clicked (plain, its first line at the point), or a
   * boxed note there. */
  const newText = (p: { x: number; y: number }, plain: boolean) => {
    setQuick(null);
    select(null);
    const style: NoteStyle = plain ? { plain: true, align: "left" } : {};
    const l = layoutNote("x", style);
    setNoteEdit(plain
      ? { id: null, x: Math.round(p.x - PLAIN_PAD), y: Math.round(p.y - PLAIN_PAD - l.lineHeight / 2), text: "", style }
      : { id: null, x: snap(p.x - 90), y: snap(p.y - 20), text: "", style });
  };
  /** Restyles a note as one step of the chart's Undo; new text keeps its style until it is added. */
  const styleNote = async (id: string | null, s: NoteStyle): Promise<boolean> => {
    setNoteEdit((r) => r && r.id === id ? { ...r, style: s } : r);
    if (!id) return true;
    const pv = { id, style: s };
    notePreview.value = pv;
    const ok = await edit([{ op: "change", id, style: tidy(s) }]);
    if (notePreview.value === pv) notePreview.value = null;
    return ok;
  };
  /** Sets styles on a whole note (`p`): its words lose what they set for themselves. While it
   * is edited, the note's saved style is the base, since its saved runs fit its saved words. */
  const wholeNote = (id: string | null, p: Partial<NoteStyle>) => {
    const b = id ? byId.get(id) : undefined;
    const base = b ? (noteEdit?.id === id ? b.style ?? {} : liveNote(b).style) : noteEdit?.style ?? {};
    void styleNote(id, tidy(barPatched(base, p, sizeOf(base))));
  };
  /** Saves what was typed in place, with the styles of its words: new text is added, a note
   * emptied is removed. */
  const finishNote = async (r: NoteEditRequest, typed: { text: string; runs: TextRun[] } | null) => {
    setNoteEdit(null);
    setWords(null);
    host.current?.focus();
    if (typed === null) { noteDraft.value = null; return; }
    const { text, runs } = typed;
    const saved = r.id ? byId.get(r.id) : undefined;
    const base: NoteStyle = { ...(saved ? saved.style ?? {} : r.style) };
    delete base.runs;
    const style = tidy({ ...base, runs });
    if (!r.id) {
      if (!text.trim() || !d) return;
      const id = nextConceptId(d.blocks.map((b) => b.id));
      if (await edit([{ op: "add", block: { id, kind: "note", name: text, x: r.x, y: r.y, style } }])) select(id);
      return;
    }
    if (!text.trim()) {
      noteDraft.value = null;
      if (await edit([{ op: "remove", ids: [r.id] }])) select(null);
      return;
    }
    // The words stay drawn as typed until the chart is read again.
    noteDraft.value = { id: r.id, text, style, editing: false };
    await edit([{ op: "change", id: r.id, name: text, style }]);
    noteDraft.value = null;
  };
  return { editNote, newText, styleNote, wholeNote, finishNote };
}
