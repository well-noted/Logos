"""The client against `logos serve` on a copy of AA4, without NetLogo.

The `logos` program is `LOGOS_BIN`, or the debug build in the repository's `target` folder.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import time
from collections.abc import Iterator
from pathlib import Path
from typing import Any, get_type_hints

import pytest

import logos_client
from logos_client import Client, Refused, connect

REPO = Path(__file__).resolve().parents[2]
MODEL = "AA4-Combined.nlogox"


def logos_bin() -> str:
    exe = "logos.exe" if os.name == "nt" else "logos"
    return os.environ.get("LOGOS_BIN", str(REPO / "target" / "debug" / exe))


class Serving:
    def __init__(self, folder: Path, config: Path, *args: str) -> None:
        self.folder = folder
        self.config = config
        env = dict(os.environ, LOGOS_CONFIG_DIR=str(config))
        self.process = subprocess.Popen(
            [logos_bin(), "serve", str(folder), "--no-netlogo", *args],
            env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        start = time.monotonic()
        while not logos_client.connections(config):
            assert time.monotonic() - start < 60, "no connection file"
            time.sleep(0.05)

    def connect(self, client: str = "pytest") -> Client:
        return connect(self.folder, client=client, config=self.config)

    def stop(self) -> None:
        self.process.kill()
        self.process.wait()


@pytest.fixture
def aa4(tmp_path: Path) -> Path:
    folder = tmp_path / "aa4"
    folder.mkdir()
    shutil.copy(REPO / "corpus" / "own" / "aa4-combined" / MODEL, folder / MODEL)
    return folder


@pytest.fixture
def serving(aa4: Path, tmp_path: Path) -> Iterator[Serving]:
    s = Serving(aa4, tmp_path / "config", "--allow", "edit")
    yield s
    s.stop()


def required_keys(td: Any) -> set[str]:
    return set(td.__required_keys__)


def test_reads_and_their_types(serving: Serving) -> None:
    with serving.connect() as logos:
        assert logos.welcome["host"] == "serve"
        opened = logos.project_open(".")
        assert opened["model"].endswith(MODEL)
        outline = logos.model_outline()
        assert any(e["name"] == "setup" for e in outline)
        # Each result has the keys its TypedDict requires.
        for entry in outline:
            assert required_keys(logos_client.OutlineEntry) <= entry.keys()
        assert required_keys(logos_client.Code) <= logos.model_code().keys()
        assert required_keys(logos_client.ProjectSummary) <= logos.project_info().keys()
        assert required_keys(logos_client.Diagnostics) <= logos.model_diagnostics().keys()
        for w in logos.model_widgets():
            assert required_keys(logos_client.Widget) <= w.keys()
        # The table the client was generated from is the one the server has.
        names = [c["name"] for c in logos.capabilities_list()]
        methods = [n.replace(".", "_") for n in names]
        assert all(callable(getattr(logos, m)) for m in methods)


def test_methods_match_the_capability_table(serving: Serving) -> None:
    with serving.connect() as logos:
        for cap in logos.capabilities_list():
            method = getattr(Client, cap["name"].replace(".", "_"))
            hints = get_type_hints(method)
            props = cap["params"].get("properties", {})
            assert set(hints) - {"return"} == set(props), cap["name"]


def test_edits_and_refusals(serving: Serving, aa4: Path) -> None:
    with serving.connect() as logos:
        logos.project_open(".")
        change = logos.model_set_info("Set from Python.")
        assert not change["unchanged"]
        assert "Set from Python." in (aa4 / MODEL).read_text(encoding="utf-8")
        with pytest.raises(Refused):
            logos.experiment_start("N3-limit1")
        with pytest.raises(Refused):
            logos.project_open("..")
        activity = logos.activity_read()
        assert any(a["actor"] == "pytest" and a["capability"] == "model.set_info" for a in activity)


def test_results_as_parquet_table_and_frame(serving: Serving, aa4: Path) -> None:
    pa = pytest.importorskip("pyarrow")
    pq = pytest.importorskip("pyarrow.parquet")
    folder = aa4 / "results" / "N3-limit1-20261013-120000"
    (folder / "runs").mkdir(parents=True)
    (folder / "experiment.json").write_text(json.dumps({
        "experiment": "N3-limit1", "model": str(aa4 / MODEL), "project": str(aa4),
        "setupFile": None, "netlogoVersion": "7.0.4", "runCount": 2, "variables": ["n"],
        "metrics": ["count households"], "updatePlots": False,
        "created": "2026-10-13T12:00:00-07:00",
    }))
    with serving.connect() as logos:
        logos.project_open(".")
        [listed] = logos.experiment_results(experiment="N3-limit1")
        with pytest.raises(logos_client.NotFound):
            logos.results_path(listed)
        for run in (1, 2):
            (folder / "runs" / f"{run:06}.json").write_text("{}")
        table = pa.table({
            "run": pa.array([1, 1, 2, 2], pa.int64()),
            "step": pa.array([0, 1, 0, 1], pa.int64()),
            "n": pa.array([10.0, 10.0, 20.0, 20.0]),
            "count households": pa.array([3.0, 4.0, 5.0, None]),
        })
        pq.write_table(table, folder / "results.parquet")
        [listed] = logos.experiment_results(experiment="N3-limit1")
        assert listed["finished"] == 2
        path = logos.results_path(listed)
        assert path == folder / "results.parquet"
        # The table and frame are the file's, value for value.
        assert logos.results_table(listed).equals(pq.read_table(path))
        pytest.importorskip("pandas")
        frame = logos.results_frame(listed)
        assert frame.equals(pq.read_table(path).to_pandas())


def test_no_server(tmp_path: Path) -> None:
    with pytest.raises(logos_client.ConnectError):
        connect(tmp_path, config=tmp_path)


def test_stale_connection_file_is_skipped(serving: Serving) -> None:
    api = serving.config / "api"
    # A file left by a server that was killed: newer, and the app's, so it is tried first.
    (api / "app-1.json").write_text(json.dumps(
        {"protocol": 1, "host": "app", "port": 9, "token": "0" * 64, "pid": 1, "folder": None}
    ))
    assert logos_client.connections(serving.config)[0]["host"] == "app"
    with serving.connect() as logos:
        assert logos.welcome["host"] == "serve"


def test_analysis_methods_compute_in_a_notebook(serving: Serving) -> None:
    with serving.connect() as logos:
        r = logos.analysis_inequality(values=[1, 3, 2, 6], groups=[0, 0, 1, 1])
        assert abs(r["theil"] - 0.187445) < 1e-6
        assert abs(r["decomposition"]["between"] - 0.056633) < 1e-6
        m = logos.analysis_morans_i(width=3, height=3, values=list(range(9)))
        assert abs(m["i"] - 0.5) < 1e-12
        a = logos.analysis_aoristic(ranges=[[0, 10], [2, 6]], bins=[[0, 5], [5, 10]])
        assert a["sums"] == [1.25, 0.75]
