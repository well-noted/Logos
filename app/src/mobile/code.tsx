// The model's code on a phone: read only, colored as in the Code tab by the desktop's
// tokenizer (`netlogo.ts`), with the outline to jump by and the language server's problems
// under their lines. The code is the model's as edited in Logos, applied or not; the problems
// are the language server's for that code, which it has when the model's Code tab has been
// open in Logos.

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { Classifier, type LanguageNames, modelNames, tokenize } from "../editor/netlogo";
import { api } from "./api";
import { listeners, shown } from "./state";

interface Position { line: number; character: number }
interface Diagnostic { range: { start: Position; end: Position }; severity?: number; message: string }
interface OutlineEntry { name: string; kind: string; detail?: string | null; group?: string | null; line: number }
interface CodeData { code: string; outline: OutlineEntry[]; diagnostics: Diagnostic[] | null }

const SEVERITY: Record<number, string> = { 1: "Error", 2: "Warning", 3: "Note", 4: "Hint" };
const WRAP_KEY = "logos-companion-code-wrap";

/** NetLogo's names, read once for the page. */
let language: Promise<LanguageNames | null> | null = null;
function languageNames(): Promise<LanguageNames | null> {
  language ??= api<LanguageNames>("GET", "/api/language").catch(() => {
    language = null;
    return null;
  });
  return language;
}

function stored(key: string): string | null {
  try { return localStorage.getItem(key); } catch { return null; }
}
function store(key: string, value: string) {
  try { localStorage.setItem(key, value); } catch { /* kept for this visit only */ }
}

/** A line to show, asked for from elsewhere (the Flowchart's "Show the code"): a byte offset in
 * the code, taken once by the Code view. */
export const codeTarget: { model: number | null; offset: number } = { model: null, offset: 0 };

/** The line, from 0, a byte offset in `code` is on. */
function lineAt(code: string, offset: number): number {
  const bytes = new TextEncoder().encode(code).slice(0, offset);
  return new TextDecoder().decode(bytes).split("\n").length - 1;
}

export function CodeView({ id }: { id: number }) {
  const [data, setData] = useState<CodeData | null>(null);
  const [names, setNames] = useState<LanguageNames | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [wrap, setWrap] = useState(() => stored(WRAP_KEY) !== "off");
  const [flash, setFlash] = useState<number | null>(null);
  const host = useRef<HTMLDivElement>(null);

  const load = async () => {
    try {
      const d = await api<CodeData>("GET", `/api/code?id=${id}`);
      setData(d);
      setError(null);
    } catch (e) { setError(e instanceof Error ? e.message : String(e)); }
  };
  useEffect(() => { void load(); void languageNames().then(setNames); }, [id]);
  // Read again when the code is applied in Logos, and when the page comes back into view.
  useEffect(() => {
    const l = (name: string, d: any) => { if (name === "model-applied" && d?.model === id) void load(); };
    const back = () => { if (document.visibilityState === "visible") void load(); };
    listeners.add(l);
    document.addEventListener("visibilitychange", back);
    return () => { listeners.delete(l); document.removeEventListener("visibilitychange", back); };
  }, [id]);

  const widgets = shown.value?.model.id === id ? shown.value.model.widgets : [];
  const globals = widgets.map((w) => ("variable" in w.data ? w.data.variable : "")).filter((v): v is string => !!v);
  const classifier = useMemo(() => new Classifier(names, modelNames(data?.outline ?? [], globals)), [names, data, globals.join(" ")]);
  const lines = useMemo(() => (data?.code ?? "").split(/\r?\n/), [data]);
  const problems = useMemo(() => {
    const by = new Map<number, Diagnostic[]>();
    for (const d of data?.diagnostics ?? []) by.set(d.range.start.line, [...(by.get(d.range.start.line) ?? []), d]);
    return by;
  }, [data]);

  const show = (line: number) => {
    const el = host.current?.querySelector(`[data-line="${line}"]`);
    if (!el) return;
    el.scrollIntoView({ block: "center" });
    setFlash(line);
    setTimeout(() => setFlash((f) => (f === line ? null : f)), 1600);
  };
  // A line asked for from the Flowchart.
  useEffect(() => {
    if (!data || codeTarget.model !== id) return;
    const line = lineAt(data.code, codeTarget.offset);
    codeTarget.model = null;
    setTimeout(() => show(line), 0);
  }, [data]);

  if (error) return <p class="err" role="alert">{error}</p>;
  if (!data) return <p class="muted">Loading…</p>;
  const procedures = data.outline.filter((e) => e.kind === "procedure" || e.kind === "reporter");
  const declarations = data.outline.filter((e) => !(e.kind === "procedure" || e.kind === "reporter"));
  const diags = data.diagnostics;
  return (
    <div class="stack code-view">
      <div class="row">
        <select aria-label="Go to" class="grow" value="" onChange={(e) => {
          const v = (e.target as HTMLSelectElement).value;
          if (v) show(Number(v) - 1);
          (e.target as HTMLSelectElement).value = "";
        }}>
          <option value="">Go to…</option>
          {procedures.length > 0 && (
            <optgroup label="Procedures">
              {procedures.map((e) => <option key={`${e.name}${e.line}`} value={e.line}>{e.name}{e.kind === "reporter" ? " (reporter)" : ""}</option>)}
            </optgroup>
          )}
          {declarations.length > 0 && (
            <optgroup label="Declarations">
              {declarations.map((e) => <option key={`${e.name}${e.line}`} value={e.line}>{e.name} · {e.group ?? e.kind}</option>)}
            </optgroup>
          )}
        </select>
        <button class="small" aria-pressed={wrap} onClick={() => { setWrap(!wrap); store(WRAP_KEY, wrap ? "off" : "on"); }}>
          {wrap ? "Wrapped" : "Wrap"}
        </button>
        <button class="small" onClick={() => void load()}>Reload</button>
      </div>
      {diags === null ? (
        <p class="muted small">Problems show here once Logos's language server has checked this code; it does while
          the model's Code tab is open in Logos.</p>
      ) : diags.length === 0 ? (
        <p class="muted small">No problems.</p>
      ) : (
        <details class="card problems" open={diags.length <= 3}>
          <summary>{diags.length === 1 ? "1 problem" : `${diags.length} problems`}</summary>
          <ul>
            {diags.map((d, i) => (
              <li key={i}>
                <button class={`linkish sev${d.severity ?? 1}`} onClick={() => show(d.range.start.line)}>
                  Line {d.range.start.line + 1}: {d.message}
                </button>
              </li>
            ))}
          </ul>
        </details>
      )}
      <div class={`code${wrap ? " wrap" : ""}`} ref={host} role="region" aria-label="Code">
        {lines.map((line, i) => {
          const ds = problems.get(i);
          const worst = ds ? Math.min(...ds.map((d) => d.severity ?? 1)) : 0;
          return (
            <div key={i} data-line={i} class={`ln${worst ? ` sev${worst}` : ""}${flash === i ? " flash" : ""}`}>
              <span class="no" aria-hidden="true">{i + 1}</span>
              <span class="src">
                {tokenize(line, classifier).map((t) => (t.cls ? <span class={`tk-${t.cls}`}>{t.text}</span> : t.text))}
                {line === "" && "​"}
              </span>
              {ds?.map((d, j) => (
                <span key={j} class={`msg sev${d.severity ?? 1}`}>{SEVERITY[d.severity ?? 1] ?? "Problem"}: {d.message}</span>
              ))}
            </div>
          );
        })}
      </div>
    </div>
  );
}
