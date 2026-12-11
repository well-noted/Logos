"""The Logos LLM bridge for NetLogo models.

NetLogo calls it through the `py` extension from the procedures in `logos-llm.nls`. Its
settings are in `logos-llm.toml` next to the model, written by Logos's LLM bridge editor; the
model runs the same in Logos and in plain NetLogo.

- Chat models: Anthropic, OpenAI and OpenAI-compatible endpoints, and Ollama's own API.
- Decision APIs: Jev (TypeSafe AI), OpenAI's Decisions API and Microsoft-Decision-1,
  and the same decisions through a chat model.
- Memory per agent, messages between agents, response parsing with the failure rule set in
  the editor, and the agent and step tag of every call.

It uses only Python's standard library. Keys come only from environment variables the NetLogo
process has, never from a file. Licensed MIT OR Apache-2.0, like Logos's Rust code.
"""

import json
import math
import os
import re
import time
import urllib.error
import urllib.request
from collections import defaultdict, deque

__all__ = [
    "setup", "setup_text", "reload_text", "override_name", "tokens_for", "picks", "tokens_in", "ask", "turn", "choose", "number", "fill", "send", "deliver",
    "decide", "probabilities", "last_reply", "settings", "embed", "cosine", "nearest",
]

FORMAT = 1
TAG_HEADER = "X-Logos-Tag"

# Default key names, as in Logos's provider settings.
KEY_NAMES = {
    "anthropic": "ANTHROPIC_API_KEY",
    "openai": "OPENAI_API_KEY",
    "openai-decisions": "OPENAI_API_KEY",
    "jev": "JEV_API_KEY",
    "microsoft-decision": "MICROSOFT_FOUNDRY_KEY",
    "ollama": None,
}
# The providers' own addresses.
DEFAULT_ADDRESS = {
    "anthropic": "https://api.anthropic.com",
    "openai": "https://api.openai.com/v1",
    "openai-decisions": "https://api.openai.com/v1",
    "jev": "https://api.typesafe.ai",
    "ollama": "http://localhost:11434",
    "microsoft-decision": "",
}
# Where Logos's recording proxy takes each provider.
PROXY_PREFIX = {
    "anthropic": "/anthropic",
    "openai": "/openai/v1",
    "openai-decisions": "/openai/v1",
    "jev": "/typesafe",
    "microsoft-decision": "/microsoft",
}


class BridgeError(Exception):
    """A call that failed for good: NetLogo shows it as a runtime error and the run stops."""


# --------------------------------------------------------------------------- settings

_state = {
    "dir": None,
    "settings": {},
    "address_override": "",
}
_memory = defaultdict(deque)       # agent -> past (prompt, reply) turns
_inbox = defaultdict(list)         # agent -> messages delivered to it
_outbox = []                       # (from, to, text) sent this step
_last = {}                         # agent -> last reply text
_probabilities = {}                # (agent, decision) -> [[option, probability], ...]
_adjusted = []                     # [agent, decision, step, sum] of answers scaled to sum to 1


def _parse_toml(text):
    """The settings file. `tomllib` from Python 3.11; before that, a reader for the subset
    Logos writes (tables, strings, numbers, booleans, arrays and inline tables)."""
    try:
        import tomllib
        return tomllib.loads(text)
    except ImportError:
        pass
    try:
        import tomli
        return tomli.loads(text)
    except ImportError:
        return _MiniToml(text).parse()


