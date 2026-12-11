// The Equation in code tab's rules, with no DOM and no host calls, for app/tests: the starting
// settings, which inputs and arguments are needed, why Apply or the setup call is unavailable,
// and the parameters the host's preview and apply take.

import type {
  EquationApplied, EquationDesc, EquationForm, EquationParams, EquationState, EqFile, EqKind, EqStateEntry, EqStatus, PreviewFile,
} from "./types";

/** An equation with no kind (an older host) is a patch-layer one. */
export function kindOf(e: Pick<EquationDesc, "kind">): EqKind {
  return e.kind ?? "patch-layer";
}

/** Whether Apply can do anything for this equation: it must be available and not code-only. */
export function canApply(e: EquationDesc): boolean {
  return e.available && kindOf(e) !== "page-only";
}

/** The chip's short words for an equation's status. */
export function statusChip(s: EqStatus | undefined): string {
  switch (s) {
    case "checked": return "Checked";
    case "draft": return "Draft";
    case "from-showcase": return "From a showcase";
    default: return "Not rated";
  }
}

/** What the status means, in a sentence, for the chip's tooltip and the details. */
export function statusText(s: EqStatus | undefined): string {
  switch (s) {
    case "checked": return "Checked: the formula was read in its source and the code matches it.";
    case "draft": return "Draft: the formula comes from a secondary account and has not been checked against its source.";
    case "from-showcase": return "From a showcase: this code already runs in one of the showcase models; its formula was not re-read in a source.";
    default: return "This equation has no check recorded.";
  }
}

export interface SubjectGroup { subject: string; topics: { topic: string; equations: EquationDesc[] }[] }

/** The list's structure: subject headings (in the order they first appear), each with its topics, each equation under every subject it lists. Within a topic, equations that can be put in code come first. */
export function groupBySubject(equations: EquationDesc[]): SubjectGroup[] {
  const groups: SubjectGroup[] = [];
  for (const e of listOrder(equations)) {
    const subjects = e.subjects?.length ? e.subjects : [e.subject || "Other"];
    for (const subject of subjects) {
      let g = groups.find((x) => x.subject === subject);
      if (!g) { g = { subject, topics: [] }; groups.push(g); }
      const topic = e.topic ?? "";
      let t = g.topics.find((x) => x.topic === topic);
      if (!t) { t = { topic, equations: [] }; g.topics.push(t); }
      t.equations.push(e);
    }
  }
  return groups;
}

/** The sentence under a page-only equation: no Apply, copy the code. */
export function pageOnlyText(e: Pick<EquationDesc, "label">): string {
  return `${e.label} is shown as code only: copy it into your model.`;
}

/** The list on the left: the equations that can be put in code first, then those that cannot, each in the host's order. */
export function listOrder(equations: EquationDesc[]): EquationDesc[] {
  return [...equations.filter((e) => e.available), ...equations.filter((e) => !e.available)];
}

/** The sentence the host gives for an equation it cannot put in code. */
export function unavailableText(e: EquationDesc): string {
  const why = (e.unavailableReason ?? "").trim();
  return `${e.label} cannot be put in code yet.${why ? ` ${why}` : ""}`;
}

/** The value each argument starts with: its default, or empty (the host's catalog has none for cell-size, start-patches and the like). */
export function defaultArguments(e: EquationDesc): Record<string, string> {
  return Object.fromEntries(e.arguments.map((a) => [a.name, a.default ?? ""]));
}

/** The model's patch variable an input starts on: the one the host found, else one named like the input, else none. */
export function suggestInputs(e: EquationDesc, entry: EqStateEntry | undefined, patchVariables: string[]): Record<string, string> {
  const out: Record<string, string> = {};
  for (const input of e.inputs) {
    const found = entry?.inputs.find((i) => i.name === input.name)?.found;
    if (typeof found === "string" && patchVariables.includes(found)) out[input.name] = found;
    else if (found === true || patchVariables.includes(input.name)) out[input.name] = input.name;
    else out[input.name] = "";
  }
  return out;
}

