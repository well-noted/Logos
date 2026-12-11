"""Tags a model's language model calls with the agent and step that made them, for Logos's
call log. Add one line before a call:

    from logos_tag import tag      # once, at the top of the module
    tag(agent=agent_id, step=tick)  # before each call, or whenever they change

Calls made afterwards through `httpx` or `httpx2` (used by the `anthropic`, `openai` and
`google-genai` libraries) or `requests` carry an `X-Logos-Tag` header, which Logos's
recording proxy reads and removes before the call reaches the provider. Outside a Logos recording (no `LOGOS_LLM_PROXY`
in the environment) it does nothing, so the model runs unchanged in plain NetLogo. Logos puts
this file on the Python path of the runs it records; a copy in the project folder works the same.

Licensed MIT OR Apache-2.0, like Logos's Rust code.
"""

import os
import threading

__all__ = ["tag", "current"]

HEADER = "X-Logos-Tag"

_local = threading.local()
_shared = {"value": None}


def tag(agent=None, step=None):
    """Sets the agent and step for the calls that follow, in this thread and as the default
    for others. `None` for both clears it."""
    value = None
    if agent is not None or step is not None:
        parts = []
        if agent is not None:
            parts.append(f"agent={agent}")
        if step is not None:
            parts.append(f"step={step}")
        value = "; ".join(parts)
    _local.value = value
    _shared["value"] = value


def current():
    """The header value calls are tagged with now, or None."""
    return getattr(_local, "value", None) or _shared["value"]


def _active():
    return bool(os.environ.get("LOGOS_LLM_PROXY"))


def _install():
    if not _active():
        return
    import importlib

    # `httpx`, and `httpx2`, which recent `anthropic` and `openai` libraries use instead.
    for name in ("httpx", "httpx2"):
        try:
            module = importlib.import_module(name)
        except ImportError:
            continue
        for cls in (module.Client, module.AsyncClient):
            original = cls.send
            if getattr(original, "_logos_tag", False):
                continue

            def make(original, is_async):
                if is_async:
                    async def send(self, request, *args, **kwargs):
                        value = current()
                        if value:
                            request.headers[HEADER] = value
                        return await original(self, request, *args, **kwargs)
                else:
                    def send(self, request, *args, **kwargs):
                        value = current()
                        if value:
                            request.headers[HEADER] = value
                        return original(self, request, *args, **kwargs)
                send._logos_tag = True
                return send

            cls.send = make(original, cls is module.AsyncClient)
    try:
        import requests

        original = requests.Session.send
        if not getattr(original, "_logos_tag", False):
            def send(self, request, *args, **kwargs):
                value = current()
                if value:
                    request.headers[HEADER] = value
                return original(self, request, *args, **kwargs)
            send._logos_tag = True
            requests.Session.send = send
    except ImportError:
        pass


_install()