class _MiniToml:
    def __init__(self, text):
        self.lines = text.splitlines()

    def parse(self):
        root = {}
        table = root
        for raw in self.lines:
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            if line.startswith("[["):
                raise ValueError("arrays of tables need Python 3.11 or the tomli package")
            if line.startswith("["):
                table = root
                for key in self._keys(line[1:line.rindex("]")]):
                    table = table.setdefault(key, {})
                continue
            key, _, value = line.partition("=")
            keys = self._keys(key)
            t = table
            for k in keys[:-1]:
                t = t.setdefault(k, {})
            t[keys[-1]] = self._value(value.strip())[0]
        return root

    @staticmethod
    def _keys(s):
        out, cur, quote = [], "", None
        for ch in s.strip():
            if quote:
                if ch == quote:
                    quote = None
                else:
                    cur += ch
            elif ch in "\"'":
                quote = ch
            elif ch == ".":
                out.append(cur.strip())
                cur = ""
            else:
                cur += ch
        out.append(cur.strip())
        return out

    def _value(self, s):
        s = s.lstrip()
        if s.startswith('"'):
            i, out = 1, ""
            while s[i] != '"':
                if s[i] == "\\":
                    nxt = s[i + 1]
                    out += {"n": "\n", "t": "\t", '"': '"', "\\": "\\"}.get(nxt, nxt)
                    i += 2
                else:
                    out += s[i]
                    i += 1
            return out, s[i + 1:]
        if s.startswith("'"):
            j = s.index("'", 1)
            return s[1:j], s[j + 1:]
        if s.startswith("["):
            items, rest = [], s[1:].lstrip()
            while not rest.startswith("]"):
                v, rest = self._value(rest)
                items.append(v)
                rest = rest.lstrip().lstrip(",").lstrip()
            return items, rest[1:]
        if s.startswith("{"):
            obj, rest = {}, s[1:].lstrip()
            while not rest.startswith("}"):
                k, _, rest = rest.partition("=")
                v, rest = self._value(rest)
                obj[self._keys(k)[-1]] = v
                rest = rest.lstrip().lstrip(",").lstrip()
            return obj, rest[1:]
        m = re.match(r"(true|false|[-+]?[0-9_.eE+-]+)", s)
        if not m:
            raise ValueError(f"can't read {s!r} in logos-llm.toml")
        tok = m.group(1)
        rest = s[m.end():]
        if tok in ("true", "false"):
            return tok == "true", rest
        num = tok.replace("_", "")
        return (float(num) if any(c in num for c in ".eE") else int(num)), rest


def setup(model_dir, address_override=""):
    """Reads `logos-llm.toml` from the model's folder. `address_override` is the value of the
    interface input box named in the settings, or ""."""
    path = os.path.join(model_dir, "logos-llm.toml")
    with open(path, encoding="utf-8") as f:
        settings = _parse_toml(f.read())
    if settings.get("format", FORMAT) > FORMAT:
        raise BridgeError("logos-llm.toml was written by a newer Logos; update Logos or the bridge")
    _state.update(dir=model_dir, settings=settings, address_override=str(address_override or "").strip())
    _memory.clear()
    _inbox.clear()
    _outbox.clear()
    _last.clear()
    _probabilities.clear()
    _adjusted.clear()
    return "ok"


def setup_text(text, address_override=""):
    """Like `setup`, with the settings file's text; `logos-llm.nls` reads the file in NetLogo,
    which finds it next to the model wherever Python's working folder is."""
    settings = _parse_toml(text)
    if settings.get("format", FORMAT) > FORMAT:
        raise BridgeError("logos-llm.toml was written by a newer Logos; update Logos or the bridge")
    _state.update(settings=settings, address_override=str(address_override or "").strip())
    _memory.clear()
    _inbox.clear()
    _outbox.clear()
    _last.clear()
    _probabilities.clear()
    _adjusted.clear()
    return "ok"


def reload_text(text):
    """New settings from the editor, keeping agents' memory and messages."""
    settings = _parse_toml(text)
    if settings.get("format", FORMAT) > FORMAT:
        raise BridgeError("logos-llm.toml was written by a newer Logos; update Logos or the bridge")
    _state["settings"] = settings
    return "ok"


def override_name(text):
    """The interface input box whose value overrides the address, or ""."""
    return str(_parse_toml(text).get("provider", {}).get("address_input", "") or "")


