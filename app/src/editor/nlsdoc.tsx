// An .nls file the model includes, in its own tab: NetLogo highlighting, undo,
// and Save (Ctrl+S). The model's checks read the saved file.

import { useEffect, useRef, useState } from "preact/hooks";
import { invoke } from "@tauri-apps/api/core";
import { EditorState } from "@codemirror/state";
import {
  EditorView, drawSelection, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import { bracketMatching, foldGutter, foldKeymap, indentOnInput, syntaxHighlighting } from "@codemirror/language";
import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import { highlight } from "./code";
import { Icon } from "../icons";
import { errorText } from "../ipc";
import { Classifier, languageNames, loadLanguageNames, modelNames, netlogoLanguage } from "./netlogo";
import { addActivity, model, outline, showToast } from "../state";

export function NlsDoc({ path }: { path: string }) {
  const m = model.value;
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const saved = useRef("");
  const [changed, setChanged] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const save = async () => {
    const v = view.current;
    if (!v || !m) return;
    const text = v.state.doc.toString();
    try {
      await invoke("nls_write", { id: m.id, path, text });
      saved.current = text;
      setChanged(false);
      addActivity(`Saved ${path}`);
    } catch (e) { showToast(errorText(e)); }
  };

  useEffect(() => {
    if (!host.current || !m) return;
    let cancelled = false;
    loadLanguageNames();
    invoke<string>("nls_read", { id: m.id, path }).then((text) => {
      if (cancelled || !host.current) return;
      saved.current = text;
      const globals = (m.widgets ?? []).map((w) => ("variable" in w.data ? w.data.variable : "")).filter(Boolean);
      view.current = new EditorView({
        parent: host.current,
        state: EditorState.create({
          doc: text,
          extensions: [
            lineNumbers(), highlightActiveLineGutter(), history(), foldGutter(), drawSelection(), indentOnInput(),
            bracketMatching(), closeBrackets(), highlightActiveLine(), highlightSelectionMatches({ wholeWords: true, minSelectionLength: 1 }),
            netlogoLanguage(new Classifier(languageNames.value, modelNames(outline.value, globals))), syntaxHighlighting(highlight),
            EditorView.theme({ "&": { height: "100%", color: "var(--code-text)", backgroundColor: "var(--code-bg)" },
              ".cm-gutters": { backgroundColor: "var(--code-bg)", color: "var(--code-gutter)", borderRight: "1px solid var(--border)" } }),
            EditorView.contentAttributes.of({ "aria-label": `Code of ${path}` }),
            keymap.of([
              { key: "Mod-s", preventDefault: true, run: () => { void save(); return true; } },
              ...closeBracketsKeymap, ...defaultKeymap, ...searchKeymap, ...historyKeymap, ...foldKeymap, indentWithTab,
            ]),
            EditorView.updateListener.of((u) => { if (u.docChanged) setChanged(u.state.doc.toString() !== saved.current); }),
          ],
        }),
      });
    }).catch((e) => setError(errorText(e)));
    return () => { cancelled = true; view.current?.destroy(); view.current = null; };
  }, [m?.id, path]);

  return (
    <div class="split">
      <div class="code-bar" role="toolbar" aria-label={path}>
        <button class="btn small primary" disabled={!changed} onClick={() => void save()} title="Save (Ctrl+S)"><Icon name="check" /> Save</button>
        <span class="state" role="status">{changed ? <span style="color: var(--warning)">Unsaved</span> : <span class="muted">Saved</span>}</span>
        <span style="flex:1" />
        <span class="muted" style="font-size: 12px">Included by the model through <span class="mono">__includes</span>; NetLogo checks it with the model's code when the model compiles.</span>
      </div>
      {error ? <p class="err" style="padding: 12px">{error}</p> : <div class="code-host" ref={host} />}
    </div>
  );
}
