// What Apply tells the user when it did not apply: why, not only
// that it didn't.

/** The part of an Apply result the message needs. */
export interface ApplyError { message: string; detail?: string | null }

/**
 * The toast for an Apply: nothing applied because a widget can't work (named in Problems), the code
 * has errors, or all went well. Problems has the list; the toast says which kind and how many.
 */
export function applyToastText(
  compiled: boolean, errors: ApplyError[], okText: string, codeErrorsText: string,
  /** The error's message with where it is (procedure and line), when the caller can say. */
  located?: (e: ApplyError & { span?: [number, number] }) => string,
): string {
  if (compiled) return okText;
  const widgets = errors.filter((e) => e.detail === "widget");
  if (widgets.length === 0) {
    const first = errors[0] as (ApplyError & { span?: [number, number] }) | undefined;
    return located && first?.span ? `${codeErrorsText} (${located(first)})` : codeErrorsText;
  }
  const first = widgets[0].message;
  return widgets.length === 1
    ? `Not applied: ${first}`
    : `Not applied: ${widgets.length} widget problems, the first is ${first}`;
}
