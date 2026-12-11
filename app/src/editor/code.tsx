// The Code tab: CodeMirror 6 with NetLogo highlighting, NetLogo's compile
// errors as underlines, the outline, and Apply.

import { useEffect, useRef } from "preact/hooks";
import { EditorState, type Extension } from "@codemirror/state";
import {
  EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, drawSelection,
  highlightSpecialChars, rectangularSelection,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import {
  HighlightStyle, syntaxHighlighting, bracketMatching, indentOnInput, foldGutter, foldKeymap,
} from "@codemirror/language";
import { closeBrackets, closeBracketsKeymap, autocompletion, completionKeymap } from "@codemirror/autocomplete";
import { lintGutter } from "@codemirror/lint";
import { invoke } from "@tauri-apps/api/core";
import { lspClient } from "./lsp";
import { jumpToDefinition } from "@codemirror/lsp-client";
import { tags as t } from "@lezer/highlight";
import { Compartment } from "@codemirror/state";
import {
  Classifier, languageNames, loadLanguageNames, modelNames, netlogoLanguage, tagCommand, tagReporter,
  tagUserProcedure, tagVariable,
} from "./netlogo";
import { activeDoc, applyCode, codeSync, dirty, model, modelTab, notApplied, outline, unboundReport, unboundTrayOpen } from "../state";
import { Icon } from "../icons";
import { unboundMarks } from "./unbound";
import { CodeSections, focusedSection, parseSections, sectionFocus, showSection } from "./sections";
import { $t } from "../i18n";

export const highlight = HighlightStyle.define([
  { tag: t.keyword, color: "var(--syn-keyword)", fontWeight: "600" },
  { tag: tagCommand, color: "var(--syn-command)" },
  { tag: tagReporter, color: "var(--syn-reporter)" },
  { tag: tagUserProcedure, color: "var(--syn-procedure)" },
  { tag: tagVariable, color: "var(--syn-variable)" },
  { tag: t.comment, color: "var(--syn-comment)", fontStyle: "italic" },
  { tag: t.string, color: "var(--syn-string)" },
  { tag: t.number, color: "var(--syn-number)" },
  { tag: t.definition(t.variableName), color: "var(--syn-procedure)", fontWeight: "600" },
  { tag: [t.bracket, t.squareBracket, t.paren], color: "var(--syn-bracket)" },
]);

const theme = EditorView.theme({
  "&": { color: "var(--code-text)", backgroundColor: "var(--code-bg)", height: "100%" },
  ".cm-content": { caretColor: "var(--code-text)" },
  ".cm-cursor": { borderLeftColor: "var(--code-text)" },
  ".cm-gutters": { backgroundColor: "var(--code-bg)", color: "var(--code-gutter)", borderRight: "1px solid var(--border)" },
  // Translucent, so the selection drawn under the text stays visible on the current line.
  ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--bg-hover) 55%, transparent)" },
  ".cm-selectionMatch": { backgroundColor: "color-mix(in srgb, var(--selection) 70%, transparent)", outline: "1px solid var(--focus)" },
  ".cm-searchMatch": { backgroundColor: "color-mix(in srgb, var(--warning) 30%, transparent)", outline: "1px solid var(--warning)" },
  ".cm-searchMatch.cm-searchMatch-selected": { backgroundColor: "var(--selection)" },
  ".cm-activeLineGutter": { backgroundColor: "var(--bg-hover)" },
  "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": { backgroundColor: "var(--selection) !important" },
  ".cm-panel input, .cm-panel button, .cm-textfield": { color: "var(--text)", backgroundColor: "var(--bg-input)", border: "1px solid var(--control-border)" },
  ".cm-tooltip": { backgroundColor: "var(--bg-panel)", color: "var(--text)", border: "1px solid var(--control-border)" },
  ".cm-panels": { backgroundColor: "var(--bg-panel)", color: "var(--text)" },
  ".cm-diagnostic-error": { borderLeft: "4px solid var(--error)" },
  ".cm-lintRange-error": { backgroundImage: "none", textDecoration: "underline wavy var(--error)", textUnderlineOffset: "3px" },
});

const language = new Compartment();

/** The open editor, so the outline can move the cursor. */
let current: EditorView | null = null;

/** Sends typing the host doesn't have yet, so an edit from elsewhere (an approved agent edit)
 * starts from what the user typed. */
export async function flushCode() {
  await codeSync.flush();
}

export function revealOffset(offset: number) {
  if (!current) return;
  const pos = Math.min(offset, current.state.doc.length);
  // A place outside the section on show shows all the code.
  const f = focusedSection.value;
  const s = f === null ? null : parseSections(current.state.doc).find((x) => x.name === f);
  if (f !== null && !(s && pos >= s.from && pos <= s.to)) showSection(current, null);
  current.dispatch({ selection: { anchor: pos }, scrollIntoView: true });
  current.focus();
}

/** Puts new text in the open editor (a reload or a restore); its undo can take it back. */
export function replaceOpenCode(text: string) {
  if (!current || current.state.doc.toString() === text) return;
  current.dispatch({ changes: { from: 0, to: current.state.doc.length, insert: text } });
}

/** Inserts text on its own lines at the cursor in the open editor: on the cursor's line if
 * it is empty, otherwise after it. False when the Code tab isn't open. */
