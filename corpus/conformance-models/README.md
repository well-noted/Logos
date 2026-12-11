# Conformance models

Copies of the NetLogo 7.0.4 Models Library files that `corpus/conformance.toml` lists, so the
native engine's conformance tests (`crates/logos-engine-native/tests/conformance.rs`) run without
NetLogo installed. The folders below this one follow the Models Library's own, without its
`models/` part. Nothing here was changed: the test `committed_models_are_the_recorded_files`
checks each file against the SHA-256 hash in its recording
(`conformance/<id>.json`), which is the hash of the file in NetLogo 7.0.4's
install. `sugar-map.txt` is the data file Sugarscape 3 reads from its folder.

## License

Each model is copyright Uri Wilensky and licensed under Creative Commons
Attribution-NonCommercial-ShareAlike 3.0 (CC BY-NC-SA 3.0), as its Info tab says. Use these
files under those terms: give credit, don't use them commercially, and share changes under the
same license. The license of the rest of this repository (MIT or Apache-2.0) does not cover
this folder. AA4-Combined, in `corpus/own/`, is under the same license. A commercial user
leaves this folder out (see the License section of `corpus/README.md`); nothing in Logos's
programs reads it. The recordings made from them are published as a release archive.

To get the originals, install NetLogo 7.0.4 (https://ccl.northwestern.edu/netlogo/) or see
the Models Library at https://ccl.northwestern.edu/netlogo/models/.
