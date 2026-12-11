"""Make the Info tab's pictures from seeded NetLogo 7.0.4 runs (headless; export-view), and a chart of the
claims' runs.

    python tools/make_pictures.py WORK-DIR [CLAIMS-DIR]

WORK-DIR holds the frames and logs (any scratch folder; it is emptied first). Writes to info/:
  election.gif      seed 1, the first election and the first plans, every second tick from tick 96 to 300;
  split.gif         scenario leader crash with randomized-timeouts? off and delay-chance 0, seed 1, every sixth
                    tick from 380 to 1100: every vote splits;
  fig8.gif          scenario figure 8, seed 1, every third tick to tick 420;
  fig8-panels.png   four stills of the same run, at the ends of the paper's panels (a) to (d);
  fig8-broken.png   the same scenario with count-old-terms? on, seed 1, tick 700;
  minority.png      scenario minority leader, seed 1, tick 800 (during the cut), and minority-healed.png at 1150;
  stale.png         scenario stale candidate with vote-for-any-log? on, seed 1, tick 1200;
  claims-chart.png  from CLAIMS-DIR's tables (tests/check_claims.py), if given.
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
W, H = 732, 396  # the view's size in pixels


def experiment(name, go, ticks, **over):
    settings = dict(DEFAULTS)
    settings["seed"] = 1
    for k, v in over.items():
        settings[k.replace("Q", "?").replace("_", "-")] = v
    cs = "".join(f'    <enumeratedValueSet variable="{k}"><value value="{value(v)}"/></enumeratedValueSet>\n'
                 for k, v in settings.items())
    return (
        f'  <experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="{ticks}">\n'
        f"  <setup>setup</setup>\n  <go>{escape(go)}</go>\n  <metrics><metric>ticks</metric></metrics>\n"
        f"  <constants>\n{cs}  </constants>\n  </experiment>\n"
    )


def font(size):
    for name in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()


def read_log(work, name):
    log = {}
    for line in (work / f"{name}.log").read_text(encoding="utf-8").splitlines():
        t, rest = line.split(";", 1)
        log[int(t)] = rest.split(";")
    return log


def frame(png, title, line2, color=(230, 230, 230)):
    im = Image.open(png).convert("RGB")
    canvas = Image.new("RGB", (W, H + 50), (24, 24, 28))
    canvas.paste(im, (0, 50))
    d = ImageDraw.Draw(canvas)
    d.text((10, 5), title, fill=(230, 230, 230), font=font(16))
    d.text((10, 27), line2, fill=color, font=font(15))
    return canvas


def gif(work, name, title, hold=2500, ms=110):
    log = read_log(work, name)
    frames = []
    for png in sorted(work.glob(f"{name}-1????.png")):
        t = int(png.stem.split("-")[-1]) - 10000
        _, _, committed, alarms = log[t][:4]
        color = (255, 120, 120) if alarms != "0" else (150, 220, 150)
        c = frame(png, f"{title}   tick {t}", f"committed plans: {committed}    safety alarms: {alarms}", color)
        frames.append(c.resize((W * 3 // 4, (H + 50) * 3 // 4), Image.LANCZOS)
                      .quantize(colors=96, method=Image.MEDIANCUT, dither=Image.NONE))
    out = INFO / f"{name}.gif"
    durations = [ms] * len(frames)
    durations[-1] = hold
    frames[0].save(out, save_all=True, append_images=frames[1:], duration=durations, loop=0, optimize=True)
    print("wrote", out, len(frames), "frames", out.stat().st_size, "bytes")


def fig8_panels(work):
    """Four stills from the figure 8 run: the last frame of the paper's panels (a), (b) and (c), and (d) once S5
    has overwritten index 2."""
    log = read_log(work, "fig8")
    ts = sorted(log)
    phase = {t: int(log[t][4]) for t in ts}

    def last_in(p):
        return max(t for t in ts if phase[t] == p)

    first10 = min(t for t in ts if phase[t] == 10)
    picks = [("(a) S1 leads term 2; its plan reaches only S2", last_in(4)),
             ("(b) S5 leads term 3, takes a different plan, crashes", last_in(6) if any(phase[t] == 6 for t in ts) else last_in(5)),
             ("(c) S1 leads term 4; the term-2 plan is on 3 of 5", last_in(8)),
             ("(d) S5 leads term 5 and overwrites index 2", min(t for t in ts if t >= first10 + 40))]
    tiles = []
    for caption, t in picks:
        im = Image.open(work / f"fig8-{10000 + t}.png").convert("RGB")
        tile = Image.new("RGB", (W, H + 34), (24, 24, 28))
        tile.paste(im, (0, 34))
        ImageDraw.Draw(tile).text((10, 7), f"{caption}   (tick {t})", fill=(235, 235, 235), font=font(17))
        tiles.append(tile)
    sheet = Image.new("RGB", (2 * W + 10, 2 * (H + 34) + 10), (60, 60, 64))
    for i, tile in enumerate(tiles):
        sheet.paste(tile, ((i % 2) * (W + 10), (i // 2) * (H + 44)))
    sheet = sheet.resize((sheet.width * 2 // 3, sheet.height * 2 // 3), Image.LANCZOS)
    sheet.save(INFO / "fig8-panels.png")
    print("wrote fig8-panels.png at ticks", [t for _, t in picks])


def chart(claims):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt

    def load(name):
        with open(claims / f"{name}.csv", encoding="utf-8", newline="") as fh:
            rows = list(csv.reader(fh))
        h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
        return [dict(zip(rows[h], r)) for r in rows[h + 1:] if r and r[0].isdigit()]

    sets = [("Fixed timeouts\n(100 ticks)", "r4a-fixed", "#c0392b"),
            ("Random,\n100 to 105", "r4c-narrow", "#d68910"),
            ("Random,\n100 to 200", "r4b-random", "#2a9d5c")]
    fig, axes = plt.subplots(1, 2, figsize=(8.4, 3.6), dpi=110)
    for i, (label, name, color) in enumerate(sets):
        rows = load(name)
        xs = [i + (j - 9.5) * 0.025 for j in range(len(rows))]
        down = [int(float(r["downtime"])) for r in rows]
        shown = [d if d >= 0 else 2100 for d in down]
        axes[0].scatter(xs, shown, s=22, color=color, alpha=0.85, marker="x" if min(down) < 0 else "o")
        axes[1].scatter(xs, [int(float(r["split-terms"])) for r in rows], s=22, color=color, alpha=0.85)
    axes[0].set_title("Ticks from the leader's crash to a new leader\n(x at 2100 = none in 2000 ticks)", fontsize=10)
    axes[1].set_title("Split votes (terms with no leader)", fontsize=10)
    axes[0].set_yscale("log")
    for ax in axes:
        ax.set_xticks(range(3), [s[0] for s in sets], fontsize=8)
        ax.set_xlim(-0.6, 2.6)
        ax.grid(axis="y", color="#dddddd")
        for s in ("top", "right"):
            ax.spines[s].set_visible(False)
    fig.text(0.5, 0.01, "Scenario leader crash, delay-chance 0, 20 seeds each; a dot is one seed",
             ha="center", fontsize=8, color="#555555")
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
    # The logging below must not touch the servers at all (an "of", a "with" or a sort over them can draw from the
    # generator), so that each picture shows exactly the run the same seed gives without pictures.

    def frames(name, step, first=0):
        return (f'go if ticks mod {step} = 0 and ticks >= {first} [ export-view (word "{D}/{name}-" (10000 + ticks) ".png") '
                f'file-open "{D}/{name}.log" file-print (word ticks ";" ticks ";" ticks ";" committed-count '
                f'";" safety-alarms ";" phase) file-close ]')

    def still(name, t):
        return f'go if ticks = {t} [ export-view "{D}/{name}.png" ]'

    xml = (
        experiment("election", frames("election", 2, 96), 301)
        + experiment("split", frames("split", 6, 380), 1101, scenario="leader crash", randomized_timeoutsQ=False,
                     delay_chance=0)
        + experiment("fig8", frames("fig8", 3), 421, scenario="figure 8")
        + experiment("fig8-broken", still("fig8-broken", 700), 701, scenario="figure 8", count_old_termsQ=True)
        + experiment("minority", still("minority", 800), 801, scenario="minority leader")
        + experiment("minority-healed", still("minority-healed", 1150), 1151, scenario="minority leader")
        + experiment("stale", still("stale", 1200), 1201, scenario="stale candidate", vote_for_any_logQ=True)
    )
    setup = work / "pictures.xml"
    setup.write_text('<?xml version="1.0" encoding="utf-8"?>\n<experiments>\n' + xml + "</experiments>\n", encoding="utf-8")
    model = str(here / "raft.nlogox")
    for name in ("election", "split", "fig8", "fig8-broken", "minority", "minority-healed", "stale"):
        r = nlrun.run(model, name, str(work / f"{name}.csv"), str(setup))
        if r.returncode != 0:
            sys.exit(f"{name}: NetLogo failed\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")
    gif(work, "election", "An election, then plans", ms=120)
    gif(work, "split", "Fixed timeouts after the leader's crash", ms=110)
    gif(work, "fig8", "Figure 8, played out", ms=90)
    fig8_panels(work)
    for name in ("fig8-broken", "minority", "minority-healed", "stale"):
        shutil.copyfile(work / f"{name}.png", INFO / f"{name}.png")
    if len(sys.argv) > 2:
        chart(pathlib.Path(sys.argv[2]))


if __name__ == "__main__":
    main()
