import { test } from "node:test";
import assert from "node:assert/strict";
import { contrastOn, linkOk, styleOf } from "../src/info/html";
import { remoteMedia, render, renderInfo } from "../src/info/markdown";

const none = () => false;
const info = (md: string) => renderInfo(md, none);

test("a table keeps its structure and the attributes NetLogo draws", () => {
  const html = info('<table border="1" cellpadding="4" cellspacing="0" width="60%">\n<caption>Cap</caption>\n<tr><th align="left" colspan="2">Head</th></tr>\n<tr><td valign="top" width="30%">a<br>b</td><td align="right">2</td></tr>\n</table>');
  assert.match(html, /<table border="1" cellpadding="4" cellspacing="0" width="60%">/);
  assert.match(html, /<th colspan="2" align="left">Head<\/th>/);
  assert.match(html, /<td valign="top" width="30%">a<br>b<\/td>/);
  assert.match(html, /<caption>Cap<\/caption>/);
});

test("a table split by blank lines still comes out as one", () => {
  const html = info('<table border="1">\n\n<tr><td>after blank line</td></tr>\n\n</table>');
  assert.match(html, /<table border="1">/);
  assert.match(html, /<td>after blank line<\/td>/);
  assert.match(html, /<\/table>/);
});

test("inline tags, lists and blocks are kept", () => {
  const html = info('Line<br>two <b>b</b> <i>i</i> <u>u</u> <sup>s</sup> <code>c</code> <font color="green" size="5" face="Courier">f</font>\n\n<center>mid</center>\n<hr>\n<ul><li>one</li></ul>');
  for (const frag of ["<br>", "<b>b</b>", "<i>i</i>", "<u>u</u>", "<sup>s</sup>", "<code>c</code>", '<font color="green" size="5" face="Courier">f</font>', "<center>mid</center>", "<hr>", "<li>one</li>"]) {
    assert.ok(html.includes(frag), frag);
  }
});

test("script, style, frames, forms and comments are dropped with their contents", () => {
  const html = info('<script>alert(1)</script>after\n\n<style>td{color:red}</style>after\n\n<iframe src="https://example.org"></iframe>x\n\n<!-- hidden -->y\n\n<form action="/x"><button>go</button></form>z');
  assert.doesNotMatch(html, /alert|color:red|iframe|hidden|form|button|example\.org/);
  for (const w of ["after", "x", "y", "z"]) assert.ok(html.includes(w), w);
});

test("event handlers, classes and unknown attributes never get through", () => {
  const html = info('<span onclick="alert(1)" onmouseover=x class="a" id="b" data-x="1">s</span> <td onclick="x()" style="color:red;onload:1">c</td>');
  assert.doesNotMatch(html, /onclick|onmouseover|onload|class=|id=|data-x|alert/);
  assert.match(html, /<span>s<\/span>/);
  assert.match(html, /style="color:red"/);
});

test("style keeps the properties NetLogo draws and nothing that loads or escapes", () => {
  const css = styleOf("color: Red; background: url(http://x/a.png); background-color:#ABC; position:fixed; border: 1px solid #000; padding:2px 4px; font-size:20px; width:expression(alert(1)); margin:-5px; text-align:center");
  assert.deepEqual([...css], [
    ["color", "red"], ["background-color", "#abc"], ["border", "1px solid #000"],
    ["padding", "2px 4px"], ["font-size", "20px"], ["text-align", "center"],
  ]);
  assert.equal(styleOf("background-image:url(x)").size, 0);
  assert.equal(styleOf("color:red;/* x */background-color:blue").get("background-color"), "blue");
});

