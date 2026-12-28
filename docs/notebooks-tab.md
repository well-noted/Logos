# The Notebooks tab and New notebook

A model's notebooks are Jupyter notebooks (`.ipynb`) kept with it. Logos shows them beside the
model's other tabs and can make a new one for the open model.

## The tab

* The **Notebooks** tab appears beside Interface, Info, Code, Flowchart, and 3D view when the
  model's folder, or a folder under it two levels down (`analysis/` is the usual place), holds at
  least one `.ipynb` file. A model without notebooks has no such tab.
* It lists each notebook with its name, the first line of its first text (markdown) cell, its
  folder, size, and when it was last changed. Click one to open it in its own tab, where it can be
  edited and run with a Python kernel, as any notebook in Logos.
* The list is read when the model opens, when you come back to the tab and when the window is
  used again, so a notebook made or removed outside Logos shows up without reopening the model.
* Folders named `.ipynb_checkpoints`, `node_modules`, `target`, `__pycache__`, and `.git` are not
  searched. At most 200 notebooks are listed.

## Making a notebook

**File > New notebook…** (also in the command palette, Ctrl+Shift+P, as "New notebook…", and as a
button on the Notebooks tab) asks for a name, offering `<model> analysis`. It makes an empty
Python notebook beside the model, in the `analysis/` folder when the model has one, and opens it.

* A name that is already taken (capitals do not matter) is refused and you are asked again; an
  existing notebook is never replaced.
* A name cannot hold `< > : " / \ | ? *`, cannot be empty and cannot end with a dot. `.ipynb` is
  added when you leave it off.
* When the folder cannot be written to, the message says so and the name is kept for another try.