def tokens_for(kind, what, question):
    """The reporters NetLogo evaluates for a call: those in the agent type's prompt (`turn`),
    in the question (`ask`), or in a decision's situation (`decision:NAME`)."""
    text = question or ""
    if what == "turn":
        text = _agent_settings(kind).get("prompt", "") + "\n" + text
    elif what.startswith("decision:"):
        d = _state["settings"].get("decisions", {}).get(what[len("decision:"):], {})
        text = d.get("situation", "") + "\n" + text
    return tokens_in(text)


def picks(name):
    """Whether NetLogo picks the decision's option from the probabilities."""
    return _decision(name).get("pick", "top") == "sample"


def settings():
    return _state["settings"]


def _agent_settings(kind):
    s = _state["settings"]
    agents = s.get("agents", {})
    a = dict(agents.get(kind) or agents.get("default") or {})
    provider = dict(s.get("provider", {}))
    provider.update(a.get("provider", {}))
    a["provider"] = provider
    return a


# --------------------------------------------------------------------------- templates

_TOKEN = re.compile(r"\[([^\[\]]+)\]")


def tokens_in(text):
    """The reporters in a prompt template (`[food-storage]`, `[count turtles-here]`), for
    NetLogo to evaluate in the agent's context."""
    seen = []
    for t in _TOKEN.findall(text or ""):
        t = t.strip()
        if t and t not in seen:
            seen.append(t)
    return seen


def _fill(text, values):
    lookup = dict(zip(*values)) if values and len(values) == 2 and isinstance(values[0], list) else {}
    return _TOKEN.sub(lambda m: _show(lookup.get(m.group(1).strip(), m.group(0))), text or "")


def _show(v):
    if isinstance(v, float) and v.is_integer():
        return str(int(v))
    if isinstance(v, list):
        return "[" + " ".join(_show(x) for x in v) + "]"
    return str(v)


# --------------------------------------------------------------------------- transport

def _address(kind, provider):
    """Where calls to `kind` go: through Logos's recording proxy while a run is recorded
    (it records where they went on to); otherwise the interface box, then the settings file,
    then the provider's own address."""
    own = provider.get("address") or ""
    if kind in ("ollama", "openai") and _state["address_override"]:
        own = _state["address_override"]
    own = own.rstrip("/")
    if kind == "ollama" and own.endswith("/v1"):
        own = own[:-3]
    proxy = os.environ.get("LOGOS_LLM_PROXY")
    if proxy:
        proxy = proxy.rstrip("/")
        if own and "://" in own:
            # The proxy forwards to this address and records where the call went.
            scheme, rest = own.split("://", 1)
            return f"{proxy}/forward/{scheme}/{rest}"
        if kind == "ollama":
            own = DEFAULT_ADDRESS["ollama"]
            return f"{proxy}/forward/http/{own.split('://', 1)[1]}"
        if kind in PROXY_PREFIX:
            return proxy + PROXY_PREFIX[kind]
    address = own or DEFAULT_ADDRESS.get(kind, "")
    if not address:
        raise BridgeError(f"{kind} needs an address: set it in Logos's provider settings")
    return address


def _key(kind, provider):
    name = provider.get("key") or KEY_NAMES.get(kind)
    if not name:
        return None
    value = os.environ.get(name, "")
    if not value:
        raise BridgeError(
            f"{name} isn't set for NetLogo. In Logos, set it in the provider settings; in "
            f"NetLogo, set the environment variable before starting NetLogo"
        )
    return value


def _post(url, body, headers, tag):
    headers = dict(headers)
    headers["content-type"] = "application/json"
    if tag:
        headers[TAG_HEADER] = tag
    req = urllib.request.Request(url, data=json.dumps(body).encode("utf-8"), headers=headers, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=float(_state["settings"].get("timeout", 600))) as r:
            return json.loads(r.read().decode("utf-8"))
    except urllib.error.HTTPError as e:
        detail = e.read().decode("utf-8", "replace")[:500]
        raise BridgeError(f"{url} answered {e.code}: {detail}") from None
    except urllib.error.URLError as e:
        raise BridgeError(f"cannot reach {url}: {e.reason}") from None