test("a background with no text colour gets readable text in either theme", () => {
  assert.equal(contrastOn("#eeeeee"), "#000000");
  assert.equal(contrastOn("#336699"), "#ffffff");
  assert.equal(contrastOn("white"), "#000000");
  assert.equal(contrastOn("nosuchcolour"), null);
  assert.match(info('<table><tr bgcolor="#eeeeee"><td>x</td></tr></table>'), /<tr style="background-color:#eeeeee;color:#000000">/);
  // The author's own text colour stays.
  assert.match(info('<td style="background-color:#eeeeee; color:#ff0000">x</td>'), /style="background-color:#eeeeee;color:#ff0000"/);
});

test("links go only to the web, a mail address, a file or the same page", () => {
  assert.ok(linkOk("https://example.org/a") && linkOk("#top") && linkOk("mailto:a@b.c") && linkOk("file:doc.pdf"));
  assert.ok(!linkOk("javascript:alert(1)") && !linkOk("java\tscript:alert(1)") && !linkOk("data:text/html,x") && !linkOk("vbscript:x"));
  const html = info('<a href="javascript:alert(1)">bad</a> <a href="https://example.org">ok</a>');
  assert.doesNotMatch(html, /javascript/);
  assert.match(html, /<a href="https:\/\/example.org" rel="noopener noreferrer">ok<\/a>/);
});

test("an image inside a table cell follows the image rules", () => {
  const html = info('<table><tr><td><img src="file:info/x.png" width="80"></td><td><img src="https://example.org/y.png"></td></tr></table>');
  assert.match(html, /<img data-info-src="file:info\/x.png" alt="" width="80">/);
  assert.match(html, /info-held/); // the remote one waits for "Load images"
  assert.doesNotMatch(html, / src="https/);
  assert.deepEqual(remoteMedia('<table><tr><td><img src="https://example.org/y.png"></td></tr></table>'), ["https://example.org/y.png"]);
});

test("text between tags is escaped, entities stay", () => {
  const html = info("<table><tr><td>a &amp; b &copy; 1 < 2 and <b>x</b></td></tr></table>");
  assert.match(html, /a &amp; b &copy; 1 &lt; 2 and <b>x<\/b>/);
});

test("Markdown inside an HTML block is left as written, as NetLogo does", () => {
  assert.match(info("<table><tr><td>**not bold**</td></tr></table>"), /\*\*not bold\*\*/);
});

test("notes and the phone's text still show HTML as text", () => {
  const html = render("<table><tr><td>x</td></tr></table>\n\n<script>alert(1)</script>");
  assert.doesNotMatch(html, /<table|<script/);
});

test("Markdown tables still work", () => {
  assert.match(info("| a | b |\n|---|---|\n| 1 | 2 |"), /<table>[\s\S]*<th>a<\/th>/);
});

import { infoHtmlHints } from "../src/info/html";

test("hints: a table with no colors, details, style and Markdown in HTML", () => {
  const bare = infoHtmlHints("<table><tr><td>a</td></tr></table>");
  assert.equal(bare.length, 1);
  assert.match(bare[0], /dark theme/);
  assert.equal(infoHtmlHints("<details><summary>s</summary>x</details>").length, 1);
  assert.match(infoHtmlHints("<style>td{}</style>")[0], /<style>/);
  assert.match(infoHtmlHints("<table><tr><td>**bold**</td></tr></table>").join(" "), /Markdown inside an HTML block/);
});

test("hints: none for a table with colors on the row and the text, or for code that shows tags", () => {
  const good = '<table border="1">\n<tr bgcolor="#336699"><th><font color="#ffffff">H</font></th></tr>\n<tr bgcolor="#eeeeee"><td><font color="#000000">c</font></td></tr>\n</table>';
  assert.deepEqual(infoHtmlHints(good), []);
  assert.deepEqual(infoHtmlHints('<table bgcolor="#eee" style="color:#000"><tr><td>x</td></tr></table>'), []);
  assert.deepEqual(infoHtmlHints("Write `<table>` and `<details>` like this:\n\n```html\n<table><tr><td>x</td></tr></table>\n```\n"), []);
  assert.deepEqual(infoHtmlHints("Plain **Markdown** and | a | b | tables"), []);
});
