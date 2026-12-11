// Adds the catalog keys for the data tables whose English lives in TypeScript objects (the Settings
// pages and rows) to src/i18n/en.json. Run after editing those tables:  node tools/i18n-dump.mjs
// tests/i18n.test.ts fails if en.json and the tables disagree, so the English cannot drift.
import * as esbuild from "esbuild";
import { readFileSync, writeFileSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const dir = mkdtempSync(join(tmpdir(), "i18n-dump-"));
const out = join(dir, "tables.mjs");
await esbuild.build({ entryPoints: ["src/settings/settingspages.ts"], outfile: out, bundle: true, platform: "node", format: "esm", logLevel: "error" });
const mod = await import(pathToFileURL(out).href);
const en = JSON.parse(readFileSync("src/i18n/en.json", "utf8"));
for (const k of Object.keys(en)) if (/^(settingpage|settinggroup|settingsection|setting)[.]/.test(k)) delete en[k];
for (const p of mod.PAGES) {
  en[`settingpage.${p.id}.name`] = p.name;
  en[`settingpage.${p.id}.title`] = p.title;
  en[`settinggroup.${p.group}`] = p.group;
}
for (const s of mod.SETTINGS) {
  en[`settingsection.${s.section}`] = s.section;
  en[`setting.${s.id}.name`] = s.name;
  en[`setting.${s.id}.desc`] = s.desc;
  if (s.words) en[`setting.${s.id}.words`] = s.words;
}
// Commands (menus and the palette): titles are string literals in commands.ts, read as text.
for (const k of Object.keys(en)) if (/^(cmd|menu|tab)[.]/.test(k)) delete en[k];
const cmds = readFileSync("src/commands.ts", "utf8");
for (const m of cmds.matchAll(/id: "([A-Za-z0-9._-]+)", (?:menu: "[A-Za-z]+", )?title: "([^"]+)"/g)) en[`cmd.${m[1]}`] = m[2];
en["cmd.help.palette"] = "All commands…";
en["cmd.edit.note"] = "In the code editor, Ctrl+Z, Ctrl+Y and Ctrl+F work on the code";
en["cmd.tools.settings"] = "Settings…";
for (const m of ["File", "Edit", "View", "Model", "Run", "Tools", "Help"]) en[`menu.${m}`] = m;
for (const [id, label] of [["interface", "Interface"], ["info", "Info"], ["code", "Code"], ["flowchart", "Flowchart"], ["landscape", "3D view"], ["notebooks", "Notebooks"]]) en[`tab.${id}`] = label;
writeFileSync("src/i18n/en.json", JSON.stringify(Object.fromEntries(Object.entries(en).sort(([a], [b]) => (a < b ? -1 : 1))), null, 2) + "\n");
console.log("keys:", Object.keys(en).length);
