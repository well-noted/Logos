# Monitors that wrap

A monitor whose report is a sentence normally shows one line, cut off at the widget's width. A model's author can ask for the whole sentence to show on several lines, as many as the monitor's height allows, with one comment line in the code:

```
; @widget-wrap "<the monitor's display name>"
```

NetLogo 7.0.4 treats the line as a comment, so nothing wraps there and the model opens and runs unchanged. This page describes the line so that any NetLogo-compatible tool can read it the same way.

## Naming the monitor

* A monitor has no variable, so it is named by its **display name**, compared without regard to case. Every monitor with that name wraps.
* A monitor with no display name is named by its source text, which is what NetLogo shows when there is no display name.
* The name is one word of the line: put it in quotes when it has spaces. A quote mark inside a name is written as an apostrophe.
* `@widget-wrapper` and a tag in the middle of a comment are not wrap lines.
* A line that names no monitor in the model is kept as it is, and the Interface tab says so: `Wrap text, line 10: no monitor is named "Story".`

## What happens

* The text breaks at word boundaries (inside a word only when the word is wider than the monitor).
* It uses as many lines as the monitor's stored height allows: as many as it needs, no more than fit, at least one.
* If text remains, the last line ends with an ellipsis, and the whole text is in the monitor's tip.
* The widget's height is never changed for you.
* Wrapping changes only how the text is laid out. It is no change to Apply and no part of the model's stamp, so editing a wrap line never makes a kept run or a recording out of date.