def _tag(agent, step):
    parts = []
    if agent not in (None, ""):
        parts.append(f"agent={agent}")
    if step not in (None, "", -1):
        parts.append(f"step={_show(step)}")
    return "; ".join(parts)


def _chat(provider, system, messages, tag):
    """One chat call; returns the reply's text."""
    kind = provider.get("kind", "anthropic")
    model = provider.get("model") or ""
    max_tokens = int(provider.get("max_tokens", 400))
    extra = {k: provider[k] for k in ("temperature", "top_p") if k in provider}
    base = _address(kind, provider)
    if kind == "anthropic":
        body = {"model": model, "max_tokens": max_tokens, "messages": messages, **extra}
        if system:
            body["system"] = system
        out = _post(base + "/v1/messages", body,
                    {"x-api-key": _key(kind, provider), "anthropic-version": "2023-06-01"}, tag)
        return "".join(b.get("text", "") for b in out.get("content", []) if b.get("type") == "text")
    if kind == "ollama":
        msgs = ([{"role": "system", "content": system}] if system else []) + messages
        body = {"model": model, "messages": msgs, "stream": False,
                "options": {"num_predict": max_tokens, **extra}}
        out = _post(base + "/api/chat", body, {}, tag)
        return out.get("message", {}).get("content", "")
    # OpenAI and compatible endpoints.
    msgs = ([{"role": "system", "content": system}] if system else []) + messages
    body = {"model": model, "messages": msgs, "max_completion_tokens": max_tokens, **extra}
    # OpenAI itself needs its key; a compatible local server may need none.
    if provider.get("address"):
        key = os.environ.get(provider.get("key") or "OPENAI_API_KEY", "")
    else:
        key = _key("openai", provider)
    headers = {"authorization": f"Bearer {key}"} if key else {}
    out = _post(base + "/chat/completions", body, headers, tag)
    return out["choices"][0]["message"].get("content") or ""


# --------------------------------------------------------------------------- embeddings

# The embedding model each provider uses when the settings name none (`embedding_model`).
EMBEDDING_MODEL = {"openai": "text-embedding-3-small", "ollama": "nomic-embed-text"}


def _embedding(provider, text, tag):
    """One embedding call; returns the vector as a list of floats."""
    kind = provider.get("kind", "anthropic")
    if kind not in EMBEDDING_MODEL:
        raise BridgeError(f"{kind} has no embeddings API; set the provider to openai (or a compatible "
                          f"server) or ollama in Logos's provider settings")
    model = provider.get("embedding_model") or EMBEDDING_MODEL[kind]
    base = _address(kind, provider)
    if kind == "ollama":
        out = _post(base + "/api/embed", {"model": model, "input": text}, {}, tag)
        vector = (out.get("embeddings") or [None])[0]
    else:
        if provider.get("address"):
            key = os.environ.get(provider.get("key") or "OPENAI_API_KEY", "")
        else:
            key = _key("openai", provider)
        headers = {"authorization": f"Bearer {key}"} if key else {}
        out = _post(base + "/embeddings",
                    {"model": model, "input": text, "encoding_format": "float"}, headers, tag)
        vector = ((out.get("data") or [{}])[0]).get("embedding")
    if not isinstance(vector, list) or not vector or not all(isinstance(x, (int, float)) for x in vector):
        raise BridgeError(f"the embedding reply holds no vector: {str(out)[:200]}")
    return [float(x) for x in vector]


def embed(raw):
    """The embedding of the text in the context's question, for the agent's provider. The call
    is tagged with the agent and step, recorded, replayed and counted like any other."""
    ctx = _context(raw)
    a = _agent_settings(ctx["kind"])
    return _embedding(a["provider"], ctx["question"], _tag(_agent_id(ctx), ctx["step"]))


def _dot(a, b):
    """The sum of the products from the first place to the last: a product, then a sum. The
    same order and roundings as Logos's engine, so the bits agree on every platform."""
    s = 0.0
    for x, y in zip(a, b):
        p = float(x) * float(y)
        s += p
    return s


