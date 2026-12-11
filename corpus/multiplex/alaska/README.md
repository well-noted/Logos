# The Alaska networks of Baggio et al. (2016): keys and published values

What the replication of Baggio, BurnSilver, Arenas, Magdanz, Kofinas and De Domenico (2016),
"Multiplex social ecological network analysis reveals how social changes affect community
robustness more than resource depletion", PNAS 113(48): 13708-13713, needs beside the networks
themselves. `crates/multiplex/src/alaska.rs` reads these files, and
`crates/multiplex/tests/alaska.rs` is the replication.

**The networks are not here; they are in the Alaska example.** They are published under the GNU GPL v3
at `github.com/manlius/Alaska` (three files, 1.9 MB) and the repository ships them, byte for byte, in a
folder of their own, the example model's data folder, with the authors' LICENSE and README
and a `NOTICE.md` (the file names, commit, citation, and how the folder sits beside the MIT code as an
aggregate). Nothing of them is in a code file. The tests read the folder `LOGOS_ALASKA_DATA` names
when it is set and that folder otherwise. From commit `6f3803f855c8d7565076e224c33c69a6fd812067`:

```
base=https://raw.githubusercontent.com/manlius/Alaska/6f3803f855c8d7565076e224c33c69a6fd812067
for f in Wainwright Kaktovi Venetie; do curl -sSfLO "$base/Networks/$f.edges"; done
curl -sSfLO "$base/LICENSE"
```

The loader checks each file's SHA-256 (they are in `alaska.rs`) and refuses anything else.

| Path | What it is |
| :--- | :--- |
| `Wainwright.layers`, `Kaktovik.layers`, `Venetie.layers` | The layer keys: what each layer number of the edge files is. The data repository gives none, so these were worked out (below). One layer per line: `number name directed attribute=value ...`, with the species (`resource`), its `category`, the social `relation`, the weights' `unit` and the layer's `label` in the supporting information's bar chart. |
| `fig3.txt` | The 27 curves of the article's Fig. 3 as numbers. The article's PDF holds the figure as line drawing, so the vertices of each curve can be read from it exactly; they are given here as fraction removed and relative interconnectedness, to four decimals. |
| `si-figs-15-17.txt` | The bars of the supporting information's Figs. 15 to 17 (the percent of each layer's flow lost with the most productive households), read from the charts to about 1.5 points. |
| `replication.nls` | The replication in NetLogo code, for a model with the `multiplex` extension: it imports a community's file, sets the article's rules, and reports the curves of Fig. 3. The model that includes it declares one link breed per layer, from the key. `crates/logos-engine-native/tests/multiplex.rs` runs it on the native engine and holds its numbers to the crate's, bit for bit. |

## How the layer keys were found

1. The supporting information's bar charts name every layer of a community as a species and a
   relation (36, 37 and 43 names), and its correlation figures give the same sets as codes.
2. Sorted alphabetically without regard to case, with the feast layer under the name the
   supporting information's Table 3 uses for it (small feast), the names fall on the layer
   numbers 1 to L.
3. Checks that this is the key, each a test:
   - the layers whose weights are not whole numbers are exactly the contribution, cash and
     equipment layers, in all three files (9, 9 and 12 layers);
   - with one rule for "the most productive households", all 116 bars come out within half a
     point of the charts;
   - the species and relation groups, ranked by the number of nodes taking part, give the
     orders of the supporting information's Table 3 and the targeted curves of Fig. 3 to four
     decimals.

Two things in the keys come from Fig. 3 and not from the labels. The bowhead crew-share layer
counts as a cooperative relation (with it apart there would be ten relations in Wainwright and
Kaktovik, and Fig. 3 has nine steps). And the second layer of Wainwright and of Venetie, which
their bar charts label as beluga cooperative hunting, is beluga sharing, as the correlation
figures have it and as the relation curves need.

`role` is this project's own addition for the `"flow"` cascade (which layers produce a
resource, which pass it on, which are left alone); the publications say nothing of it.

These files are the Logos project's own, under the repository's license: they hold names and
numbers taken from the article and its supporting information, and nothing of the networks.
