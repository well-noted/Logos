"""The connection to Logos: finding the app or `logos serve`, the WebSocket and JSON-RPC
messages, errors, and helpers for experiment results."""

from __future__ import annotations

import json
import os
import sys
import time
from collections.abc import Callable
from contextlib import ExitStack
from pathlib import Path
from typing import TYPE_CHECKING, Any

from websockets.exceptions import WebSocketException
from websockets.sync.client import ClientConnection, connect as ws_connect

from ._capabilities import Capabilities, ExperimentProgress, ResultsFolder

if TYPE_CHECKING:
    import pandas
    import pyarrow

PROTOCOL = 1
"""The local API protocol version this client speaks."""

# The local API's error codes (protocol/API.md).
_CODES: dict[int, str] = {
    -32700: "parse error",
    -32600: "invalid request",
    -32601: "unknown capability",
    -32602: "invalid parameters",
    -32001: "unauthorized",
    -32002: "protocol mismatch",
    -32010: "not found",
    -32011: "refused",
    -32012: "engine",
    -32013: "failed",
}


class LogosError(Exception):
    """An error response from Logos."""

    def __init__(self, code: int, message: str, data: Any = None) -> None:
        super().__init__(f"{message} ({_CODES.get(code, code)})")
        self.code = code
        self.message = message
        self.data = data


class Refused(LogosError):
    """Refused by the approval policy, rejected by the user, or AI features are off."""


class NotFound(LogosError):
    """No such model, file, name, experiment or run."""


class EngineError(LogosError):
    """NetLogo or the bridge reported an error, or no engine is available."""


class InvalidParams(LogosError):
    """The parameters don't match the capability's schema, or are invalid for it."""


class ConnectError(Exception):
    """No Logos server could be reached."""


def _error(code: int, message: str, data: Any) -> LogosError:
    kind: type[LogosError] = {
        -32011: Refused,
        -32010: NotFound,
        -32012: EngineError,
        -32602: InvalidParams,
    }.get(code, LogosError)
    return kind(code, message, data)


def config_dir() -> Path | None:
    """Logos's configuration folder, as the app and `logos serve` find it."""
    if d := os.environ.get("LOGOS_CONFIG_DIR"):
        return Path(d)
    if sys.platform == "win32":
        appdata = os.environ.get("APPDATA")
        return Path(appdata) / "Logos" if appdata else None
    home = os.environ.get("HOME")
    if sys.platform == "darwin":
        return Path(home) / "Library" / "Application Support" / "Logos" if home else None
    if xdg := os.environ.get("XDG_CONFIG_HOME"):
        return Path(xdg) / "logos"
    return Path(home) / ".config" / "logos" if home else None


def connections(folder: Path | None = None) -> list[dict[str, Any]]:
    """The connection files of running servers: the app's first, then `logos serve`'s, newest
    first."""
    base = folder if folder is not None else config_dir()
    if base is None:
        return []
    found: list[tuple[bool, float, dict[str, Any]]] = []
    for f in (base / "api").glob("*.json"):
        try:
            c = json.loads(f.read_text(encoding="utf-8"))
            found.append((c.get("host") != "app", -f.stat().st_mtime, c))
        except (OSError, ValueError):
            continue
    found.sort(key=lambda x: (x[0], x[1]))
    return [c for _, _, c in found]