def cosine(a, b):
    """dot(a, b) / (sqrt(dot(a, a)) * sqrt(dot(b, b))), held to [-1, 1]."""
    if len(a) != len(b):
        raise BridgeError(f"llm cosine: the vectors have different lengths: {len(a)} and {len(b)}")
    if not a:
        raise BridgeError("llm cosine: the vectors are empty")
    na, nb = math.sqrt(_dot(a, a)), math.sqrt(_dot(b, b))
    if na == 0.0 or nb == 0.0:
        raise BridgeError("llm cosine: a vector of zeros has no direction")
    return min(1.0, max(-1.0, _dot(a, b) / (na * nb)))


def nearest(query, candidates, k):
    """The k candidates nearest to the query by cosine: [[place cosine] ...], best first, places
    from 0. Equal cosines keep the candidates' order."""
    scored = []
    for i, c in enumerate(candidates):
        try:
            scored.append((i, cosine(query, c)))
        except BridgeError as e:
            raise BridgeError(f"{e} (candidate {i})") from None
    scored.sort(key=lambda p: (-p[1], p[0]))
    return [[i, s] for i, s in scored[:max(0, int(k))]]


# --------------------------------------------------------------------------- turns

def _agent_id(ctx):
    who, kind = ctx.get("who"), ctx.get("kind") or "observer"
    return f"{kind} {_show(who)}" if who not in (None, -1) else kind


def _context(raw):
    """What NetLogo passes: [who kind step [tokens values] question]."""
    who, kind, step, values = raw[0], raw[1], raw[2], raw[3]
    question = raw[4] if len(raw) > 4 else ""
    return {"who": who, "kind": str(kind or "observer"), "step": step, "values": values, "question": question}


def _converse(ctx, prompt, instruction, agent_settings=None):
    a = agent_settings or _agent_settings(ctx["kind"])
    me = _agent_id(ctx)
    text = _fill(prompt, ctx["values"])
    inbox = _inbox.pop(me, [])
    if inbox:
        text += "\n\nMessages you received:\n" + "\n".join(f"- from {f}: {m}" for f, m in inbox)
    if instruction:
        text += "\n\n" + instruction
    messages = []
    for p, r in _memory[me]:
        messages += [{"role": "user", "content": p}, {"role": "assistant", "content": r}]
    messages.append({"role": "user", "content": text})
    reply = _chat(a["provider"], a.get("system", ""), messages, _tag(me, ctx["step"]))
    keep = int(a.get("memory", 0))
    if keep > 0:
        _memory[me].append((text, reply))
        while len(_memory[me]) > keep:
            _memory[me].popleft()
    _last[me] = reply
    return reply


def _with_rule(ctx, a, attempt, parse):
    """Runs `attempt` and `parse` under the agent type's failure rule."""
    rule = a.get("on_failure", "retry")
    tries = 1 + (int(a.get("retries", 2)) if rule == "retry" else 0)
    reply = None
    for _ in range(max(1, tries)):
        reply = attempt()
        try:
            return parse(reply)
        except ValueError:
            continue
    if rule == "default" and "default" in a:
        return a["default"]
    raise BridgeError(f"{_agent_id(ctx)}: the reply couldn't be read as {a.get('response', 'text')}"
                      f"{' after retries' if rule == 'retry' else ''}. Reply: {reply!r}")


def ask(raw):
    """A question in the agent's own words; the reply as text."""
    ctx = _context(raw)
    return _converse(ctx, ctx["question"], "")


def _parse_choice(reply, options):
    t = (reply or "").strip().lower()
    exact = [o for o in options if str(o).lower() == t.strip(" .\"'")]
    if exact:
        return exact[0]
    found = [o for o in options if re.search(r"\b" + re.escape(str(o).lower()) + r"\b", t)]
    if len(found) == 1:
        return found[0]
    raise ValueError("no single option")


