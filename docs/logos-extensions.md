# Extensions

Logos has two kinds of extension, both under **Tools > Extensions...**.

## NetLogo extensions

The **NetLogo extensions** tab lists the extensions in NetLogo's own list for NetLogo 7.0, the
list NetLogo's Extensions Manager shows (`libraries.conf` on the `7.0` branch of
[NetLogo-Libraries](https://github.com/NetLogo/NetLogo-Libraries)). Logos keeps a copy of the
list in its app data folder and reads it again when asked.

For each extension the tab shows where it is installed:
- **comes with NetLogo**: in `extensions/.bundled` in the NetLogo folder;
- **in NetLogo's folder**: in `extensions` in the NetLogo folder;
- **in your NetLogo folder**: where NetLogo's Extensions Manager installs, with the version it
  recorded;
- **in the model's folder**: a folder with the extension's name next to the model.

The extensions the open model's code declares come first, with the ones that are missing marked.

**Install** downloads the extension's zip from NetLogo-Libraries and unpacks it into one of two
places:
- **Your NetLogo folder**, as NetLogo's Extensions Manager does: `%APPDATA%\NetLogo\7.0\extensions`
  on Windows, `~/Library/Application Support/NetLogo/7.0/extensions` on macOS and
  `~/.netlogo/7.0/extensions` on Linux. The version goes in `installed-libraries.conf` next to
  that folder, so NetLogo's Extensions Manager shows it as installed. Every model can use it.
- **The model's folder**, as `<model folder>/<extension>/`. NetLogo looks there first, so only this
  model uses that copy, and the project carries it (for example in Git).

**Remove** deletes a copy in either place. Copies that come with NetLogo or are in NetLogo's own
folder are left alone. After installing, apply the code (Ctrl+Shift+Enter) so the open model
loads the extension.

## Logos extensions (`logos-ext.toml`)

A Logos extension is a folder with a `logos-ext.toml` file. It can add:
- analysis templates, which appear in the analysis picker of notebooks and experiments in a
  group of their own;
- NetLogo code snippets, which the command palette inserts at the cursor in the Code tab;
- commands in the command palette, which open a web page or a file in the extension's folder,
  insert a snippet, or open the analysis picker on a template.

Extensions are declarative: they add text and links, and loading one runs no program. The
analysis code runs only when the user runs the notebook cell it was inserted into.

Extensions are kept in the `extensions` folder of Logos's configuration folder
(`LOGOS_CONFIG_DIR` if set). **Add extension...** copies a folder there under the extension's id.
Each extension can be turned off, which keeps it installed but removes what it adds; the ids of
the extensions turned off are kept in the settings as `disabledIdeExtensions`.

### Example

```toml
[extension]
id = "lab-tools"            # lower-case letters, digits, - and _
name = "Lab tools"
version = "1.0"             # optional
author = "Example lab"      # optional
description = "A variance analysis, a snippet and four commands."   # optional

[[template]]
id = "variance"
title = "Variance across runs"
discipline = "Lab tools"    # the group in the picker; the extension's name if left out
purpose = "The variance of a metric across runs at each step."
slots = [
  { name = "metric", label = "Metric", kind = "metric" },
  { name = "group", label = "Group by", kind = "parameter", required = false },
]
python = '''
import pandas as pd
import matplotlib.pyplot as plt
if df is None:
    df = pd.DataFrame(rows)
col = {{metric}}
v = df.groupby("[step]")[col].var()
fig, ax = plt.subplots(figsize=(7, 4))
ax.plot(v.index, v.values)
ax.set_xlabel("step"); ax.set_ylabel(f"variance of {col}")
plt.show()
'''

[[snippet]]
id = "count-by-color"
title = "Count turtles by color"
code = "show map [c -> count turtles with [color = c]] base-colors"

[[command]]
id = "insert-count"
title = "Insert the color count"
snippet = "count-by-color"

[[command]]
id = "readme"
title = "Lab tools read-me"
file = "README.md"          # a path inside the extension's folder

[[command]]
id = "handbook"
title = "Lab handbook"
url = "https://example.org/handbook"

[[command]]
id = "variance"
title = "Variance across runs"
analysis = "variance"       # opens the picker of the notebook on show on this template
```

### Templates

| Key | Meaning |
| :--- | :--- |
| `id`, `title` | Required. The template's kind in notebooks is `ext.<extension id>.<template id>`. |
| `discipline` | The group in the picker; the extension's name if left out. |
| `purpose` | One or two sentences shown above the slots. |
| `slots` | What the user chooses: `name`, `label`, `kind` (`metric`, `parameter`, or `text`; `metric` if left out), `required` (true if left out), and `default`. |
| `metrics_list` | `true` if the code uses `{{metrics}}`. |
| `python`, `r` | The cell's code for each kernel; at least one is required. |

In the code, `{{name}}` is replaced by the value chosen for that slot, written as a Python or R
string, or `None` (`NULL` in R) when an optional slot is left empty. `{{metrics}}` is the list
of metrics chosen, or the experiment's metrics, and `{{variables}}` the experiment's swept
variables, both as a Python list or an R vector. Cells read the results from `df` (a pandas data
frame, or `None` before the data cell has run) and `rows`, as Logos's own templates do. A
placeholder that isn't a slot is reported as a problem.

### Commands

Each command has an `id`, a `title`, and exactly one of:
- `url`: a page that starts with `https://` or `http://`, opened in the browser;
- `file`: a file in the extension's folder, opened with the system's program for it;
- `snippet`: the id of one of the extension's snippets, inserted at the cursor;
- `analysis`: the id of one of the extension's templates; the command works when a notebook is
  on show.

Each snippet also gets a command of its own, "Insert snippet: ...".

### Problems

An extension with a problem is listed with it and adds nothing. Problems include an unknown key
(for example a misspelled one), an id that isn't valid or is used twice, a placeholder that
isn't a slot, a command with no action or more than one, a file outside the extension's folder,
and a second extension with the same id.
