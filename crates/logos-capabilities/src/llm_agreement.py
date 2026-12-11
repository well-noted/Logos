# Language Model Agents: how often the agents' decisions agree with a baseline (llm_agreement)
# Reads the experiment's recorded language model calls (llm/run-NNNNNN.jsonl); no provider is
# called. Each agent's decision is read from its reply, as the Logos LLM bridge reads it, and the
# state it decided on from its prompt (the [reporter] values of logos-llm.toml's prompt). Two
# baselines, reported apart:
#   - a rule: satisficing (Simon 1955) as Logos's paradigm runs it, replayed on the recorded
#     states: keep the current action while the last payoff meets the aspiration, else take the
#     best option if it meets the aspiration, else one at random; the aspiration adapts at the
#     adaptation rate;
#   - human coding: a CSV of corrections (run, agent, step, decision) that overrides single
#     decisions; every decision not in it counts as coded as the agent made it.
# Agreement is the share of decisions the baseline makes the same; Cohen's kappa corrects it
# for the agreement two coders with these shares of each option would reach by chance.
# The summary goes to llm/agreement.json, where the run record and Methods read it.
import json, re, csv, random, datetime
from pathlib import Path
import matplotlib.pyplot as plt

agent_kind = __AGENT__           # only this agent type's calls ("" for all)
payoff_name = __PAYOFF__         # the prompt value that is the payoff
init_aspiration = __INIT__       # None: each agent's first payoff
adaptation_rate = __RATE__
utility_names = __UTILITIES__    # {option: prompt value}, for the best option when unsatisfied
corrections_file = __CORRECTIONS__
seed = __SEED__
tolerance = __TOLERANCE__        # how close two numbers must be to agree

results = Path(globals().get("results_dir", "."))
calls_dir = results / "llm"

def model_folder(start):
    for d in [start, *start.parents]:
        if (d / "logos-llm.toml").exists():
            return d
    return None

def read_settings(folder):
    if folder is None:
        return {}
    try:
        import tomllib
        return tomllib.loads((folder / "logos-llm.toml").read_text(encoding="utf-8"))
    except Exception as e:
        print(f"logos-llm.toml can't be read ({e}); states won't be read from the prompts.")
        return {}

def last_user_text(request):
    msgs = request.get("messages") if isinstance(request, dict) else None
    for m in reversed(msgs or []):
        if m.get("role") == "user":
            c = m.get("content")
            if isinstance(c, list):
                return "".join(b.get("text", "") for b in c if isinstance(b, dict))
            return str(c or "")
    return ""

def parse_choice(reply, options):
    t = (reply or "").strip().lower()
    exact = [o for o in options if o.lower() == t.strip(" .\"'")]
    if exact:
        return exact[0]
    found = [o for o in options if re.search(r"\b" + re.escape(o.lower()) + r"\b", t)]
    return found[0] if len(found) == 1 else None

def parse_number(reply):
    m = re.search(r"[-+]?\d+(?:\.\d+)?", reply or "")
    return float(m.group(0)) if m else None

def state_reader(template):
    """A function reading a prompt's [reporter] values back from the prompt it filled."""
    names = re.findall(r"\[([^\[\]]+)\]", template or "")
    if not names:
        return lambda text: {}
    pattern = ""
    for i, part in enumerate(re.split(r"\[[^\[\]]+\]", template)):
        pattern += re.escape(part)
        if i < len(names):
            pattern += "(.*?)"
    rx = re.compile(pattern + r"(?=\n\n|\Z)", re.S)
    def read(text):
        m = rx.match(text)
        if not m:
            return {}
        out = {}
        for n, v in zip(names, m.groups()):
            try:
                out[n] = float(v)
            except ValueError:
                out[n] = v.strip()
        return out
    return read

def agent_settings(settings, kind):
    agents = settings.get("agents", {})
    return agents.get(kind) or agents.get("default") or {}

def decisions_of(settings):
    """One decision per run, agent and step: the last call whose reply could be read (the bridge
    retries until one can)."""
    found = {}
    readers = {}
    for f in sorted(calls_dir.glob("run-*.jsonl")):
        for line in f.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            c = json.loads(line)
            if c.get("error") or c.get("status", 200) >= 400 or not c.get("agent"):
                continue
            agent = str(c["agent"])
            kind = agent.rsplit(" ", 1)[0] if " " in agent else agent
            if agent_kind and kind != agent_kind:
                continue
            text = last_user_text(c.get("request"))
            m = re.search(r"Answer with exactly one of: (.*)\.\s*$", text)
            if m:
                options = [o.strip() for o in m.group(1).split(",")]
                value = parse_choice(c.get("text"), options)
            elif re.search(r"Answer with one number", text):
                options, value = None, parse_number(c.get("text"))
            else:
                continue
            if value is None:
                continue
            if kind not in readers:
                readers[kind] = state_reader(agent_settings(settings, kind).get("prompt", ""))
            step = c.get("step")
            try:
                step = float(step)
            except (TypeError, ValueError):
                pass
            found[(c["run"], agent, step)] = {
                "run": c["run"], "agent": agent, "step": step, "seq": c.get("seq", 0),
                "decision": value, "options": options, "state": readers[kind](text),
            }
    return sorted(found.values(), key=lambda d: (d["run"], d["agent"], str(type(d["step"])), d["step"], d["seq"]))

def same(a, b):
    if isinstance(a, float) or isinstance(b, float):
        try:
            return abs(float(a) - float(b)) <= tolerance
        except (TypeError, ValueError):
            return False
    return str(a) == str(b)

