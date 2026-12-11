// The only file that calls the host's equation commands (crates/logos-app/src/equation.rs).
// If their names or shapes change, this is the one place to change.

import { invoke } from "@tauri-apps/api/core";
import { noteMissing, userErrorText } from "../ipc";
import type { EquationApplied, EquationCatalog, EquationParams, EquationPreview, EquationState } from "./types";

export const equationCatalog = () => invoke<EquationCatalog>("equation_catalog");

export const equationState = (id: number) => invoke<EquationState>("equation_state", { id });

export const equationPreview = (id: number, params: EquationParams) => invoke<EquationPreview>("equation_preview", { id, params });

export const equationApply = (id: number, params: EquationParams) => invoke<EquationApplied>("equation_apply", { id, params });

/** An error's words for this tab: the host's refusal as it came (nothing was written), or, for a host
 * without the equation commands, a sentence saying so. */
export function equationError(e: unknown): string {
  noteMissing(e);
  return userErrorText(e, "equations in code");
}
