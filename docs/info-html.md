# HTML in a model's Info tab

A model's Info text is Markdown, and it may also hold HTML. This page says which HTML shows in
NetLogo 7.0.4 and in Logos, so that one Info text reads the same in both, and how to write
tables, which NetLogo's Markdown has none of.

## What NetLogo 7.0.4 does

NetLogo's Info tab turns Markdown into HTML (no tables extension, so a `| a | b |` table shows as
plain text) and draws the result in a Swing HTML pane: HTML 3.2 with a little CSS. Tested in the
real app, off screen, in the light, dark, and classic themes:

- **Drawn:** `table` with `tr`, `th`, `td`, `caption`, `thead`, `tbody`, `colgroup`, `border`,
  `cellpadding`, `cellspacing`, `width`, `align`, `valign`, `colspan`, `rowspan`, `bgcolor`,
  nested tables; `b i u s strike em strong sub sup small big tt kbd code`; `br`, `p`, `center`,
  `hr`, `blockquote`, `pre`, `h1`-`h6`, `ul`, `ol`, `li`; `font` (`color`, `size`, `face`); `a`;
  `div` and `span` with `style` for colors, background, border, padding, text-align, font size,
  weight, and family; `<img src="file:info/x.png">`; entities.
- **Not drawn:** `details` (the summary and the text just run together), `iframe`, event
  handlers, `script` (hidden), remote images (a broken-image icon), `border-collapse`. A `style`
  block's text shows as text.
- **Markdown inside an HTML block is not processed** (`**bold**` shows as typed), and a table
  indented four spaces is a code block.
- **Colors:** NetLogo's pane follows the system theme, but draws table text, `center`, `font`
  runs, and `blockquote` text black, so with no colors they are unreadable in the dark theme. A
  cell with its own background **and** its own text color reads in every theme.

## What Logos does

Logos filters the Info text's HTML tag by tag (`app/src/infohtml.ts`) and draws what NetLogo
draws, in the theme's own colors:

- Kept: the tags above, with the attributes above. Dropped: everything else, with its contents
  for `script`, `style`, `iframe`, `object`, `embed`, `svg`, `form`, and similar; comments; all
  event handlers, `class`, and `id`.
- `style` keeps color, background(-color), border, padding, margin, text-align, vertical-align,
  font-size, font-weight, font-style, font-family, text-decoration, width, height, white-space,
  border-collapse, and line-height, with plain values only: no `url(...)`, no `expression`, no
  negative lengths.
- A background (`bgcolor` or `background-color`) with no text color gets black or white text,
  whichever reads better, so it is readable in a light or a dark theme.
- Links go to the web, a mail address, a file (`file:`), or the same page; `javascript:` and
  `data:` links lose their address.
- `<img>` follows the rules of a Markdown image: `file:` paths beside the model, web images wait
  for "Load images" (`infoorigin.ts`). Only the Info tab draws HTML; notes, notebooks, and the phone
  still show it as text.
- A table with no `border` gets Logos's light rules and stripes; `border="1"` draws a grid; a row
  or cell with a color of its own keeps it.

## Copy-paste table template (reads well in NetLogo light, dark and classic, and in Logos)

```html
<table border="1" cellpadding="4" cellspacing="0">
<tr bgcolor="#336699"><th align="left"><font color="#ffffff">Program</font></th><th align="right"><font color="#ffffff">Year</font></th></tr>
<tr bgcolor="#eeeeee"><td><font color="#000000">Soil Conservation Service</font></td><td align="right"><font color="#000000">1935</font></td></tr>
<tr bgcolor="#dddddd"><td><font color="#000000">Shelterbelt Project</font></td><td align="right"><font color="#000000">1934</font></td></tr>
</table>
```

Where the author gives colors, Logos draws them as given, so the table looks the same in both
apps. Where none are given, Logos matches its own theme, and NetLogo draws black text on
whatever its theme is. Logos's Info tab says so above the text when a table cell lacks a
background and a text color, or when the text uses `<details>`, a `<style>` block, or Markdown
inside an HTML block.

**Do**

- Give every row a `bgcolor` and its text a `font color` (header: white on `#336699`; body:
  black on `#eeeeee` and `#dddddd`).
- Write `<b>`, `<i>`, `<code>`, and `<a href>` inside a cell.
- Put a picture in a cell as `<img src="file:info/x.png" width="120">`.
- Keep the table's lines together, with no blank line inside and no indent of four spaces.

**Don't**

- Don't use `<details>`, `<style>`, scripts, frames, or event handlers (NetLogo draws them
  wrongly or not at all; Logos drops them).
- Don't put Markdown (`**bold**`, backticks, `[links](...)`) inside an HTML block.
- Don't rely on `border-collapse`, classes, or a style that loads something (`url(...)`).
- Don't use a Markdown pipe table if NetLogo readers matter: it shows as plain text there.

Other Info rules: pictures are `![](file:info/x.png)` (a bare path fails in NetLogo 7.0.4);
NetLogo's paragraph spacing is tight, so a `<br>` or an empty line adds space.

## Equations (LaTeX)

NetLogo has no LaTeX, so an equation is a picture whose alt text carries the LaTeX. One Info
source then works in both apps:

