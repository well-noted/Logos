# The Alaska edge files: source, license and citation

**These three files are not this project's work.** They are the multiplex networks of

> Baggio, J. A., BurnSilver, S. B., Arenas, A., Magdanz, J. S., Kofinas, G. P., and De Domenico,
> M. (2016). Multiplex social ecological network analysis reveals how social changes affect
> community robustness more than resource depletion. *Proceedings of the National Academy of
> Sciences* 113(48): 13708-13713. doi:10.1073/pnas.1604401113

which the authors publish at <https://github.com/manlius/Alaska> under the **GNU General Public
License, version 3**. If you use them, cite that article (the authors ask for it; their own README,
unchanged, is `README-from-the-authors.md`; its SHA-256 is `196bfed8656c65a725b48cd1182863f53dea18a4a63d05f5c9b68bd29a8ee80a`, and the LICENSE's is `589ed823e9a84c56feb95ac58e7cf384626b9cbf4fda2a907bc36e103de1bad2`).

| File | Community | Taken from |
| :--- | :--- | :--- |
| `Wainwright.edges` | Wainwright (36 layers, 218 nodes) | `Networks/Wainwright.edges` |
| `Kaktovi.edges` | Kaktovik (37 layers, 164 nodes); the authors' file name is spelled without the last letter | `Networks/Kaktovi.edges` |
| `Venetie.edges` | Venetie (43 layers, 206 nodes) | `Networks/Venetie.edges` |
| `LICENSE` | The GNU GPL v3 text | `LICENSE` |

Commit `6f3803f855c8d7565076e224c33c69a6fd812067` of that repository. The files are byte for byte
the authors', unmodified; their SHA-256 sums are recorded in `crates/multiplex/src/alaska.rs`,
and the replication's loader refuses a file with any other sum.

## How this sits beside the rest of the repository

This folder is an **aggregate** (GPL v3, section 5): data files shipped on the same medium as an
independent program, which does not make that program a work based on them. The model outside this
folder is Thomas Tuoti's, under the GPL v3 or later (see `LICENSE.md` in the model's folder), and **holds
none of the networks' rows** (a few counts about them, such as how many rows a file has, are
in the tests, as facts about the data, not data): the model's code reads these files when it runs, and its layer keys
(which number is which species and relation) are the project's own work, worked out from the
article's supporting information (`corpus/multiplex/alaska/`). The GPL covers these files and any
copy or modification of them; it does not reach the model's code. If you redistribute this folder,
keep this notice, the authors' README and the LICENSE with the files.

The households are real people's, which the authors anonymized; the files give them numbers only.
