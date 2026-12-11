// The list of keyboard shortcuts under Help, made from the
// commands themselves so it can't fall out of step, plus the keys of the code editor, the
// notebook and the interface editor, which aren't commands. Kept free of the page so it can be
// tested on its own.

export interface ShortcutCommand {
  title: string;
  menu: string;
  key?: string;
  keys?: string[];
}

export interface ShortcutGroup {
  title: string;
  rows: { action: string; keys: string[] }[];
}

/** Keys that work inside one part of the window rather than everywhere. */
export const LOCAL_SHORTCUTS: ShortcutGroup[] = [
  {
    title: "Code editor",
    rows: [
      { action: "Undo or redo a change to the code", keys: ["Ctrl+Z", "Ctrl+Y"] },
      { action: "Find in the code", keys: ["Ctrl+F"] },
    ],
  },
  {
    title: "Notebook",
    rows: [
      { action: "Run the cell and go to the next", keys: ["Shift+Enter"] },
      { action: "Run the cell and stay on it", keys: ["Ctrl+Enter"] },
      { action: "Run the cell and add one below", keys: ["Alt+Enter"] },
      { action: "Edit the selected cell", keys: ["Enter"] },
      { action: "Stop editing the cell", keys: ["Escape"] },
      { action: "Select the cell above or below", keys: ["Up", "Down"] },
      { action: "Add a code cell above or below", keys: ["A", "B"] },
      { action: "Add an analysis", keys: ["T"] },
      { action: "Delete the selected cell", keys: ["D D"] },
    ],
  },
  {
    title: "Editing the interface",
    rows: [
      { action: "Delete the selected widget", keys: ["Delete"] },
      { action: "Unselect the widget", keys: ["Escape"] },
    ],
  },
];

const MENU_ORDER = ["File", "Edit", "View", "Model", "Run", "Tools", "Help"];

/** The commands that have keys, by menu in the menu bar's order, then the local keys. A
 *  command listed twice under one title (Redo has two keys) is one row with both keys. */
export function shortcutGroups(commands: ShortcutCommand[]): ShortcutGroup[] {
  const groups: ShortcutGroup[] = [];
  for (const menu of MENU_ORDER) {
    const rows: ShortcutGroup["rows"] = [];
    for (const c of commands) {
      if (c.menu !== menu || !c.key) continue;
      const keys = [c.key, ...(c.keys ?? [])];
      const same = rows.find((r) => r.action === c.title);
      if (same) same.keys.push(...keys.filter((k) => !same.keys.includes(k)));
      else rows.push({ action: c.title, keys });
    }
    if (rows.length) groups.push({ title: `${menu} menu`, rows });
  }
  return [...groups, ...LOCAL_SHORTCUTS];
}
