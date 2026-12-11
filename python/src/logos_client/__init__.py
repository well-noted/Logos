"""Python client for Logos: connect to the app or `logos serve`, call any capability, and read
experiment results as Parquet, `pyarrow` or `pandas`.

    import logos_client

    with logos_client.connect("C:/Models/AA4", client="my-script") as logos:
        logos.project_open(".")
        started = logos.experiment_start("N3-limit1")
        logos.wait_for_experiment(started["id"], on_progress=print)
        frame = logos.results_frame(logos.experiment_results(experiment="N3-limit1")[-1])
"""

from . import _capabilities
from ._capabilities import *  # noqa: F403
from .analysis import (
    analyze_morris,
    analyze_sobol,
    load_design,
    salib_inputs,
    salib_problem,
)
from .analysis import (
    analyze_morris,
    analyze_sobol,
    load_design,
    salib_inputs,
    salib_problem,
)
from ._client import (
    PROTOCOL,
    Client,
    ConnectError,
    EngineError,
    InvalidParams,
    LogosError,
    NotFound,
    Refused,
    config_dir,
    connect,
    connections,
)

__version__ = "0.0.0"

__all__ = [
    "analyze_morris",
    "analyze_sobol",
    "load_design",
    "salib_inputs",
    "salib_problem",
    "analyze_morris",
    "analyze_sobol",
    "load_design",
    "salib_inputs",
    "salib_problem",
    "PROTOCOL",
    "Client",
    "ConnectError",
    "EngineError",
    "InvalidParams",
    "LogosError",
    "NotFound",
    "Refused",
    "config_dir",
    "connect",
    "connections",
]
__all__ += _capabilities.__all__
