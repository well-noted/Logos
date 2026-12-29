# Citations in the Info tab

A model's Info can cite sources by key and carry its reference list with it. The entries are imported from files a reference manager exports (BibTeX, RIS, or CSL-JSON: Zotero, Mendeley, EndNote, and Paperpile all write at least one of them). Nothing is fetched and no manager is connected.

## Using it

1. In the Info tab press **Import references** and pick a `.bib`, `.ris` or `.json` file. A message says how many entries were added, updated, or skipped; what was skipped, and why, stays listed under the toolbar.
2. Cite in the Info text with the visible author-year and a comment after it:
   `(Madsen et al. 2026) <!--cite: madsen2026-->`. Several keys: `<!--cite: a, b-->`.
3. In Logos the comment is a small **ref** button (hover for the reference; Enter, Space, or a click opens it; Escape closes it). In NetLogo 7.0.4 the comment is not drawn, so the page reads `(Madsen et al. 2026)`.
4. The list is a `## REFERENCES` section at the end of the Info between `<!--references:begin-->` and `<!--references:end-->`. To put it elsewhere, put those two lines where you want it before importing. Importing again replaces entries with the same key and adds the new ones; the list stays sorted by first author and year. Each line ends with a hidden comment holding the record, so edit the visible text freely but do not delete the comment.
5. The toolbar warns, and never blocks, when a cited key has no entry, when an entry is never cited, or when a line of the list cannot be read.

BibTeX: `@article`, `@book`, `@inproceedings`, `@misc`, `@software` and the other standard kinds; braces and quotes, `#` joins, `and` author lists, `and others`, LaTeX accents. `@string` definitions are ignored (a field that uses a macro keeps its name as text) and said so. An entry that is cut off, has no key or title, or repeats an earlier key is skipped with its line number; the rest still import.