def kappa(pairs):
    """Cohen's kappa of (made, baseline) pairs of options; None for numbers or one option only."""
    if not pairs or any(isinstance(a, float) for a, _ in pairs):
        return None
    n = len(pairs)
    po = sum(a == b for a, b in pairs) / n
    labels = {a for a, _ in pairs} | {b for _, b in pairs}
    pe = sum((sum(a == l for a, _ in pairs) / n) * (sum(b == l for _, b in pairs) / n) for l in labels)
    return None if pe >= 1 else (po - pe) / (1 - pe)

def summary(pairs):
    n = len(pairs)
    agree = sum(same(a, b) for a, b in pairs)
    k = kappa(pairs)
    return {"n": n, "agree": agree, "agreement": agree / n if n else None,
            "kappa": None if k is None else round(k, 4)}

def by_run(rows):
    runs = {}
    for r in rows:
        runs.setdefault(str(r[0]), []).append((r[1], r[2]))
    return {run: summary(p) for run, p in runs.items()}

def satisficing(decisions):
    """(run, made, baseline) for every decision after an agent's first, which has no current
    action to keep."""
    rng = random.Random(seed)
    out, skipped = [], 0
    last = {}
    for d in decisions:
        key = (d["run"], d["agent"])
        payoff = d["state"].get(payoff_name)
        if not isinstance(payoff, float) or not d["options"]:
            skipped += 1
            continue
        if key not in last:
            aspiration = payoff if init_aspiration is None else float(init_aspiration)
            last[key] = {"action": d["decision"], "aspiration": aspiration}
            continue
        s = last[key]
        s["aspiration"] = (1 - adaptation_rate) * s["aspiration"] + adaptation_rate * payoff
        if payoff >= s["aspiration"]:
            rule = s["action"]
        else:
            utilities = {o: d["state"].get(n) for o, n in utility_names.items() if o in d["options"]}
            utilities = {o: u for o, u in utilities.items() if isinstance(u, float)}
            best = max(utilities, key=utilities.get) if utilities else None
            rule = best if best is not None and utilities[best] >= s["aspiration"] else rng.choice(d["options"])
        out.append((d["run"], d["decision"], rule))
        s["action"] = d["decision"]
    return out, skipped

def human(decisions, folder):
    path = Path(corrections_file)
    if not path.is_absolute():
        path = (folder or results) / path
    if not path.exists():
        return None, path, 0
    fixes = {}
    with path.open(encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            step = row.get("step", "")
            try:
                step = float(step)
            except ValueError:
                pass
            fixes[(int(row["run"]), row["agent"].strip(), step)] = row["decision"].strip()
    out, used = [], 0
    for d in decisions:
        coded = fixes.get((d["run"], d["agent"], d["step"]))
        if coded is None:
            coded = d["decision"]
        else:
            used += 1
            if isinstance(d["decision"], float):
                coded = float(coded)
        out.append((d["run"], d["decision"], coded))
    return out, path, used

folder = model_folder(results)
settings = read_settings(folder)
decisions = decisions_of(settings) if calls_dir.is_dir() else []
if not decisions:
    print(f"No recorded decisions in {calls_dir}: record the experiment's language model calls "
          "(Record calls in the experiment's settings), with agents that answer with a choice or a number.")
else:
    baselines = []
    rule, skipped = satisficing(decisions)
    if rule:
        baselines.append({
            "baseline": "satisficing", "kind": "rule",
            "description": f"Satisficing (Simon 1955) replayed on the recorded states: payoff {payoff_name}, "
                           f"aspiration from {'the first payoff' if init_aspiration is None else init_aspiration}, "
                           f"adaptation rate {adaptation_rate}, seed {seed}",
            **summary([(a, b) for _, a, b in rule]), "byRun": by_run(rule),
        })
    else:
        print(f"Satisficing can't be replayed: no decision's prompt has the payoff {payoff_name!r} "
              f"({skipped} decisions without it). Name a value from the prompt in logos-llm.toml.")
    coded, path, used = human(decisions, folder)
    if coded is None:
        print(f"No human coding: {path} doesn't exist (columns run, agent, step, decision).")
    else:
        baselines.append({
            "baseline": "human coding", "kind": "human", "file": path.name, "corrections": used,
            "description": f"{path.name}: {used} decision{'' if used == 1 else 's'} corrected; the others count as coded as made",
            **summary([(a, b) for _, a, b in coded]), "byRun": by_run(coded),
        })
    record = {
        "format": 1, "written": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
        "source": "the recorded calls in llm/, read without calling a provider",
        "agentType": agent_kind or None, "decisions": len(decisions), "baselines": baselines,
    }
    (calls_dir / "agreement.json").write_text(json.dumps(record, indent=2), encoding="utf-8")
    for b in baselines:
        k = "n/a (numbers)" if b["kappa"] is None else f"{b['kappa']:.2f}"
        print(f"{b['baseline']}: {b['agree']} of {b['n']} decisions agree ({b['agreement']:.0%}), "
              f"Cohen's kappa {k}. {b['description']}.")
    print(f"Written to {calls_dir / 'agreement.json'}.")
    if baselines:
        fig, ax = plt.subplots(figsize=(7.5, 0.9 + 0.7 * len(baselines)))
        names = [f"{b['baseline']} (n={b['n']})" for b in baselines]
        ax.barh(names, [b["agreement"] for b in baselines], color="#4c78a8", label="agreement")
        ax.barh(names, [b["kappa"] or 0 for b in baselines], height=0.3, color="#f58518", label="Cohen's kappa")
        ax.set_xlim(min(0, *[b["kappa"] or 0 for b in baselines]), 1)
        ax.set_xlabel("share of decisions / kappa"); ax.legend(loc="upper left", bbox_to_anchor=(1.01, 1))
        ax.set_title("Language model decisions against each baseline")
        plt.tight_layout(); plt.show()