def _parse_number(reply, lo, hi):
    m = re.search(r"[-+]?\d+(?:\.\d+)?", reply or "")
    if not m:
        raise ValueError("no number")
    n = float(m.group(0))
    if lo is not None and hi is not None and not (float(lo) <= n <= float(hi)):
        raise ValueError("out of range")
    return n


def _parse_json(reply, fields):
    m = re.search(r"\{.*\}", reply or "", re.S)
    if not m:
        raise ValueError("no JSON object")
    try:
        obj = json.loads(m.group(0))
    except json.JSONDecodeError:
        raise ValueError("not JSON") from None
    missing = [f for f in fields if f not in obj]
    if missing:
        raise ValueError("missing fields")
    return [[f, obj[f]] for f in fields]


def choose(raw, options):
    ctx = _context(raw)
    a = _agent_settings(ctx["kind"])
    instruction = "Answer with exactly one of: " + ", ".join(map(str, options)) + "."
    return _with_rule(ctx, a, lambda: _converse(ctx, ctx["question"], instruction, a),
                      lambda r: _parse_choice(r, options))


def number(raw, lo, hi):
    ctx = _context(raw)
    a = _agent_settings(ctx["kind"])
    instruction = f"Answer with one number between {_show(lo)} and {_show(hi)}."
    return _with_rule(ctx, a, lambda: _converse(ctx, ctx["question"], instruction, a),
                      lambda r: _parse_number(r, lo, hi))


def fill(raw, fields):
    ctx = _context(raw)
    a = _agent_settings(ctx["kind"])
    instruction = ("Answer with one JSON object with these keys: " + ", ".join(fields) + ".")
    return _with_rule(ctx, a, lambda: _converse(ctx, ctx["question"], instruction, a),
                      lambda r: _parse_json(r, fields))


def turn(raw):
    """The agent type's own prompt and response, as set in the editor: text, a choice, a number
    or JSON fields. Returns [kind value]: for json, value is [[field value] ...]."""
    ctx = _context(raw)
    a = _agent_settings(ctx["kind"])
    prompt = a.get("prompt", "")
    kind = a.get("response", "text")
    if kind == "choice":
        options = a.get("options", [])
        instruction = "Answer with exactly one of: " + ", ".join(map(str, options)) + "."
        value = _with_rule(ctx, a, lambda: _converse(ctx, prompt, instruction, a), lambda r: _parse_choice(r, options))
    elif kind == "number":
        lo, hi = (a.get("range") or [None, None])[:2]
        instruction = f"Answer with one number between {_show(lo)} and {_show(hi)}." if lo is not None else "Answer with one number."
        value = _with_rule(ctx, a, lambda: _converse(ctx, prompt, instruction, a), lambda r: _parse_number(r, lo, hi))
    elif kind == "json":
        fields = a.get("fields", [])
        instruction = "Answer with one JSON object with these keys: " + ", ".join(fields) + "."
        value = _with_rule(ctx, a, lambda: _converse(ctx, prompt, instruction, a), lambda r: _parse_json(r, fields))
    else:
        value = _converse(ctx, prompt, "", a)
    return [kind, value]


def last_reply(who, kind):
    return _last.get(_agent_id({"who": who, "kind": kind}), "")


# --------------------------------------------------------------------------- messages

def send(from_who, from_kind, to_who, to_kind, text):
    """Queues a message; it reaches the recipient at the next `deliver` (end of the step)."""
    sender = _agent_id({"who": from_who, "kind": from_kind})
    recipient = _agent_id({"who": to_who, "kind": to_kind})
    allowed = _state["settings"].get("messages", {}).get(str(from_kind))
    if allowed is not None and str(to_kind) not in allowed:
        raise BridgeError(f"{from_kind} may not send messages to {to_kind} (logos-llm.toml [messages])")
    _outbox.append((sender, recipient, str(text)))
    return len(_outbox)


def deliver():
    """Delivers this step's messages; they appear in each recipient's next prompt."""
    n = len(_outbox)
    for sender, recipient, text in _outbox:
        _inbox[recipient].append((sender, text))
    _outbox.clear()
    return n


