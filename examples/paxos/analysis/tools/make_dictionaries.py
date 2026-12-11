"""Write one .dictionary.toml beside each CSV in analysis/data/ (the CSVs are the model's saved BehaviorSpace tables)."""
import pathlib

data = pathlib.Path(__file__).resolve().parents[1] / "data"

DEFAULTS = ("5 acceptors, 2 learners, link-delay 5, delay-chance 0.2, max-extra-delay 10, drop-chance 0, "
            "retry-timeout 60, start-spread 10, leader-timeout 40, heartbeat-every 10, no scripted scenario")
SETS = {
    "p1-stress": ("Claim set P1, never two values under faults: 3 proposers, no leader, drop-chance 0.2, delay-chance 0.3, "
                  "crash-chance 0.002, down-ticks 50; seeds 1 to 20, 3000 ticks.", True),
    "p2-duel-unlucky": ("Claim set P2, the unlucky duel: 2 proposers, no leader, unlucky-timing? on; seeds 1 to 20, 2000 ticks.", True),
    "p3-duel-natural": ("Claim set P3, an ordinary duel: 2 proposers, no leader, unlucky-timing? off; seeds 1 to 20, 2000 ticks.", True),
    "p4-leader-unlucky": ("Claim set P4, a stable leader against the unlucky network: 3 proposers, stable-leader? on, "
                          "unlucky-timing? on; seeds 1 to 20, 2000 ticks.", True),
    "p5-no-majority": ("Claim set P5, no live majority: scenario 'no majority' (3 of 5 acceptors down until tick 1000), "
                       "1 proposer; seeds 1 to 20, 1500 ticks.", True),
    "p6-minority-cut": ("Claim set P6, the minority cut: scenario 'minority cut' (cut from the start, heal at tick 600), "
                        "2 proposers, no leader; seeds 1 to 20, 1200 ticks.", True),
    "p7-amnesia-off": ("Claim set P7, memory kept: scenario 'amnesia', 2 proposers, acceptors-forget? off; seeds 1 to 20, 600 ticks.", True),
    "p7-amnesia-on": ("Claim set P7, memory lost: scenario 'amnesia', 2 proposers, acceptors-forget? on; seeds 1 to 20, 600 ticks.", True),
    "determinism-p1-1": ("Determinism check, first of two identical repeats of the P1 settings; seeds 1 to 3, 3000 ticks.", False),
    "determinism-p1-2": ("Determinism check, second of two identical repeats of the P1 settings; seeds 1 to 3, 3000 ticks.", False),
    "determinism-p2-1": ("Determinism check, first of two identical repeats of the P2 settings; seeds 1 to 3, 2000 ticks.", False),
    "determinism-p2-2": ("Determinism check, second of two identical repeats of the P2 settings; seeds 1 to 3, 2000 ticks.", False),
    "determinism-p6-1": ("Determinism check, first of two identical repeats of the P6 settings; seeds 1 to 3, 1200 ticks.", False),
    "determinism-p6-2": ("Determinism check, second of two identical repeats of the P6 settings; seeds 1 to 3, 1200 ticks.", False),
}

COLUMNS = {
    "[run number]": "Run index within the experiment",
    "num-proposers": "Setting: number of proposers",
    "num-acceptors": "Setting: number of acceptors",
    "num-learners": "Setting: number of learners",
    "stable-leader?": "Setting: only the leader proposer tries (true or false)",
    "scenario": "Setting: scripted scenario (none, no majority, minority cut, leader crash, amnesia)",
    "show-ballots-on-dots?": "Setting: draw each message's ballot on its dot",
    "drop-chance": "Setting: chance that a message is lost",
    "delay-chance": "Setting: chance that a message is late",
    "crash-chance": "Setting: chance per tick that a machine crashes",
    "down-ticks": "Setting: ticks a crashed machine stays down",
    "unlucky-timing?": "Setting: the adversarial but legal schedule that holds accepts while a rival is mid-ballot",
    "acceptors-forget?": "Setting: a restarted acceptor wipes its ledger (breaks the storage rule on purpose)",
    "minority-size": "Setting: acceptors cut off by the minority cut",
    "link-delay": "Setting: ticks per hop",
    "max-extra-delay": "Setting: most extra ticks a late message takes",
    "retry-timeout": "Setting: ticks a proposer waits before trying a higher ballot",
    "leader-timeout": "Setting: ticks of silence before a proposer leads",
    "heartbeat-every": "Setting: ticks between heartbeats",
    "start-spread": "Setting: how far apart the proposers start (ticks)",
    "restart-at": "Setting: tick at which the 'no majority' scenario brings one acceptor back",
    "heal-at": "Setting: tick at which the 'minority cut' scenario heals the network",
    "crash-at": "Setting: tick at which the 'leader crash' scenario crashes the leader",
    "seed": "Random seed (1 to 20, or 1 to 3 in the determinism tables)",
    "[step]": "Ticks run",
    "decision-tick": "Tick at which the first ballot was chosen; -1 if none",
    "values-chosen": "Distinct values chosen (the referee's count; never above 1 in real Paxos)",
    "length chosen-ballots": "Number of ballots chosen",
    "chosen-list": "List of chosen ballots, each [ballot value tick], e.g. [2A tacos 31]",
    "learner-mismatches": "Learners that learned a value different from a chosen one",
    "max-round": "Highest ballot round any proposer reached",
    "snap-round": "Highest round at tick restart-at ('no majority' scenario); -1 otherwise",
    "rounds-started": "Ballots (rounds) started by all proposers",
    "rounds-started-by": "Rounds started by proposers A, B and C",
    "rounds-won": "Rounds that reached a majority of accepted replies, for A, B and C",
    "b-chosen-before-heal?": "Whether one of B's ballots was chosen before the heal (minority cut)",
    "a-value-chosen-before-heal?": "Whether A's value was chosen before the heal (minority cut)",
    "b-value-chosen?": "Whether B's own value (pho) was ever chosen (minority cut)",
    "small-learner-learned": "What the last learner (on the cut-off side) learned; empty if nothing",
    "small-learner-tick": "Tick at which it learned it; -1 if never",
    "msgs-sent": "Messages sent",
    "messages-lost": "Messages lost",
    "machine-states": "Every machine's final state: proposers, acceptors (promised, accepted ballot, value, up) and learners",
    "rng-probe": "Two random floats and a random integer drawn at the end, to show the generator was in the same state",
}

for f in sorted(data.glob("*.csv")):
    what, claim = SETS[f.stem]
    lines = [
        f"# Data dictionary for {f.name}",
        "[file]",
        f'name = "{f.name}"',
        f'what = "{what} Every other setting is at its default ({DEFAULTS}). One row per run."',
        'source = "BehaviorSpace headless runs of paxos.nlogox in NetLogo 7.0.4 (run 2026-11-15)."',
        f'made_by = "tests/check_claims.py; copied unchanged from the run records"',
        'license = "GPL-3.0-or-later, same as the model (Copyright 2026 Thomas Tuoti). No outside data."',
        'format = "NetLogo BehaviorSpace table, version 2.0: six header lines, then a quoted CSV table whose header row starts with [run number]."',
        "",
        "[columns]",
    ]
    header = next(l for l in f.read_text(encoding="utf-8").splitlines() if l.startswith('"[run number]"'))
    for c in [c.strip('"') for c in header.split('","')]:
        lines.append(f'"{c}" = "{COLUMNS[c.strip(chr(34))]}"')
    f.with_suffix(".dictionary.toml").write_text("\n".join(lines) + "\n", encoding="utf-8")
print("wrote", len(list(data.glob("*.dictionary.toml"))), "dictionaries")