/** The settings an equation starts with: what the model already has when the equation was applied, else the catalog's names. */
export function defaultForm(e: EquationDesc, entry: EqStateEntry | undefined, patchVariables: string[]): EquationForm {
  return {
    inputs: suggestInputs(e, entry, patchVariables),
    result: (entry?.applied && entry.result) || e.result?.name || "",
    procedure: (entry?.applied && entry.procedure) || e.procedure,
    args: defaultArguments(e),
    callInSetup: false,
  };
}

/** An argument must be filled in when it has no default and either the equation is a reporter (the call shown is the one to paste; the host refuses it otherwise) or the call goes in setup (otherwise a procedure takes it when it is called). */
export function argumentRequired(defaultValue: string | null, callInSetup: boolean, kind: EqKind = "patch-layer"): boolean {
  // A starting value that is empty is no starting value.
  return (defaultValue == null || defaultValue.trim() === "") && (kind === "reporter" || callInSetup);
}

/** Why "Call it in setup" cannot be ticked, or null when it can. */
export function callInSetupDisabledReason(hasSetup: boolean): string | null {
  return hasSetup ? null : "This model has no setup procedure to put the call in. Add one, or call the procedure from your own code.";
}

/** A NetLogo name: not empty, no spaces, none of the characters that end or open a name, and not a number. */
export function isNetLogoName(s: string): boolean {
  return s.length > 0 && !/[\s()[\]{}";]/.test(s) && Number.isNaN(Number(s));
}

/** Everything that keeps Preview and Apply from running, as plain sentences (empty when they can run). */
export function problems(e: EquationDesc, form: EquationForm, state: Pick<EquationState, "hasSetup">): string[] {
  const out: string[] = [];
  if (!e.available) return [unavailableText(e)];
  if (kindOf(e) === "page-only") return [pageOnlyText(e)];
  if (kindOf(e) === "reporter") {
    for (const a of e.arguments) {
      if (argumentRequired(a.default, false, "reporter") && !(form.args[a.name] ?? "").trim()) out.push(`Give ${a.name} a value: it has no starting value.`);
    }
    return out;
  }
  for (const i of e.inputs) {
    if (!(form.inputs[i.name] ?? "").trim()) out.push(`Choose the patch variable that holds ${i.name}.`);
  }
  const result = form.result.trim();
  if (e.result) {
    if (!isNetLogoName(result)) out.push("Give the result variable a name without spaces or brackets.");
    else if (e.inputs.some((i) => (form.inputs[i.name] ?? "").trim() === result)) out.push(`${result} is also an input; the result needs a variable of its own.`);
  }
  if (!isNetLogoName(form.procedure.trim())) out.push("Give the procedure a name without spaces or brackets.");
  if (form.callInSetup) {
    const why = callInSetupDisabledReason(state.hasSetup);
    if (why) out.push(why);
    for (const a of e.arguments) {
      if (argumentRequired(a.default, true) && !(form.args[a.name] ?? "").trim()) out.push(`Give ${a.name} a value: the call in setup needs it.`);
    }
  }
  return out;
}

/** What goes to the host's preview and apply. Names equal to the catalog's are left out, as are empty arguments, so the host's own defaults apply. */
export function buildParams(e: EquationDesc, form: EquationForm): EquationParams {
  if (kindOf(e) === "reporter") {
    // A reporter takes arguments only: no inputs, result, procedure or setup call.
    const args: Record<string, string> = {};
    for (const a of e.arguments) {
      const v = (form.args[a.name] ?? "").trim();
      if (v) args[a.name] = v;
    }
    return { equation: e.id, inputs: {}, arguments: args, callInSetup: false };
  }
  const inputs: Record<string, string> = {};
  for (const i of e.inputs) inputs[i.name] = (form.inputs[i.name] ?? "").trim();
  const args: Record<string, string> = {};
  for (const a of e.arguments) {
    const v = (form.args[a.name] ?? "").trim();
    if (v) args[a.name] = v;
  }
  const params: EquationParams = { equation: e.id, inputs, arguments: args, callInSetup: form.callInSetup };
  const result = form.result.trim();
  if (e.result && result && result !== e.result.name) params.result = result;
  const procedure = form.procedure.trim();
  if (procedure && procedure !== e.procedure) params.procedure = procedure;
  return params;
}

export function sameForm(a: EquationForm, b: EquationForm): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Whether Apply has nothing to do: the equation is in the model under these names, with its call if one is asked for. */
export function alreadyApplied(entry: EqStateEntry | undefined, form: EquationForm): boolean {
  if (!entry?.applied) return false;
  if (entry.kind === "reporter") return true;
  return entry.procedure === form.procedure.trim() && (!form.callInSetup || entry.called);
}

/** The badge under the preview: true says the two engines give the same numbers. */
export function sameNumbersText(v: boolean | string | null | undefined): { same: boolean; text: string } {
  if (typeof v === "string" && v.trim()) return { same: true, text: v.trim() };
  if (v === true) return { same: true, text: "Same numbers in NetLogo and Logos" };
  return { same: false, text: "Same numbers in NetLogo and Logos: not confirmed for this equation yet" };
}

/** What happens to one library file when applying, in plain words. */
export function fileText(f: EqFile | PreviewFile): string {
  if (f.status === "different") return "A different file with this name is beside the model. Apply stops; rename or move it first.";
  if (f.status === "included-elsewhere") return "Already included through another file; nothing is copied.";
  if (f.action === "copy") return "Copied beside the model, unchanged.";
  if (f.action === "keep") return f.status === "same" ? "Already beside the model, kept as it is." : "Kept as it is.";
  return "Not needed.";
}

/** The footer's sentence: what applying does (not applied yet) or that it was done. */
export function footerText(applied: boolean, callInSetup: boolean, kind: EqKind = "patch-layer"): string {
  if (applied) return "Applied.";
  if (kind === "page-only") return "Shown as code only: copy it into your model.";
  if (kind === "reporter") return "Not applied yet. Applying copies the library file beside the model and adds the include, as one undo step. The call is yours to place.";
  return `Not applied yet. Applying copies the library file beside the model and adds the include, the result variable, the procedure${callInSetup ? " and its call in setup" : ""} as one undo step.`;
}

/** What Apply did, in words: the files, the variable, the procedure, the call. `askedSetup` is whether the box "call it at the end of setup" was on. */
export function appliedWords(r: EquationApplied, askedSetup: boolean): string {
  const parts: string[] = [];
  const wrote = r.files.filter((f) => f.wrote).map((f) => f.name);
  const kept = r.files.filter((f) => !f.wrote).map((f) => f.name);
  if (wrote.length) parts.push(`copied ${wrote.join(", ")} beside the model`);
  if (kept.length) parts.push(`${kept.join(", ")} ${kept.length === 1 ? "was" : "were"} already there and kept`);
  if (r.addedVariables.length) parts.push(`added the patch variable${r.addedVariables.length === 1 ? "" : "s"} ${r.addedVariables.join(", ")}`);
  if (r.kind === "reporter") parts.push(`the reporter ${r.procedure} is ready${r.callTemplate ? `; call it as ${r.callTemplate}` : ""}`);
  else parts.push(`added the procedure ${r.procedure}`);
  if (r.setupCall) parts.push(`added the call ${r.setupCall} to setup`);
  else if (askedSetup && r.kind !== "reporter") parts.push("added no call to setup");
  return `Applied: ${parts.join("; ")}.`;
}

/** The call a person writes into the code for this equation with the values now in the form (a reporter's, or a procedure's), for copying. */
export function callText(e: EquationDesc, form: EquationForm): string {
  const name = kindOf(e) === "reporter" ? e.reporter ?? e.procedure : form.procedure.trim() || e.procedure;
  const vals = e.arguments.map((a) => {
    const v = (form.args[a.name] ?? "").trim() || (a.default ?? "").trim() || a.name;
    return /\s/.test(v) ? `(${v})` : v;
  });
  return [name, ...vals].join(" ");
}

export const UNDO_LINE = "Undo is Edit > Undo; copied .nls files stay beside the model.";
