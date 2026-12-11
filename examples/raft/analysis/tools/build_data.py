"""Copy the claim-run tables into analysis/data/ and write one .dictionary.toml beside each.

Run from anywhere:  python examples/raft/analysis/tools/build_data.py
Source: the run records (BehaviorSpace tables, NetLogo 7.0.4, run 2026-11-15).
"""
import csv
import pathlib
import shutil

root = pathlib.Path(__file__).resolve().parents[4]
src = root / "research" / "raft" / "runs"
dst = pathlib.Path(__file__).resolve().parents[1] / "data"
dst.mkdir(exist_ok=True)

FILES = {
    "r1-stress": "Stress set R1: 5 servers, 20% of messages lost, 30% delayed, random crashes at 0.05% per server per tick (crash-chance 0.0005), 5000 ticks, seeds 1 to 20.",
    "r1b-heavy": "Stress set R1b: the same, with random crashes at 0.2% per server per tick (crash-chance 0.002), 5000 ticks, seeds 1 to 20.",
    "r1c-leader": "Stress set R1c: the R1 settings plus leader-crash-chance 0.1 (the leader may crash in the middle of sending a plan), 5000 ticks, seeds 1 to 20.",
    "r4a-fixed": "Scenario leader crash with fixed timeouts (randomized-timeouts? off), delay-chance 0, 2500 ticks, seeds 1 to 20.",
    "r4b-random": "Scenario leader crash with random timeouts of 100 to 200 ticks, delay-chance 0, 2500 ticks, seeds 1 to 20.",
    "r4c-narrow": "Scenario leader crash with a narrow random range of 100 to 105 ticks, delay-chance 0, 2500 ticks, seeds 1 to 20.",
    "r5-minority": "Scenario minority leader (cut at tick 400, healed at 1000), 1600 ticks, seeds 1 to 20.",
    "r6-fig8-kept": "Scenario figure 8 with the commit rule kept (count-old-terms? off), 1500 ticks, seeds 1 to 20.",
    "r6-fig8-broken": "Scenario figure 8 with the commit rule broken on purpose (count-old-terms? on), 1500 ticks, seeds 1 to 20.",
    "r6-fig8e-kept": "Scenario figure 8 (e) with the commit rule kept, 1500 ticks, seeds 1 to 20.",
    "r7-stale-kept": "Scenario stale candidate with the election restriction kept (vote-for-any-log? off), 1600 ticks, seeds 1 to 20.",
    "r7-stale-broken": "Scenario stale candidate with the election restriction broken on purpose (vote-for-any-log? on), 1600 ticks, seeds 1 to 20.",
    "determinism-r1": "The R1 stress set, seeds 1 to 3.",
    "determinism-r5": "The minority leader set, seeds 1 to 3.",
    "determinism-r6": "The figure 8 set with the commit rule broken on purpose, seeds 1 to 3.",
}

