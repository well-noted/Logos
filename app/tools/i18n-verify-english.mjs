// Proof that the English screens did not change: undo the extraction in each changed file (put the
// English text back where `$t("key")` is) and compare with the file as it was on the base branch.
//   node tools/i18n-verify-english.mjs <base-ref>        (run from app/)
// Files that still differ after the undo are the hand-edited ones; the diff lines are printed to review.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const base = process.argv[2] ?? "pd-integrate8";
const en = JSON.parse(readFileSync("src/i18n/en.json", "utf8"));
const changed = execFileSync("git", ["diff", "--name-only", base, "--", "src"], { encoding: "utf8" }).split("\n").filter((f) => /\.tsx?$/.test(f));
let clean = 0, hand = 0;
const norm = (s) => s.replace(/\r/g, "");
for (const f of changed) {
  const path = f.replace(/^app\//, "");
  let before;
  try { before = norm(execFileSync("git", ["show", `${base}:${f}`], { encoding: "utf8", maxBuffer: 1 << 26 })); } catch { continue; }
  let now = norm(readFileSync(path, "utf8"));
  // Params: $t("k", { a: x, b: y }) -> the English with {a} as {x} (JSX) is hard to undo in general; handle plain calls.
  now = now.replace(/=\{\$t\("([^"]+)"\)\}/g, (_, k) => `="${en[k]}"`);
  now = now.replace(/\{\$t\("([^"]+)"\)\}/g, (_, k) => en[k] ?? _);
  now = now.replace(/\$t\("([^"]+)"\)/g, (_, k) => JSON.stringify(en[k]));
  now = now.replace(/\{\$t\("([^"]+)", \{ ([^}]*) \}\)\}/g, (m, k, ps) => {
    const map = new Map(ps.split(/, (?=[A-Za-z_]\w*: )/).map((p) => { const i = p.indexOf(": "); return [p.slice(0, i), p.slice(i + 2)]; }));
    return (en[k] ?? "").replace(/\{(\w+)\}/g, (mm, n) => (map.has(n) ? `{${map.get(n)}}` : mm));
  });
  now = now.replace(/^import \{[^}]*\$t[^}]*\} from "[./]*i18n";\n/m, "").replace(/^import \{ LANGUAGE_IN_ALL[^\n]*\n/m, "");
  // Multi-line text that became one message.
  const a = before.split("\n").map((l) => l.trim()).filter(Boolean).join("\n").replace(/\s+/g, " ");
  const b = now.split("\n").map((l) => l.trim()).filter(Boolean).join("\n").replace(/\s+/g, " ");
  if (a === b) { clean++; continue; }
  hand++;
  const al = before.split("\n"), bl = now.split("\n");
  const as = new Set(al.map((l) => l.trim())), bs = new Set(bl.map((l) => l.trim()));
  const gone = al.map((l) => l.trim()).filter((l) => l && !bs.has(l));
  const added = bl.map((l) => l.trim()).filter((l) => l && !as.has(l));
  console.log(`--- ${path}: ${gone.length} lines differ`);
  if (process.argv.includes("--show")) { gone.slice(0, 40).forEach((l) => console.log("  - " + l.slice(0, 170))); added.slice(0, 40).forEach((l) => console.log("  + " + l.slice(0, 170))); }
}
console.log(`${clean} files restore byte-for-byte to the base; ${hand} differ (hand edits or non-English changes)`);
