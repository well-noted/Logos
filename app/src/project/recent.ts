// File › Open Recent: the recent models as menu entries, each with its file name and the
// folder it is in, so two models of the same name can be told apart. Kept apart from the
// components so the tests can run it.

export interface RecentEntry { path: string; name: string; folder: string }

/** The first `max` recent paths, newest first as settings keep them. The folder is the last two
 * folders of the path, after "…" when there are more. */
export function recentEntries(paths: string[], max = 10): RecentEntry[] {
  return paths.slice(0, max).map((path) => {
    const sep = path.includes("\\") ? "\\" : "/";
    const parts = path.split(/[\\/]/).filter(Boolean);
    const name = parts.pop() ?? path;
    const last = parts.slice(-2).join(sep);
    return { path, name, folder: parts.length > 2 ? `…${sep}${last}` : last };
  });
}
