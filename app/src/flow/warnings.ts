/** The message a Flowchart warning's "Fix with the assistant" sends: what the warning is on, and
 * the warning, whose code is between backticks. It names the Flowchart, so the chat becomes a
 * chart chat and the assistant sees the chart. */
export function fixWarningMessage(subject: string, warning: string): string {
  const w = warning.trim();
  return `The Flowchart warns about ${subject}: ${w}${/[.!?]$/.test(w) ? "" : "."} Please fix this in the code.`;
}
