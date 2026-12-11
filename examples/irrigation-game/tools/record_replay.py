"""Record a game with model players on Logos's native engine against the stand-in decision API, then
replay it with the API shut down, and compare the two tables value by value.

    python tools/record_replay.py PATH-TO-logos.exe [games] [rounds]

Run by hand (it needs a Logos build and no network beyond 127.0.0.1). The folder the games run in is a
temporary copy of the model with the hook's address pointed at the stand-in.
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import nlrun  # noqa: E402
import stand_in_decider  # noqa: E402

FILES = ["irrigation-game.nlogox", "behavior.nls", "logos-llm.nls", "logos_llm.py", "logos-llm.toml"]


def main():
    logos = sys.argv[1]
    games = int(sys.argv[2]) if len(sys.argv) > 2 else 3
    rounds = int(sys.argv[3]) if len(sys.argv) > 3 else 3
    work = tempfile.mkdtemp(prefix="record_replay_")
    folder = os.path.join(work, "model")
    os.makedirs(folder)
    for f in FILES:
        shutil.copyfile(os.path.join(ROOT, f), os.path.join(folder, f))
    server, calls = stand_in_decider.serve()
    port = server.server_address[1]
    toml = open(os.path.join(folder, "logos-llm.toml"), encoding="utf-8").read()
    toml = re.sub(r'(?m)^provider = "jev"$', f'provider = "jev"\naddress = "http://127.0.0.1:{port}"', toml)
    open(os.path.join(folder, "logos-llm.toml"), "w", encoding="utf-8").write(toml)
    os.environ["JEV_API_KEY"] = "not-a-real-key"  # the stand-in ignores it
    setup = os.path.join(work, "model.xml")
    open(setup, "w", encoding="utf-8").write(
        '<?xml version="1.0" encoding="utf-8"?>\n<experiments>\n'
        f'  <experiment name="model-game" repetitions="{games}" sequentialRunOrder="true" runMetricsEveryStep="false">\n'
        f"  <setup>{nlrun.wrap_setup('random-seed (7 + behaviorspace-run-number) setup')}</setup>\n  <go>{nlrun.wrap_go('go')}</go>\n  <exitCondition>game-over?</exitCondition>\n"
        "  <metrics>\n    <metric>total-earned-by-position</metric>\n    <metric>round-infra</metric>\n  </metrics>\n"
        f'  <constants>\n    <enumeratedValueSet variable="scenario"><value value="&quot;model&quot;"/></enumeratedValueSet>\n'
        f'    <enumeratedValueSet variable="num-rounds"><value value="{rounds}"/></enumeratedValueSet>\n'
        '    <enumeratedValueSet variable="show-view?"><value value="false"/></enumeratedValueSet>\n'
        "  </constants>\n  </experiment>\n</experiments>\n")
    rec = os.path.join(work, "recorded")
    run = subprocess.run([logos, "run", "model-game", folder, "--setup-file", setup, "--engine", "native", "--record-llm", "--out", rec],
                         capture_output=True, text=True, timeout=1800)
    print(run.stdout[-1500:], run.stderr[-1500:])
    print("calls made to the stand-in while recording:", len(calls), "(expected", games * rounds * 5 * 2, ")")
    netlogo_table = None
    if run.returncode == 0 and os.path.exists(nlrun.java) and os.path.isdir(nlrun.base):
        # the same games in NetLogo 7.0.4 (its py extension and the bridge), against the same live stand-in
        netlogo_table = os.path.join(work, "netlogo.csv")
        r = nlrun.run(os.path.join(folder, "irrigation-game.nlogox"), "model-game", netlogo_table, setup, timeout=1800)
        # a game ends itself (game-over?), so only errors and the exit code are checked
        why = nlrun.failure(r, netlogo_table, check_ticks=False)
        if why:
            print("NetLogo run failed:", why, r.stdout[-800:], r.stderr[-800:])
            netlogo_table = None
    server.shutdown()
    server.server_close()
    if run.returncode != 0:
        sys.exit("recording failed")
    rep = os.path.join(work, "replayed")
    run = subprocess.run([logos, "run", "--replay", rec, "--out", rep], capture_output=True, text=True, timeout=1800)
    print(run.stdout[-1500:], run.stderr[-1500:])
    if run.returncode != 0:
        sys.exit("replay failed")
    same = subprocess.run([sys.executable, os.path.join(HERE, "same_numbers.py"), os.path.join(rec, "table.csv"), os.path.join(rep, "table.csv")],
                          capture_output=True, text=True)
    print(same.stdout.strip())
    if same.returncode != 0:
        sys.exit("the replay differs from the recording")
    if netlogo_table:
        same = subprocess.run([sys.executable, os.path.join(HERE, "same_numbers.py"), netlogo_table, os.path.join(rec, "table.csv")],
                              capture_output=True, text=True)
        print("NetLogo 7.0.4 against the native recording:", same.stdout.strip())
    print("folder:", work)


main()
