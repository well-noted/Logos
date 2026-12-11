"""Make the Info tab's pictures from seeded NetLogo 7.0.4 runs (headless; export-view), and a chart of the
claims' runs.

    python tools/make_pictures.py WORK-DIR [CLAIMS-DIR]

WORK-DIR holds the frames and logs (any scratch folder; it is emptied first). Writes to info/:
  round.gif          one proposer, one round, seed 1, ballots shown on the dots, every tick to tick 40;
  duel.gif           two proposers with unlucky-timing? on, seed 1, every second tick to tick 160;
  leader.png         three proposers, stable-leader? and unlucky-timing? on, seed 1, tick 60;
  minority-cut.png   the minority cut, seed 1, tick 300 (cut) and minority-healed.png at tick 700;
  amnesia.png        the amnesia scenario with acceptors-forget? on, seed 1, tick 300;
  claims-chart.png   from CLAIMS-DIR's tables (tests/check_claims.py), if given.
Needs NetLogo 7.0.4 (tools/nlrun.py), Pillow, and matplotlib for the chart.
"""
import csv
import pathlib
import shutil
import sys
from xml.sax.saxutils import escape

from PIL import Image, ImageDraw, ImageFont

here = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(here / "tools"))
import nlrun  # noqa: E402
from build_model import DEFAULTS, value  # noqa: E402

INFO = here / "info"


def experiment(name, go, ticks, **over):
    settings = dict(DEFAULTS)
    settings["seed"] = 1
    for k, v in over.items():
        settings[k.replace("Q", "?").replace("_", "-")] = v
    cs = "".join(f'    <enumeratedValueSet variable="{k}"><value value="{value(v)}"/></enumeratedValueSet>\n'
                 for k, v in settings.items())
    return (
        f'  <experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="{ticks}">\n'
        f"  <setup>setup</setup>\n  <go>{escape(go)}</go>\n  <metrics><metric>values-chosen</metric></metrics>\n"
        f"  <constants>\n{cs}  </constants>\n  </experiment>\n"
    )


def font(size):
    for name in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()


def gif(work, name, title, hold=2500, ms=110):
    log = {}
    for line in (work / f"{name}.log").read_text(encoding="utf-8").splitlines():
        t, chosen, ballot, values = line.split(";")
        log[int(t)] = (chosen, ballot, values)
    frames = []
    f = font(15)
    for png in sorted(work.glob(f"{name}-*.png")):
        t = int(png.stem.split("-")[1]) - 10000
        im = Image.open(png).convert("RGB").resize((440, 440), Image.LANCZOS)
        chosen, ballot, values = log[t]
        canvas = Image.new("RGB", (440, 492), (24, 24, 28))
        canvas.paste(im, (0, 52))
        d = ImageDraw.Draw(canvas)
        d.text((10, 6), f"{title}   tick {t}", fill=(230, 230, 230), font=f)
        color = (140, 220, 140) if chosen != "nothing yet" else (255, 180, 120)
        d.text((10, 28), f"chosen: {chosen}    highest ballot {ballot}", fill=color, font=f)
        frames.append(canvas.quantize(colors=96, method=Image.MEDIANCUT, dither=Image.NONE))
    out = INFO / f"{name}.gif"
    durations = [ms] * len(frames)
    durations[-1] = hold
    frames[0].save(out, save_all=True, append_images=frames[1:], duration=durations, loop=0, optimize=True)
    print("wrote", out, len(frames), "frames", out.stat().st_size, "bytes")


