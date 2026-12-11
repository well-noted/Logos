// Helper that moves literal English UI text into src/i18n/en.json.
//   node tools/i18n-extract.mjs src/firstrun/launcher.tsx [more files]   (add --dry to only list)
// It rewrites two safe shapes in .tsx files and nothing else:
//   JSX text on one line      >Open a model<          ->  >{t("launcher.open_a_model")}<
//   string attributes         title="Close"           ->  title={t("launcher.close")}
// English stays byte-identical because the catalog stores the exact original text. Text in
// <code>, <kbd>, <pre> and anything that looks like code is left alone. Review the diff.
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { relative, sep } from "node:path";

const dry = process.argv.includes("--dry");
const files = process.argv.slice(2).filter((a) => !a.startsWith("--"));
const enPath = "src/i18n/en.json";
const en = existsSync(enPath) ? JSON.parse(readFileSync(enPath, "utf8")) : {};
const SKIP_TAGS = new Set(["code", "kbd", "pre", "samp", "var", "style", "script", "tt"]);
const ATTRS = ["title", "aria-label", "placeholder", "alt", "aria-description"];
// A `>` that ends a tag (after }, ", ', a word character, / or )) or a closing tag, then one line of text, then `<`.
const JSX_TEXT = /([}"'\w/)]>|<\/[A-Za-z][A-Za-z0-9.]*>)([^<>{}\n]*[A-Za-z][^<>{}\n]*)(?=<)/g;
// The same at the end of a line (the next line starts with a tag).
const JSX_TEXT_EOL = new RegExp(JSX_TEXT.source.replace(/[(][?]=<[)]$/, "$"), "g");

// Text that has simple {expressions} in it: >Step {n} of {total}< becomes one message with {n} and {total}.
const EXPR = /[{][A-Za-z_][\w.\[\]()+ -]*[}]/.source;
const JSX_MIXED = new RegExp(/([}"'\w/)]>|<\/[A-Za-z][A-Za-z0-9.]*>)/.source + "((?:[^<>{}\n]|" + EXPR + ")*" + EXPR + "(?:[^<>{}\n]|" + EXPR + ")*)(?=<)", "g");

function slug(text) {
  const words = text.toLowerCase().replace(/[^a-z0-9\s]/g, " ").split(/\s+/).filter(Boolean).slice(0, 6);
  return words.join("_") || "text";
}
function keyFor(scope, text) {
  const base = `${scope}.${slug(text)}`;
  let k = base, n = 2;
  while (k in en && en[k] !== text) k = `${base}_${n++}`;
  en[k] = text;
  return k;
}
const looksLikeCode = (s) => /[=;{}<>]|&&|\|\||=>|\$\{/.test(s) || /^[a-z]+(-[a-z0-9]+)+$/.test(s)
  || (/^[a-z][a-zA-Z0-9]*$/.test(s) && /[A-Z]/.test(s));
// Text that is really TypeScript between a generic's > and the next <, or a ternary between two elements.
const codeish = (s) => /^\s*[)\]:,;?|&]/.test(s) || /\s[?:]\s|[?]\s*$/.test(s) || /[a-z]+[A-Z]\w*|\w[.]\w+[^ ]*\s*[?]/.test(s) || /^\s*[a-z]+\s*[(]/.test(s);
const hasWords = (s) => (s.match(/[A-Za-z]/g) ?? []).length >= 2;


// Several lines of plain text between a tag that ends one line and a tag that starts a later one.
// JSX joins them with single spaces, so the message is the trimmed lines joined by a space.
const EXPR_RE = new RegExp(EXPR, "g");
function multiline(lines, scope, bump) {
  const textLine = (l) => {
    const t = l.trim();
    if (!t || /^(\/\/|\*|\/\*)/.test(t)) return false;
    const lit = t.replace(EXPR_RE, "");
    if (/[<>{};=`$]|\\|&|\w\(/.test(lit) || /^[)\]:,?|]/.test(t) || !hasWords(lit)) return false;
    if (/^(return|const|let|var|if|else|for|while|import|export|function|case|break|await|throw)\b/.test(t)) return false;
    return true;
  };
  for (let i = 1; i < lines.length - 1; i++) {
    if (!textLine(lines[i])) continue;
    const prev = lines[i - 1].trimEnd();
    if (!(/[^=\/]>$/.test(prev) || /<\/[A-Za-z0-9.]+>$/.test(prev)) || /^\s*(\/\/|\*)/.test(prev)) continue;
    let j = i;
    while (j + 1 < lines.length && textLine(lines[j + 1])) j++;
    const next = lines[j + 1].trimStart();
    if (!(next.startsWith("</") || next.startsWith("<"))) { i = j; continue; }
    // A single line of one word or two is more likely a label split by a formatter; still text, so keep.
    const raw = lines.slice(i, j + 1).map((l) => l.trim()).join(" ");
    if (j === i && /[{]/.test(raw)) { i = j; continue; }
    const used = new Set();
    const params = [];
    const msg = raw.replace(/[{]([^{}]*)[}]/g, (_, expr) => {
      let base = (expr.match(/([A-Za-z_]\w*)(?=[^A-Za-z_\w]*$)/) ?? ["n"])[1];
      if (base === "length") base = "count";
      let name = base, k = 2;
      while (used.has(name)) name = base + k++;
      used.add(name);
      params.push(`${name}: ${expr.trim()}`);
      return "{" + name + "}";
    });
    const indent = lines[i].match(/^\s*/)[0];
    lines.splice(i, j - i + 1, `${indent}{$t("${keyFor(scope, msg)}"${params.length ? `, { ${params.join(", ")} }` : ""})}`);
    bump();
  }
}

let total = 0;
for (const file of files) {
  const rel = relative("src", file).split(sep).join("/").replace(/\.tsx?$/, "");
  const scope = rel.replace(/\//g, ".");
  const depth = rel.split("/").length - 1;
  const jsx = file.endsWith(".tsx") && !process.argv.includes("--toasts-only");
  const importPath = (depth ? "../".repeat(depth) : "./") + "i18n";
  let src = readFileSync(file, "utf8");
  let count = 0;
  const lines = src.split("\n");
  for (let li = 0; li < lines.length; li++) {
    let line = lines[li];
    if (/^\s*(\/\/|\*|\/\*)/.test(line)) continue;
    line = !jsx ? line : line.replace(/^[ 	]*</.test(lines[li + 1] ?? "") ? JSX_TEXT_EOL : JSX_TEXT, (m, open, text, off) => {
      // The tag this text follows: an opening <code>, <kbd>... keeps its text.
      if (!open.startsWith("</")) {
        const upto = line.slice(0, off + open.length);
        const tag = (upto.slice(upto.lastIndexOf("<")).match(/^<([A-Za-z][A-Za-z0-9.]*)/) ?? [])[1];
        if (tag && SKIP_TAGS.has(tag)) return m;
      }
      if (/&/.test(text) || looksLikeCode(text.trim()) || !hasWords(text) || codeish(text)) return m;
      const lead = text.match(/^\s*/)[0], trail = text.match(/\s*$/)[0];
      const core = text.slice(lead.length, text.length - trail.length);
      if (!core) return m;
      count++;
      return `${open}${lead}{$t("${keyFor(scope, core)}")}${trail}`;
    });
    line = !jsx ? line : line.replace(JSX_MIXED, (m, open, text, off) => {
      if (!open.startsWith("</")) {
        const upto = line.slice(0, off + open.length);
        const tag = (upto.slice(upto.lastIndexOf("<")).match(/^<([A-Za-z][A-Za-z0-9.]*)/) ?? [])[1];
        if (tag && SKIP_TAGS.has(tag)) return m;
      }
      const lit = text.replace(/[{][^{}]*[}]/g, "");
      if (/&/.test(lit) || !hasWords(lit) || codeish(lit) || /[?]|function/.test(lit)) return m;
      const used = new Set();
      const params = [];
      const msg = text.replace(/[{]([^{}]*)[}]/g, (_, expr) => {
        let base = (expr.match(/([A-Za-z_]\w*)(?=[^A-Za-z_\w]*$)/) ?? ["n"])[1];
        if (base === "length") base = "count";
        let name = base, i = 2;
        while (used.has(name)) name = base + i++;
        used.add(name);
        params.push(`${name}: ${expr.trim()}`);
        return "{" + name + "}";
      });
      const lead = msg.match(/^\s*/)[0], trail = msg.match(/\s*$/)[0];
      const core = msg.slice(lead.length, msg.length - trail.length);
      count++;
      return `${open}${lead}{$t("${keyFor(scope, core)}", { ${params.join(", ")} })}${trail}`;
    });
    // Literal toasts: showToast("Saved.") -> showToast($t("file.saved")).
    line = line.replace(/showToast\(("[^"\\$]*[A-Za-z][^"\\$]*")\)/g, (m, lit) => {
      const text = JSON.parse(lit);
      count++;
      return `showToast($t("${keyFor(scope, text)}"))`;
    });
    for (const a of (jsx ? ATTRS : [])) {
      line = line.replace(new RegExp("([ ]" + a + ")=\"([^\"{}]*[A-Za-z][^\"{}]*)\"", "g"), (m, name, text) => {
        if (looksLikeCode(text) || !hasWords(text)) return m;
        count++;
        return `${name}={$t("${keyFor(scope, text)}")}`;
      });
    }
    lines[li] = line;
  }
  if (jsx) multiline(lines, scope, () => { count++; });
  src = lines.join("\n");
  if (count && !src.includes(`import { $t } from "${importPath}";`) && !new RegExp("^import [{][^}]*[ ,{][$]t[ ,}][^}]*[}] from \"" + importPath.replace(/[.]/g, "[.]") + "\";", "m").test(src)) {
    const all = src.split("\n");
    let last = -1;
    for (let i = 0; i < all.length; i++) if (/^import .* from ".*";\s*$/.test(all[i]) || /^} from ".*";\s*$/.test(all[i])) last = i;
    all.splice(last + 1, 0, `import { $t } from "${importPath}";`);
    src = all.join("\n");
  }
  total += count;
  console.log(`${file}: ${count}`);
  if (!dry && count) writeFileSync(file, src);
}
if (!dry) writeFileSync(enPath, JSON.stringify(Object.fromEntries(Object.entries(en).sort(([a], [b]) => (a < b ? -1 : 1))), null, 2) + "\n");
console.log(`${total} strings${dry ? " (dry)" : ""}`);
