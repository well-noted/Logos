# Test data from NetLogo 7.0.4

What NetLogo 7.0.4 gave when asked, kept so the native bridge's tests run without NetLogo.

- `netlogo-colors.json`: the RGB `extract-rgb` reports for every color number in steps of
  0.1, and a few between them (`tests/colors.rs`). The bridge's palette,
  `src/palette.bin`, is made from it.
- `views/`: NetLogo's pictures of its view (`export-view`, through the Logos bridge) for ten
  of the conformance models after setup and a few iterations at seed 42, and for small test
  models written for `tests/view.rs` (drawing, links, the perspective), which says how to make
  them again.
- `perspective.json` and `nw_ties.json`: NetLogo's answers for `tests/perspective.rs` and
  `tests/nw_ties.rs`, from models written for those tests.

## Licence

**Not legal advice.**

The pictures in `views/` of the ten conformance models are derived from Models Library models,
licensed under Creative Commons Attribution-NonCommercial-ShareAlike 3.0 and copyright Uri
Wilensky (`corpus/conformance-models/README.md`), so they are offered under the same licence
and terms as the reference recordings' README gives. The repository's MIT or Apache-2.0 licence
does not cover them. The other pictures, the colors and the answers come from code written
for these tests.