# --------------------------------------------------------------------------- decisions

def _decision(name):
    d = _state["settings"].get("decisions", {}).get(name)
    if d is None:
        raise BridgeError(f"no decision named {name} in logos-llm.toml")
    return d


def _options(d):
    """[(name, description)] of a choice's options or a score's levels."""
    out = []
    for o in d.get("options", d.get("levels", [])):
        if isinstance(o, dict):
            out.append((str(o.get("name", o.get("label", ""))), str(o.get("description", ""))))
        else:
            out.append((str(o), ""))
    return out


def decide(raw, name):
    """Asks the decision's provider. Returns [[option probability] ...] in the decision's
    order (a predicate: [[true p] [false 1-p]]); NetLogo takes the top option or picks with
    its own random numbers."""
    ctx = _context(raw)
    d = _decision(name)
    kind = d.get("kind", "choice")
    situation = _fill(d.get("situation", ""), ctx["values"])
    instructions = d.get("instructions", name)
    via = d.get("provider", "chat")
    # A decision API has its own model, address and key; not the shared chat provider's.
    provider = {k: d[k] for k in ("model", "address", "key") if d.get(k)}
    me = _agent_id(ctx)
    tag = _tag(me, ctx["step"])
    opts = _options(d)
    if via == "jev" or via == "microsoft-decision":
        provider["kind"] = via
        probs = _system_one(via, provider, d, kind, situation, instructions, opts, tag)
    elif via == "openai-decisions":
        provider["kind"] = via
        probs = _openai_decisions(provider, d, kind, situation, instructions, opts, tag)
    else:
        probs = _chat_decision(ctx, d, kind, situation, instructions, opts, tag)
    probs = _even(probs, d, name, me, ctx["step"])
    _probabilities[(me, name)] = probs
    return probs


def _even(probs, d, name, who, step):
    """The answer's probabilities summing to 1. A backend may give less than 1 in all (an option
    it left out, rounding) or more; picking from that as it is would favor one end of the list.
    The decision's `uneven` setting says what happens: "renormalize" (the default) scales them
    to 1 and keeps a note of it (`adjustments()`), "error" stops the run."""
    vals = []
    for opt, p in probs:
        try:
            v = float(p)
        except (TypeError, ValueError):
            raise BridgeError(f"decision {name}: the probability of {_show(opt)} is not a number: {p!r}") from None
        if not math.isfinite(v) or v < 0:
            raise BridgeError(f"decision {name}: the probability of {_show(opt)} is {v}")
        vals.append(v)
    total = math.fsum(vals)
    if total <= 0:
        raise BridgeError(f"decision {name}: the answer gives no option any probability")
    if abs(total - 1.0) <= 1e-9:
        return [[opt, v] for (opt, _), v in zip(probs, vals)]
    if d.get("uneven", "renormalize") == "error":
        raise BridgeError(f"decision {name}: the probabilities sum to {total}, not 1")
    _adjusted.append([who, name, step, total])
    return [[opt, v / total] for (opt, _), v in zip(probs, vals)]


def adjustments():
    """[[agent decision step sum] ...] of the answers whose probabilities didn't sum to 1 and
    were scaled to 1, in the order they came."""
    return list(_adjusted)


def probabilities(who, kind, name):
    return _probabilities.get((_agent_id({"who": who, "kind": kind}), name), [])