def chart(claims):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    def load(name):
        with open(claims / f"{name}.csv", encoding="utf-8", newline="") as fh:
            rows = list(csv.reader(fh))
        h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
        return [dict(zip(rows[h], r)) for r in rows[h + 1:] if r and r[0].isdigit()]

    sets = [("Two proposers,\nunlucky network", "p2-duel-unlucky", "#c0392b"),
            ("Two proposers,\nordinary network", "p3-duel-natural", "#2f6db5"),
            ("Stable leader,\nunlucky network", "p4-leader-unlucky", "#2a9d5c")]
    fig, axes = plt.subplots(1, 2, figsize=(8.4, 3.6), dpi=110)
    for i, (label, name, color) in enumerate(sets):
        rows = load(name)
        dec = [int(float(r["decision-tick"])) for r in rows]
        rounds = [int(float(r["max-round"])) for r in rows]
        xs = [i + (j - 9.5) * 0.025 for j in range(len(rows))]
        shown = [d if d >= 0 else 2000 for d in dec]
        axes[0].scatter(xs, shown, s=22, color=color, alpha=0.85, marker="o" if min(dec) >= 0 else "x")
        axes[1].scatter(xs, rounds, s=22, color=color, alpha=0.85)
    axes[0].set_title("Tick of the decision\n(x at 2000 = no decision in 2000 ticks)", fontsize=10)
    axes[1].set_title("Highest ballot round reached", fontsize=10)
    axes[0].set_yscale("log")
    axes[1].set_yscale("log")
    for ax in axes:
        ax.set_xticks(range(3), [s[0] for s in sets], fontsize=8)
        ax.set_xlim(-0.6, 2.6)
        ax.grid(axis="y", color="#dddddd")
        for s in ("top", "right"):
            ax.spines[s].set_visible(False)
    fig.text(0.5, 0.01, "20 seeds each, 2000 ticks; a dot is one seed", ha="center", fontsize=8, color="#555555")
    fig.tight_layout(rect=(0, 0.05, 1, 1))
    out = INFO / "claims-chart.png"
    fig.savefig(out)
    print("wrote", out)


def main():
    work = pathlib.Path(sys.argv[1]).resolve()
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    INFO.mkdir(exist_ok=True)
    D = work.as_posix()

    def frames(name, step=1):
        return (f'go if ticks mod {step} = 0 [ export-view (word "{D}/{name}-" (10000 + ticks) ".png") '
                f'file-open "{D}/{name}.log" file-print (word ticks ";" chosen-text ";" highest-ballot ";" values-chosen) file-close ]')

    def still(name, t):
        return f'go if ticks = {t} [ export-view "{D}/{name}.png" ]'

    xml = (
        experiment("round", frames("round"), 40, num_proposers=1, show_ballots_on_dotsQ=True, delay_chance=0)
        + experiment("duel", frames("duel", 2), 160, num_proposers=2, unlucky_timingQ=True, show_ballots_on_dotsQ=True)
        + experiment("leader", still("leader", 60), 61, num_proposers=3, stable_leaderQ=True, unlucky_timingQ=True)
        + experiment("minority-cut", still("minority-cut", 300), 301, scenario="minority cut")
        + experiment("minority-healed", still("minority-healed", 700), 701, scenario="minority cut")
        + experiment("amnesia", still("amnesia", 300), 301, scenario="amnesia", acceptors_forgetQ=True)
    )
    setup = work / "pictures.xml"
    setup.write_text('<?xml version="1.0" encoding="utf-8"?>\n<experiments>\n' + xml + "</experiments>\n", encoding="utf-8")
    model = str(here / "paxos.nlogox")
    for name in ("round", "duel", "leader", "minority-cut", "minority-healed", "amnesia"):
        r = nlrun.run(model, name, str(work / f"{name}.csv"), str(setup))
        if r.returncode != 0:
            sys.exit(f"{name}: NetLogo failed\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")
    gif(work, "round", "One proposer, one round", ms=180)
    gif(work, "duel", "Two proposers, unlucky network", ms=150)
    for name in ("leader", "minority-cut", "minority-healed", "amnesia"):
        shutil.copyfile(work / f"{name}.png", INFO / f"{name}.png")
    if len(sys.argv) > 2:
        chart(pathlib.Path(sys.argv[2]))


if __name__ == "__main__":
    main()
