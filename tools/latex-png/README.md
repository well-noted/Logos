# latex-png

Turns LaTeX into the picture and the Markdown line for a model's Info tab, so one Info text
works in both apps: NetLogo 7.0.4 shows the PNG, and Logos sees the alt text start with
`latex:` and typesets the LaTeX in place, offline, falling back to the PNG when it can't.

```
![latex: S(f) \propto 1/f^{\alpha}](file:info/eq-pink-1.png)
```

## Use

```
cd tools/latex-png
npm install
node latex-png.mjs "S(f) \propto 1/f^{\alpha}" --model path/to/model-folder --name eq-pink-1
node latex-png.mjs --file equations.txt --model path/to/model-folder
```

It writes `<model>/info/<name>.png` and prints the line to paste into the Info text. A
`--file` has one equation per line as `name: latex` (blank lines and `#` lines are skipped).
`node latex-png.mjs --help` lists the options.

- **Background:** white by default, black ink, so it reads in NetLogo's light, dark and classic
  themes (NetLogo draws a picture as it is; a transparent one would show black on dark).
  `--transparent` or `--background <css>` change it, and `--color <css>` the ink.
- **Size:** `--size` is the em size in pixels (default 22, about a line of NetLogo's Info
  text). NetLogo shows a picture at its own pixel size, so this is also the size on screen.
- **Sharper:** `--scale 2` doubles the pixels and prints an `<img ... width=...>` line with
  the natural width (the alt text still starts with `latex:`; Logos reads it either way).
- **Display style:** `--display` for a fraction or sum with full-size limits.
- Errors: LaTeX MathJax can't typeset (a missing brace, an unknown command) is an error with
  no picture written; fix the LaTeX.

## Parts and licenses

MathJax 3.2.2 (Apache-2.0) typesets the LaTeX to SVG with the glyphs as paths, so nothing
needs a font; @napi-rs/canvas 0.1.84 (MIT) draws the SVG into the PNG. Their license texts are
in `node_modules/` after `npm install`; this folder's code is MIT, like the rest of Logos's
tools. `npm test` runs the tests.
