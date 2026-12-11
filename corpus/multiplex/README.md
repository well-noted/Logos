# Multiplex test network and recorded curves

Test data for `crates/multiplex` (the `multiplex` extension).

| Path | What it is |
| :--- | :--- |
| `seeded.edges` | A random multiplex made from a seed (`multiplex::synthetic::seeded(30, 3, 4, 40, 2016)`): 30 nodes, 12 layers, 40 directed links a layer with weights from 1 to 20. An extended edge list, one link per line: `nodeFrom layerFrom nodeTo layerTo weight`. |
| `seeded.layers` | Its layer key, one layer per line: `number name directed attribute=value ...`. The layers are 3 resources by 4 relations; the first relation's layers have the role `produce`, the others `redistribute`. |
| `recorded.txt` | Robustness curves on that network: random and targeted removal of nodes, some of the nodes, relations and resources, under the three cascades and the three activity directions. |
| `alaska/` | What the replication of Baggio et al. (2016) needs beside the networks: the layer keys, the curves of the article's Fig. 3 and the bars of the supporting information's Figs. 15 to 17. Its own README says how they were made. |

In `recorded.txt` a line `case name cascade activity unit targeting runs seed` starts each
curve. The lines after it are its steps: the fraction removed, the mean relative
interconnectedness and its standard deviation, each as the 16 hexadecimal digits of the number's
bits, with the same numbers in decimal after `#`. A random case seeds NetLogo's generator
(MT19937) with its seed and shuffles the units once per run, as NetLogo's `shuffle` does. Every
implementation of the extension is to give these bits.

The files are written by the crate
(`cargo run -p multiplex --example make_cases -- corpus/multiplex`), and
`crates/multiplex/tests/corpus.rs` fails if they are not what it writes. So a change in a
measure, a cascade, a ranking or the order of draws shows as a difference here; if the change is
meant, write the files again and say why in the commit.

The closed-form test networks are not files: `multiplex::synthetic` builds them, and
`crates/multiplex/tests/closed_form.rs` checks their answers.

The network and the curves are the Logos project's own, under the repository's license. The
Alaska networks of Baggio et al. (2016) are not here: they are under the GPL, and the
replication reads them from a folder outside the repository.
