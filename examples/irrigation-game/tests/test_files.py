"""Files that must not drift or must not say certain things. No NetLogo needed."""
import pathlib
import unittest

root = pathlib.Path(__file__).resolve().parent.parent
repo = root.parent.parent
bridge = repo / "crates" / "logos-llm" / "bridge"


class Copies(unittest.TestCase):
    def test_the_bridge_files_are_byte_identical_to_the_crates(self):
        # NetLogo finds a model's includes beside it, so the bridge is copied here; the copies must not drift
        for name in ("logos-llm.nls", "logos_llm.py"):
            original = (bridge / name).read_bytes()
            self.assertEqual((root / name).read_bytes(), original, f"{name} beside the model differs from crates/logos-llm/bridge")
            self.assertEqual((root / "src" / name).read_bytes(), original, f"src/{name} differs from crates/logos-llm/bridge")

    def test_the_library_copies_beside_the_model_are_the_sources(self):
        for name in ("behavior.nls", "logos-llm.toml"):
            self.assertEqual((root / name).read_bytes(), (root / "src" / name).read_bytes(), name)


class Info(unittest.TestCase):
    def info(self):
        text = (root / "irrigation-game.nlogox").read_text(encoding="utf-8")
        i = text.index("<info><![CDATA[") + len("<info><![CDATA[")
        return text[i:text.index("]]></info>")]

    def test_the_info_tab_is_the_source_text(self):
        self.assertEqual(self.info().replace("\r\n", "\n"), (root / "src" / "info-body.md").read_text(encoding="utf-8").replace("\r\n", "\n"))

    def test_the_info_cites_the_papers_and_says_how_rules_were_settled(self):
        info = self.info()
        for needle in ("Janssen, M. A., and Baggio, J. A. (2017)", "Anderies", "CoMSES", "HOW EACH RULE WAS SETTLED", "probed"):
            self.assertIn(needle, info)

    def test_the_numbers_the_info_quotes_are_in_the_comparison_table(self):
        table = (root / "compare" / "results.md").read_text(encoding="utf-8")
        info = self.info()
        rows = {line.split("|")[1].strip() + "/" + line.split("|")[2].strip(): line for line in table.splitlines() if line.startswith("| ") and "cells" in line}
        # (row, what the table row must contain, what the Info must say)
        for key, in_table, in_info in [
            ("cc/full", "11.18", "11.2"), ("cc/full", "17 above 3", "17 of 130"),
            ("cc/limited", "106 above 3", "106 cells"), ("sv/full", "49 above 3", "49 of 130"), ("sv/limited", "101 above 3", "101 of 130"),
            ("mixed/limited", "3.80", "3.80"), ("mixed/full", "2.08", "2.08"),
        ]:
            self.assertIn(in_table, rows[key], key)
            self.assertIn(in_info, info, f"the Info does not quote {in_info!r} for {key}")

if __name__ == "__main__":
    unittest.main()