class Client(Capabilities):
    """A session with Logos. Every capability is a method (see `Capabilities`); results are
    dictionaries typed by the capability's result schema.

    Calls that change something may wait until the user answers an approval card in the app.
    A client is not safe to share between threads.
    """

    def __init__(self, connection: dict[str, Any], *, client: str = "python",
                 project: str | os.PathLike[str] | None = None, channel: str = "api",
                 key: str | None = None) -> None:
        self._next = 1
        self._project_dir: Path | None = None
        try:
            # No Origin header: the server refuses handshakes from web pages, which send one.
            # No keepalive pings: the server reads the socket only between calls, so a call
            # waiting for the user's approval would leave a ping unanswered and close it.
            self._stack = ExitStack()
            self._ws: ClientConnection = self._stack.enter_context(ws_connect(
                f"ws://127.0.0.1:{connection['port']}", max_size=None, open_timeout=10,
                ping_interval=None,
            ))
        except (OSError, WebSocketException, TimeoutError) as e:
            raise ConnectError(f"cannot connect to port {connection.get('port')}: {e}") from e
        hello: dict[str, Any] = {
            "token": connection["token"],
            "client": client,
            "protocol": PROTOCOL,
            "channel": channel,
            "project": None if project is None else str(Path(project).absolute()),
        }
        if key:
            hello["key"] = key
        self.welcome: dict[str, Any] = self._call("logos.hello", hello)
        self.connection = connection

    def __enter__(self) -> Client:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()

    def close(self) -> None:
        self._stack.close()

    def _call(self, method: str, params: dict[str, Any]) -> Any:
        id = self._next
        self._next += 1
        self._ws.send(json.dumps({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
        while True:
            try:
                msg = json.loads(self._ws.recv())
            except WebSocketException as e:
                raise ConnectError(f"the connection to Logos closed: {e}") from e
            if msg.get("id") != id:
                continue  # A notification, or a response to nothing this client is waiting for.
            if "error" in msg:
                e = msg["error"]
                raise _error(e.get("code", -32013), e.get("message", ""), e.get("data"))
            return msg.get("result")

    # ---------------------------------------------------------------- experiments

    def wait_for_experiment(self, id: str, *, on_progress: Callable[[ExperimentProgress], None] | None = None,
                            interval: float = 1.0) -> ExperimentProgress:
        """Waits until a started experiment ends, calling `on_progress` with each report."""
        while True:
            p = self.experiment_progress(id)
            if on_progress is not None:
                on_progress(p)
            if p["state"] in ("finished", "stopped", "failed"):
                return p
            time.sleep(interval)

    def project_dir(self) -> Path:
        """The session's project folder; results paths are relative to it."""
        if self._project_dir is None:
            self._project_dir = Path(self.project_info()["dir"])
        return self._project_dir

    def results_path(self, folder: ResultsFolder) -> Path:
        """The Parquet file of a results folder `experiment_results` listed. It is written when
        every run has finished."""
        parquet = folder.get("parquet")
        if not parquet:
            raise NotFound(-32010, f"{folder['folder']} has no results.parquet yet: "
                           f"{folder['finished']} of {folder['runs']} runs are saved")
        return self.project_dir() / parquet

    # pyarrow has no type hints of its own, so its Table is unknown to a type checker.
    def results_table(self, folder: ResultsFolder) -> pyarrow.Table:  # pyright: ignore[reportUnknownParameterType]
        """The results as a `pyarrow` table (`pip install logos-client[arrow]`)."""
        import pyarrow.parquet as pq

        return pq.read_table(self.results_path(folder))

    def results_frame(self, folder: ResultsFolder) -> pandas.DataFrame:
        """The results as a `pandas` data frame (`pip install logos-client[pandas]`)."""
        return self.results_table(folder).to_pandas()


def connect(project: str | os.PathLike[str] | None = None, *, client: str = "python",
            config: str | os.PathLike[str] | None = None, key: str | None = None) -> Client:
    """Connects to the running Logos app, or else to a `logos serve`, and opens a session.

    `project` is the project folder; the app asks the user once to allow this client for it,
    and the session is limited to it. `client` names the client in Activity and undo.
    `config` overrides Logos's configuration folder (default: as Logos finds it).
    `key` is a local agent's key from Logos's Settings (Local agents), or else the environment
    variable `LOGOS_KEY`: a project set to local only gives its data (`data_*`) only to clients
    that connect with one. A key Logos doesn't know is refused.
    """
    key = key or os.environ.get("LOGOS_KEY") or None
    found = connections(Path(config) if config is not None else None)
    if not found:
        raise ConnectError("no Logos server is running: start the app, or run `logos serve`")
    last: Exception | None = None
    for c in found:
        if c.get("protocol") != PROTOCOL:
            continue
        try:
            return Client(c, client=client, project=project, key=key)
        except ConnectError as e:
            last = e  # A server that was killed leaves its file behind; try the next.
    raise ConnectError(f"no Logos server answered: {last}")