```
![latex: S(f) \propto 1/f^{\alpha}](file:info/eq-pink-1.png)
```

- **NetLogo 7.0.4** shows the PNG (the `file:` prefix is required, as for any Info picture).
- **Logos** sees alt text that starts with `latex:` and typesets the LaTeX in place with KaTeX,
  offline, in the theme's text color. An equation alone in its paragraph is display style
  (centered, full size); one inside a sentence is inline. If KaTeX can't typeset it (an unknown
  command, a missing brace, a macro that never stops expanding), Logos shows the PNG instead.
- **Make the PNG with `tools/latex-png`** (`tools/latex-png/README.md`). It writes
  `info/<name>.png` into the model's folder and prints the line above: white background and black
  ink so it reads in all three NetLogo themes, 22 px em size, `--scale 2` for a sharper picture
  (then the line is an `<img>` tag with the natural width, and the alt text still starts with
  `latex:`). It uses MathJax, so LaTeX it can't typeset is an error before the model ships.
- **Alt text rules (why the backslashes double):** Markdown reads a backslash before punctuation as an
  escape, so a bare `\,` in alt text means a plain comma. The tool therefore writes a bracket,
  and a backslash that comes before punctuation, with one more backslash in front: `\,` is
  printed `\\,`, `\{` is `\\{`, `\_` is `\\_`, and a LaTeX line break `\\` is `\\\`.
  Logos undoes exactly that and typesets the LaTeX as it was; `\propto` and `\alpha`, a backslash
  before a letter, stay as they are. So paste the line as printed and don't "fix" the backslashes by
  hand. (An `<img>` tag's alt text is HTML, not Markdown, and holds the LaTeX as it is.)

## A video behind a picture

NetLogo's Info tab cannot play a video, and it ignores an image's title (at most a tooltip). So
write the still as an image and name the video in the title, beginning `video:`:

```
![Dust storm, 1936](file:info/still-8s.png "video:info/dust-storm-1936.mp4")
```

NetLogo shows the still. Logos plays the video in its place, with the still as the poster and the
alt text as the video's label. The path after `video:` is a file beside the model (`file:` may
follow the colon), read by the same rules as any Info picture: it can't leave the model's folder
and a file is at most 200 MB. If the video can't be read, Logos shows the still, as NetLogo does,
with no error. A title that doesn't begin `video:` stays an ordinary title, and a web address
after `video:` is not followed. The video goes wherever the model does: Save As copies it, and the
web-page export carries it.

## Jump links

A jump link takes the reader somewhere in Logos and draws nothing at all in NetLogo, so one Info
text works in both. It is an HTML comment, which NetLogo 7.0.4's Info tab leaves out (tested,
standalone and inside a line of text):

```
<!--jump: See the setup code | code:setup-->
```

The label comes first, then `|`, then the target. In Logos the comment is a link with the label
as its text; the label can't hold a `|` or a `>`.

| Target | Goes to |
| --- | --- |
| `#a heading` | the heading with that text in this Info; the id rule is below |
| `tab:code` | a tab of the model: `interface`, `info`, `code`, `flowchart`, or `landscape` |
| `code:name` (or `procedure:name`) | that procedure, variable or breed in the Code tab |

A target that names nothing is drawn dimmed and struck through, and does nothing. Put a jump
on a line of its own, or inside a sentence; either way NetLogo shows only the text around it,
so write the sentence to read well without the link (`Press setup. <!--jump: Read the setup code | code:setup-->`).
Notes and the phone's Info show the comment as text.

**Scrolling.** A jump to a heading scrolls the Info text pane and nothing else (the tab strip and
the rest of the window stay put). `#top` jumps to the top of the text when no heading is called
"top", and a jump to the first thing in the text shows the padding above it too.

**Contents.** Three or more jump comments in a row, each on a line of its own with nothing but
white space (blank lines included) between them, are the Info's table of contents, wherever they
stand in the text (a research model's often follows its first picture). Logos takes the first such
run out of the text and draws it as a navigation list, one link a line, at the top of the text; on
a wide Info pane (1000 px or more) it is a sticky column in the right margin beside the text, as
a Tufte margin note, and the link of the section on show is marked. The comments stay in the
Info text as written, so NetLogo, which draws no comments, shows the text without them. A jump
inside a sentence, a run of one or two, a run inside a code fence, and any run after the first
stay ordinary links where they are. To make a shorter list (one or two entries) the contents,
put a line `<!--toc-->` just before it; that line draws nothing, here or in NetLogo.

**Heading ids.** Every Info heading gets a stable id from its text, and a jump's `#target` is
written as the heading's text or as that id without its `info-` prefix. The rule: lower-case the
text, drop any HTML tags, turn each run of characters that aren't letters or digits (any
language) into one hyphen, trim hyphens from both ends, and put `info-` in front; a heading with
nothing left is `info-section`. A second heading with the same id gets `-2`, a third `-3`, in
order. So `## Setup & go` has the id `info-setup-go`, and `<!--jump: Setup | #Setup & go-->` and
`<!--jump: Setup | #setup-go-->` both reach it; to reach the second `## Setup`, write `#setup-2`.
Rewording a heading changes its id, and a jump to the old one then shows dimmed.