COLS = {
    "[run number]": "Run index within the experiment",
    "num-servers": "Setting: number of servers (phones)",
    "randomized-timeouts?": "Setting: whether election timeouts are drawn at random from the range",
    "election-timeout-min": "Setting: shortest election timeout, in ticks",
    "election-timeout-max": "Setting: longest election timeout, in ticks",
    "heartbeat-every": "Setting: ticks between a leader's messages",
    "new-plan-every": "Setting: ticks between new plans handed to the leader (0 for none)",
    "drop-chance": "Setting: chance that a message is lost",
    "delay-chance": "Setting: chance that a message is delayed",
    "crash-chance": "Setting: chance per server per tick of a random crash",
    "down-ticks": "Setting: ticks a crashed server stays down",
    "leader-crash-chance": "Setting: chance that a leader crashes in the middle of sending a new plan",
    "minority-size": "Setting: servers on the small side of a cut",
    "scenario": "Setting: the scripted scenario (none, leader crash, minority leader, figure 8, figure 8 (e), stale candidate)",
    "count-old-terms?": "Setting: broken-on-purpose switch for the commit rule (on = a leader counts copies of older-term plans)",
    "vote-for-any-log?": "Setting: broken-on-purpose switch for the election restriction (on = vote for any candidate)",
    "show-terms-on-dots?": "Setting: display only",
    "link-delay": "Setting: ticks a message takes along a link",
    "max-extra-delay": "Setting: most extra ticks a delayed message waits",
    "max-batch": "Setting: most plans in one append message",
    "crash-at": "Setting: tick of the scripted crash",
    "cut-at": "Setting: tick of the scripted cut",
    "heal-at": "Setting: tick the cut is healed",
    "restart-at": "Setting: tick of the scripted restart",
    "seed": "Random seed (1 to 20; 1 to 3 in the determinism files)",
    "[step]": "Ticks run",
    "max-leaders-in-term": "Most leaders seen in any one term (safety property: at most 1)",
    "terms-with-leader": "Terms that had a leader",
    "highest-term": "Highest term reached by any server",
    "elections-held": "Terms in which some server stood for election",
    "split-terms": "Terms someone stood in that ended with no leader (a later term had begun)",
    "committed-count": "Plans committed by a leader",
    "lm-violations": "Log matching violations (referee count; safety property: 0)",
    "lao-violations": "Leader append-only violations (referee count; safety property: 0)",
    "lc-violations": "Leader completeness violations (referee count; safety property: 0)",
    "commit-conflicts": "Times a leader committed a plan different from one already committed at that index (safety property: 0)",
    "applied-conflicts": "Times a server carried out a plan different from one already carried out at that index (safety property: 0)",
    "refused-appends": "Append messages refused because the follower's list did not match",
    "overwritten": "Entries removed from a follower's list and replaced by a leader's",
    "leader-changes": "Leaders that took over after the first commit",
    "first-commit-tick": "Tick of the first commit (-1 if none)",
    "ticks-without-leader": "Ticks with no leader that could reach a majority",
    "crash-tick": "Tick the leader was crashed in a leader crash scenario (-1 if none)",
    "crash-term": "Term of the leader that crashed (-1 if none)",
    "new-leader-tick": "Tick a new leader appeared after the crash (-1 if none)",
    "downtime": "new-leader-tick minus crash-tick (-1 if there was no new leader)",
    "leader-at-cut?": "Whether there was a leader when the cut came (minority leader scenario)",
    "old-ci-cut": "The old leader's commit index at the cut (-1 outside the scenario)",
    "old-ci-heal": "The old leader's commit index at the heal (-1 outside the scenario)",
    "minority-committed?": "Whether any plan given to the old leader during the cut was ever committed",
    "length minority-plans": "Plans handed to the old leader during the cut",
    "cut-committed": "Plans committed (by any leader) at the cut (-1 outside the scenario)",
    "heal-committed": "Plans committed at the heal (-1 outside the scenario)",
    "new-side-leader-tick": "Tick the majority side had a new leader (-1 outside the scenario)",
    "two-leaders?": "Whether two servers held the leader role at once, in different terms",
    "converge-tick": "Tick after the heal when the old leader was a follower and every up server's list began with the current leader's committed plans (-1 outside the scenario)",
    "old-leader-role": "The old leader's role at the end",
    "x-plan": "Figure 8: the number of the term-2 plan at index 2 (0 outside the scenario)",
    "x-majority-tick": "Figure 8: first tick the term-2 plan was on a majority of lists (-1 if never)",
    "x-lost-tick": "Figure 8: tick it was lost from a majority again (-1 if never)",
    "x-committed-everywhere?": "Figure 8 (e): whether the term-2 plan was committed and on every server at the end",
    "late-s5-led?": "Figure 8: whether server 5 became leader after S1's crash",
    "phase": "Scenario script phase at the end",
    "stale-who": "Stale candidate: number of the server that was cut off alone (0 outside the scenario)",
    "term-at-heal": "Stale candidate: the highest term among the other servers at the heal (-1 outside the scenario)",
    "after-heal-leader?": "Stale candidate: whether a leader appeared after the heal",
    "stale-led?": "Stale candidate: whether the stale server became leader while missing committed plans",
    "leader-crashes": "Leader crashes in the middle of sending a plan",
    "plans-offered": "Plans handed to a leader",
    "msgs-sent": "Messages sent",
    "messages-lost": "Messages sent that were neither delivered nor still in flight",
    "server-states": "Every server's final state: name, term, vote, role, list, commit index, carried-out plans, up",
    "rng-probe": "Two floats and one integer drawn from the random generator at the end, used to compare runs exactly",
}

for name in FILES:
    names = [f"{name}-1", f"{name}-2"] if name.startswith("determinism") else [name]
    for n in names:
        shutil.copyfile(src / f"{n}.csv", dst / f"{n}.csv")
        what = FILES[name]
        if name.startswith("determinism"):
            what = f"Repeat {n[-1]} of two repeats of: " + what[0].lower() + what[1:]
        rows = list(csv.reader((dst / f"{n}.csv").open(encoding="utf-8", newline="")))
        h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
        cols = rows[h]
        miss = [c for c in cols if c not in COLS]
        assert not miss, (n, miss)
        out = [
            f"# Data dictionary for {n}.csv", "[file]", f'name = "{n}.csv"', f'what = "{what}"',
            'source = "BehaviorSpace headless runs of raft.nlogox in NetLogo 7.0.4 (run 2026-11-15)."',
            f'made_by = "tests/check_claims.py; copied unchanged from the run records"',
            'license = "GPL-3.0-or-later, same as the model (Copyright 2026 Thomas Tuoti). No outside data."',
            'format = "NetLogo BehaviorSpace table, version 2.0: six header lines, then a quoted CSV table whose header row starts with [run number]."',
            "", "[columns]",
        ]
        out += [f'"{c}" = "{COLS[c]}"' for c in cols]
        (dst / f"{n}.dictionary.toml").write_text("\n".join(out) + "\n", encoding="utf-8")
print(len(list(dst.glob("*.csv"))), "tables")
