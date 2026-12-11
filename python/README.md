# logos-client

The Python client for Logos. It connects to the running Logos app, or to `logos serve`, and offers every capability as a method with type hints generated from the capability table. `protocol/API.md` is the reference.

Python 3.10 or later. Install from the repository (it is not on PyPI yet):

```
pip install ./python               # the client
pip install "./python[pandas]"     # with pyarrow and pandas for results
```

```python
import logos_client

with logos_client.connect("C:/Models/AA4", client="my-script") as logos:
    logos.project_open(".")
    print([e["name"] for e in logos.model_outline()])
    started = logos.experiment_start("N3-limit1")
    logos.wait_for_experiment(started["id"], on_progress=lambda p: print(p["done"], "/", p["total"]))
    folder = logos.experiment_results(experiment="N3-limit1")[-1]
    frame = logos.results_frame(folder)       # pandas; results_table gives pyarrow, results_path the Parquet file
```

- `connect(project)` finds the app first, then a `logos serve`, through the connection files in Logos's configuration folder. The app asks the user once to allow the client for the project.
- A project set to local only (`local-only = true` in `logos.toml`, "Local only" on the Project page) gives its data (`data_list`, `data_read`, `data_describe` and the other `data_*` methods) only to clients that connect with a local agent's key, which the user makes in Logos's Settings (Local agents): `connect(project, key="logos-local-…")`, or the environment variable `LOGOS_KEY`. Without one, those calls raise `Refused`; everything else works as before. A key Logos doesn't know is refused when connecting.
- Method names are capability names with dots replaced by underscores (`model.set_procedure` is `model_set_procedure`). Required parameters can be given by position; optional ones are keywords, and `None` leaves them out.
- A call that changes something may wait until the user answers its approval card in the app. A refusal or rejection raises `logos_client.Refused`; other errors raise `NotFound`, `EngineError`, `InvalidParams` or `LogosError`.
- Results are dictionaries typed with `TypedDict`s.

## Development

`src/logos_client/_capabilities.py` is generated; after changing a capability, run `cargo run -p logos-capabilities --features llm-and-publishing --example python` (a Rust test fails while it is out of date). Checks, from this folder with the test extras installed (`pip install -e ".[test]"`):

```
cargo build -p logos-cli     # the tests start target/debug/logos serve, or LOGOS_BIN
pytest tests
pyright                      # strict, as configured in pyproject.toml
```
