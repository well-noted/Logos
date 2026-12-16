"""Tests of the Alaska model's generated file (stage AK0): the layer breeds and the keys as
reporters (src/alaska-layers.nls), which tools/make_alaska_layers.py writes from the three layer
keys in corpus/multiplex/alaska. Standard library only; no NetLogo, no edge files. The importer is
run by crates/logos-engine-native/tests/alaska_model.rs and, in NetLogo, by
crates/logos-capabilities/tests/alaska_netlogo.rs.

    python -m unittest discover -s examples/alaska-mixed-economies/tests -v
"""
import importlib.util
import pathlib
import tempfile
import unittest

root = pathlib.Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("make_alaska_layers", root / "tools" / "make_alaska_layers.py")
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)


class AlaskaLayers(unittest.TestCase):
    def keys(self):
        return {c: tool.read_key(tool.KEYS / key) for c, key, _ in tool.COMMUNITIES}

    def test_the_file_is_what_the_tool_writes(self):
        self.assertEqual(tool.LAYERS.read_text(encoding="utf-8"), tool.layers_text(self.keys()))

    def test_the_communities_have_the_layers_of_their_keys(self):
        counts = {c: len(layers) for c, layers in self.keys().items()}
        self.assertEqual(counts, {"Wainwright": 36, "Kaktovik": 37, "Venetie": 43})

    def test_one_breed_for_each_name_of_any_key(self):
        keys = self.keys()
        names = {name for layers in keys.values() for _, name, _ in layers}
        text = tool.LAYERS.read_text(encoding="utf-8")
        self.assertEqual(text.count("directed-link-breed ["), len(names))
        for name in names:
            self.assertIn(f"directed-link-breed [ {name} {name}-link ]", text)
            self.assertIn(f"create-{name}-link-to to-node", text)
            self.assertIn(f"out-{name}-link-to to-node", text)

    def test_a_name_that_clashes_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            path = pathlib.Path(folder) / "bad.layers"
            for bad in ("links", "weight", "Beluga", "9-lives"):
                path.write_text(f"1 {bad} directed resource=x\n", encoding="utf-8")
                with self.assertRaises(SystemExit, msg=bad):
                    tool.read_key(path)
            path.write_text("1 beluga undirected resource=x\n", encoding="utf-8")
            with self.assertRaises(SystemExit):
                tool.read_key(path)

    def test_the_file_holds_no_edge_data(self):
        # The model reads the GPL edge files at run time; no row of them is code.
        text = tool.LAYERS.read_text(encoding="utf-8")
        for line in text.splitlines():
            if line.startswith(";"):
                continue
            self.assertNotRegex(line, r"^\s*\d+ \d+ \d+ \d+ [\d.]+\s*$")


class Reference(unittest.TestCase):
    def test_the_csv_is_what_fig3_gives(self):
        spec = importlib.util.spec_from_file_location("make_reference_csv", root / "tools" / "make_reference_csv.py")
        tool_csv = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(tool_csv)
        self.assertEqual(tool_csv.OUT.read_text(encoding="utf-8"), tool_csv.csv_text())
        rows = tool_csv.OUT.read_text(encoding="utf-8").splitlines()[1:]
        self.assertEqual(len(rows), 592)
        self.assertEqual(len({tuple(r.split(",")[:3]) for r in rows}), 27)
        for r in rows:
            self.assertEqual(len(r.split(",")), 6, r)


class Info(unittest.TestCase):
    def test_the_info_opens_with_the_communities_and_the_land_acknowledgement_verbatim(self):
        spec = importlib.util.spec_from_file_location("build_model", root / "tools" / "build_model.py")
        build = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(build)
        info = build.info_text()
        ack = (root / "src" / "land-acknowledgement.txt").read_text(encoding="utf-8")
        self.assertTrue(info.startswith("## The communities behind these networks"))
        # The block between two rules, in markdown, with the author's words (the nations' names are links).
        self.assertIn("---\n\n### Land acknowledgement\n\n", info)
        words = lambda s: " ".join(s.replace(" -" + chr(10) * 2 + "- ", " -- ").replace('"', "").split())
        self.assertEqual(words(build.land_acknowledgement_words(info)), words(ack))
        self.assertNotIn("```text", info)
        # The author's words, character for character, as the other showcase Info tabs carry them.
        other = root.parent / "sedav-vaaki-world" / "src" / "land-acknowledgement.txt"
        if other.is_file():
            norm = lambda s: " ".join(s.replace(" -" + chr(10) * 2 + "- ", " -- ").replace('"', "").split())
            self.assertEqual(norm(ack), norm(other.read_text(encoding="utf-8")))
        self.assertLess(info.index("The communities behind"), info.index("Land acknowledgement"))
        self.assertLess(info.index("Land acknowledgement"), info.index("## What is it?"))


class Model(unittest.TestCase):
    def test_the_model_is_what_src_gives(self):
        spec = importlib.util.spec_from_file_location("build_model", root / "tools" / "build_model.py")
        build = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(build)
        self.assertEqual(build.OUT.read_text(encoding="utf-8"), build.model_text())


if __name__ == "__main__":
    unittest.main()