def _system_one(via, provider, d, kind, situation, instructions, opts, tag):
    """Jev's `POST /v1/systemone` (TypeSafe AI's OpenAPI specification, typesafe-sdk 0.7.4);
    Microsoft-Decision-1 is assumed to take the same request (unconfirmed, see the notes)."""
    q = {"instructions": instructions}
    if kind == "predicate":
        q.update(type="noul")
        if opts:
            q["criteria"] = {"true": opts[0][1] or opts[0][0], "false": (opts[1][1] or opts[1][0]) if len(opts) > 1 else ""}
    elif kind == "score":
        q.update(type="score", criteria=[desc or label for label, desc in opts])
    else:
        q.update(type="choice", criteria={n: (desc or None) for n, desc in opts})
    body = {"state": situation, "model": provider.get("model") or d.get("model") or "jev-latest",
            "questions": {"decision": q}}
    base = _address(via, provider)
    path = "/v1/systemone" if via == "jev" else provider.get("path", "/providers/microsoft/v1/systemone")
    out = _post(base + path, body, {"authorization": f"Bearer {_key(via, provider)}"}, tag)
    ans = out["answers"]["decision"]
    if ans["type"] == "noul":
        return [[True, ans["noul"]], [False, 1 - ans["noul"]]]
    if ans["type"] == "score":
        p = ans["probabilities"]
        return [[label, p.get(str(i), 0.0)] for i, (label, _) in enumerate(opts)]
    return [[n, ans["probabilities"].get(n, 0.0)] for n, _ in opts]


def _openai_decisions(provider, d, kind, situation, instructions, opts, tag):
    """OpenAI's `POST /v1/decisions` (openai-python 3.29, generated from OpenAI's OpenAPI
    specification)."""
    if kind == "predicate":
        q = {"type": "predicate", "name": "decision", "instructions": instructions}
    elif kind == "score":
        q = {"type": "score", "name": "decision", "instructions": instructions,
             "levels": [{"label": label, **({"description": desc} if desc else {})} for label, desc in opts]}
    else:
        q = {"type": "choice", "name": "decision", "instructions": instructions,
             "choices": [{"value": n, **({"description": desc} if desc else {})} for n, desc in opts]}
    body = {"model": provider.get("model") or d.get("model") or "gpt-6-luna", "input": situation, "questions": [q]}
    base = _address("openai-decisions", provider)
    out = _post(base + "/decisions", body, {"authorization": f"Bearer {_key('openai-decisions', provider)}"}, tag)
    ans = out["answers"][0]
    if ans["type"] == "refusal":
        raise BridgeError(f"the Decisions API declined to answer {d.get('name', 'the decision')}")
    if ans["type"] == "predicate":
        return [[True, ans["probability"]], [False, 1 - ans["probability"]]]
    if ans["type"] == "score":
        by = {p["label"]: p["probability"] for p in ans["probabilities"]}
        return [[label, by.get(label, 0.0)] for label, _ in opts]
    by = {str(p["value"]): p["probability"] for p in ans["probabilities"]}
    return [[n, by.get(n, 0.0)] for n, _ in opts]


def _chat_decision(ctx, d, kind, situation, instructions, opts, tag):
    """The same decision through the agent type's chat model, which is asked for a probability
    per option as JSON."""
    a = _agent_settings(ctx["kind"])
    names = ["true", "false"] if kind == "predicate" else [n for n, _ in opts]
    described = "\n".join(f"- {n}: {desc}" if desc else f"- {n}" for n, desc in (opts if kind != "predicate" else [("true", ""), ("false", "")]))
    prompt = (f"{situation}\n\n{instructions}\nOptions:\n{described}\n\n"
              "Answer with one JSON object giving the probability of each option, "
              "for example {" + ", ".join(f'"{n}": 0.5' for n in names[:2]) + "}.")

    def parse(reply):
        m = re.search(r"\{.*\}", reply or "", re.S)
        if not m:
            raise ValueError("no JSON")
        obj = {str(k).lower(): v for k, v in json.loads(m.group(0)).items()}
        vals = [float(obj.get(n.lower(), 0.0)) for n in names]
        total = sum(vals)
        if total <= 0:
            raise ValueError("no probabilities")
        return [v / total for v in vals]

    probs = _with_rule(ctx, a, lambda: _chat(a["provider"], a.get("system", ""), [{"role": "user", "content": prompt}], tag), parse)
    if kind == "predicate":
        return [[True, probs[0]], [False, probs[1]]]
    return [[n, p] for n, p in zip(names, probs)]
