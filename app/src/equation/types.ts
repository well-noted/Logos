// The shapes of the host's equation commands (crates/logos-app/src/equation.rs): camelCase JSON.
// A field whose exact shape is not pinned down is marked "guess"; the only code that calls the
// host is host.ts.

import type { Change } from "../assistant/approvals";

export interface EqInput { name: string; description: string; unit: string }

export type EqValueType = "number" | "list" | "agentset" | "string" | "boolean";

export interface EqArgument { name: string; description: string; unit: string; default: string | null; valueType?: EqValueType }

/** What a reporter hands back. */
export interface EqReturns { name: string; description: string; unit: string; valueType?: EqValueType }

export type EqKind = "patch-layer" | "reporter" | "page-only";
export type EqStatus = "checked" | "draft" | "from-showcase";

export interface EqResult { name: string; description: string; unit: string }

export interface EquationDesc {
  id: string;
  label: string;
  description: string;
  reference: string;
  /** Kind, subject, status and the fields below are the host's catalog. */
  kind: EqKind;
  subject: string;
  subjects: string[];
  topic: string;
  status: EqStatus;
  /** One line: what was read and where, or which showcase file the code comes from. */
  evidence: string;
  /** The source as recorded, or null. */
  source: string | null;
  available: boolean;
  unavailableReason: string | null;
  /** The library file that holds the reporter (patch-layer: the last of `files`; page-only: null). */
  libraryFile: string | null;
  requiresFiles: string[];
  /** Reporter kind: the reporter's name. */
  reporter: string | null;
  returns: EqReturns | null;
  /** Reporter kind: how a model calls it, with the argument names. */
  callTemplate: string | null;
  /** Reporter: its text in the library file. Page-only: the snippet to copy. */
  code: string | null;
  usesRandom: boolean;
  /** The library files the equation brings (guess: file names). */
  files: string[];
  /** The default procedure name. */
  procedure: string;
  result: EqResult | null;
  inputs: EqInput[];
  arguments: EqArgument[];
  /** Whether NetLogo and Logos give the same numbers. Guess: a boolean (a string is shown as it is). */
  sameNumbers: boolean | string | null;
}

export interface EquationCatalog { equations: EquationDesc[] }

export type FileStatus = "absent" | "same" | "different" | "included-elsewhere";
export type FileAction = "copy" | "keep" | "none";

export interface EqFile { name: string; status: FileStatus; action: FileAction }

export interface EqStateEntry {
  id: string;
  kind?: EqKind;
  available: boolean;
  /** Whether the model's code already has this equation's procedure. */
  applied: boolean;
  /** The procedure name in the model (guess: empty or the default when not applied). */
  procedure: string;
  /** Guess: `found` is the model's patch variable that matches the input (a name), or true when
   * the input's own name is one, or null/false when nothing matches. */
  inputs: { name: string; found: string | boolean | null }[];
  result: string;
  resultDeclared: boolean;
  called: boolean;
  files: EqFile[];
}

export interface EquationState {
  equations: EqStateEntry[];
  patchVariables: string[];
  hasSetup: boolean;
}

/** What preview and apply take. `inputs` is keyed by the equation's default input names. */
export interface EquationParams {
  equation: string;
  inputs: Record<string, string>;
  result?: string;
  procedure?: string;
  arguments: Record<string, string>;
  callInSetup: boolean;
}

export interface PreviewFile { name: string; action: FileAction; status: FileStatus }

export interface EquationPreview {
  summary: string;
  procedureText: string;
  procedure: string;
  setupCall: string | null;
  addedVariables: string[];
  files: PreviewFile[];
  notes: string[];
  sameNumbers: boolean | string | null;
  change: Change | null;
  kind?: EqKind;
  /** Reporter: the call with the given expressions filled in. */
  callTemplate?: string | null;
}

export interface EquationApplied {
  files: { name: string; wrote: boolean }[];
  procedure: string;
  addedVariables: string[];
  setupCall: string | null;
  notes: string[];
  summary: string;
  state: EquationState;
  kind?: EqKind;
  callTemplate?: string | null;
}

/** The settings form for one equation. */
export interface EquationForm {
  inputs: Record<string, string>;
  result: string;
  procedure: string;
  args: Record<string, string>;
  callInSetup: boolean;
}