export function insertAtCursor(text: string): boolean {
  if (!current) return false;
  const line = current.state.doc.lineAt(current.state.selection.main.head);
  const blank = line.text.trim() === "";
  const from = blank ? line.from : line.to;
  const insert = blank ? text : "\n" + text;
  current.dispatch({
    changes: { from, to: blank ? line.to : from, insert },
    selection: { anchor: from + insert.length }, scrollIntoView: true, userEvent: "input",
  });
  current.focus();
  return true;
}

/** Selects a range in the open editor, as search does. False when no editor is open yet. */
export function revealRange(start: number, end: number): boolean {
  if (!current) return false;
  const len = current.state.doc.length;
  current.dispatch({ selection: { anchor: Math.min(start, len), head: Math.min(end, len) }, scrollIntoView: true });
  current.focus();
  return true;
}

/** Applies replacements to the open editor, so the editor's own undo covers them. False
 * when the Code tab isn't open; the caller then sets the code directly. */
export function changeOpenCode(expected: string, changes: { from: number; to: number; insert: string }[]): boolean {
  if (!current || current.state.doc.toString() !== expected) return false;
  current.dispatch({ changes, userEvent: "input.replace" });
  return true;
}

/** The names that decide colors: NetLogo's primitive table and the model's declarations. */
function currentClassifier(): Classifier {
  const m = model.value;
  const globals = (m?.widgets ?? []).map((w) => ("variable" in w.data ? w.data.variable : "")).filter(Boolean);
  return new Classifier(languageNames.value, modelNames(outline.value, globals));
}

export function CodeTab() {
  const host = useRef<HTMLDivElement>(null);
  const m = model.value;
  useEffect(() => {
    if (!host.current || !m) return;
    let view: EditorView | null = null;
    let cancelled = false;
    loadLanguageNames();
    invoke<string>("lsp_code_uri", { id: m.id }).catch(() => null).then((uri) => {
      if (cancelled || !host.current) return;
      const lsp: Extension[] = uri ? [lspClient().plugin(uri, "netlogo")] : [];
      view = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: m.code,
        extensions: [
          lineNumbers(), highlightActiveLineGutter(), highlightSpecialChars(), history(), foldGutter(),
          drawSelection(), indentOnInput(), bracketMatching(), closeBrackets(), autocompletion(),
          rectangularSelection(), highlightActiveLine(), highlightSelectionMatches({ wholeWords: true, minSelectionLength: 1 }), lintGutter(),
          language.of(netlogoLanguage(currentClassifier())), syntaxHighlighting(highlight), theme, ...lsp, unboundMarks(),
          sectionFocus(),
          // Ctrl+click (Cmd+click on macOS) goes to the definition, as F12 does.
          EditorView.domEventHandlers({
            mousedown(e, v) {
              if (!(e.ctrlKey || e.metaKey) || e.button !== 0) return false;
              const pos = v.posAtCoords({ x: e.clientX, y: e.clientY });
              if (pos === null) return false;
              e.preventDefault();
              v.dispatch({ selection: { anchor: pos } });
              jumpToDefinition(v);
              return true;
            },
          }),
          EditorView.contentAttributes.of({ "aria-label": "Model code" }),
          keymap.of([
            ...closeBracketsKeymap, ...defaultKeymap, ...searchKeymap, ...historyKeymap, ...foldKeymap,
            ...completionKeymap, indentWithTab,
          ]),
          EditorView.updateListener.of((u) => {
            if (!u.docChanged) return;
            codeSync.typed(u.state.doc.toString());
          }),
        ],
      }),
    });
      current = view;
      focusedSection.value = null;
    });
    return () => {
      cancelled = true;
      // Typing not yet sent goes to its own model now; another model's editor drops it.
      if (model.value?.id === m.id) void codeSync.flush();
      else codeSync.cancel();
      if (view) { if (current === view) current = null; view.destroy(); }
    };
  }, [m?.id, m?.path]);
  // Recolor when the primitive table arrives or the model's declarations change.
  const names = languageNames.value;
  const decls = JSON.stringify(outline.value.map((e) => [e.kind, e.name, e.kind === "breed" ? e.detail : null]));
  useEffect(() => {
    if (current) current.dispatch({ effects: language.reconfigure(netlogoLanguage(currentClassifier())) });
  }, [names, decls]);
  return (
    <div class="split">
      <div class="code-bar" role="toolbar" aria-label={$t("code.code")}>
        <button class="btn small primary" data-tour="code.apply" onClick={() => void applyCode()} title={$t("code.apply_code_changes_to_the_model")}>
          <Icon name="check" /> {$t("code.apply")}
        </button>
        <span class="state" role="status">
          {notApplied.value ? <span style="color: var(--warning)">{$t("code.changes_not_applied")}</span> : <span class="muted">{$t("code.applied")}</span>}
          {dirty.value ? <span class="muted"> {$t("code.unsaved")}</span> : null}
        </span>
        <UndefinedNote />
        <span style="flex:1" />
        <span class="muted" style="font-size: 12px">
          {$t("code.netlogo_checks_the_code_as_you")}
        </span>
      </div>
      <div class="cs-wrap">
        <CodeSections view={() => current} flush={flushCode} />
        <div class="code-host" ref={host} />
      </div>
    </div>
  );
}

/** How many names aren't defined; the dotted underlines in the code show where. */
function UndefinedNote() {
  const n = unboundReport.value.parameters.length;
  if (n === 0) return null;
  return (
    <button class="link-btn small" title={$t("code.show_them_on_the_interface_where")}
      onClick={() => { unboundTrayOpen.value = true; activeDoc.value = "model"; modelTab.value = "interface"; }}>
      {n === 1 ? "1 name not defined" : `${n} names not defined`}
    </button>
  );
}
