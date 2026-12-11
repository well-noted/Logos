// The pure parts of the open data pages (opendata.tsx), kept apart so the tests can run them.

/** The ids the user has allowed (text entries only). */
export function approvedSources(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((s): s is string => typeof s === "string" && s.trim() !== "") : [];
}
export const withSource = (list: string[], id: string): string[] => (list.includes(id) ? list : [...list, id]);
export const withoutSource = (list: string[], id: string): string[] => list.filter((x) => x !== id);

/** First and last year typed; `null` while they do not read as years. */
export function readYears(from: string, to: string): { from: number; to: number } | null {
  const a = Number(from.trim()), b = Number(to.trim());
  if (!from.trim() || !to.trim() || !Number.isInteger(a) || !Number.isInteger(b) || a < 1000 || b > 2100) return null;
  return a <= b ? { from: a, to: b } : { from: b, to: a };
}

