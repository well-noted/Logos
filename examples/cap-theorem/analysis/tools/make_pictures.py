"""Make the Info tab's pictures from seeded NetLogo 7.0.4 runs (headless; export-view), and a chart of the
claims' runs.

    python tools/make_pictures.py WORK-DIR [CLAIMS-DIR]

WORK-DIR holds the frames and logs (any scratch folder; it is emptied first). Writes to info/:
  partition-ap.gif, partition-cp.gif  a cut at tick 80 and a heal at tick 240, seed 1, one frame every 2 ticks;
  cut-ap.png, cut-cp.png              the view at tick 500 of the claims' settings (cut at 300), seed 1;
  claims-chart.png                    from CLAIMS-DIR's tables (tests/check_claims.py), if given.
Needs NetLogo 7.0.4 (tools/nlrun.py), Pillow, and matplotlib for the chart.
"""
import csv
import json
import pathlib
import shutil
import sys
from xml.sax.saxutils import escape

from PIL import Image, ImageDraw, ImageFont

here = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(here / "tools"))
import nlrun  # noqa: E402

INFO = here / "info"


def experiment(name, policies, go, ticks, constants):
    pol = "".join(f'<value value="&quot;{p}&quot;"/>' for p in policies)
    cs = "".join(f'    <enumeratedValueSet variable="{k}"><value value="{v}"/></enumeratedValueSet>\n' for k, v in constants)
    return (
        f'  <experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="{ticks}">\n'
        f"  <setup>setup</setup>\n  <go>{escape(go)}</go>\n  <metrics><metric>stale-reads</metric></metrics>\n"
        f'  <constants>\n    <enumeratedValueSet variable="policy">{pol}</enumeratedValueSet>\n{cs}  </constants>\n  </experiment>\n'
    )


def font(size):
    for name in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()


def gif(work, policy):
    log = {}
    for line in (work / f"{policy}.log").read_text(encoding="utf-8").splitlines():
        t, phase, stale, refused, lost, dis = line.split(";")
        log[int(t)] = (phase, stale, refused, lost)
    frames = []
    f = font(15)
    for png in sorted(work.glob(f"{policy}-*.png")):
        t = int(png.stem.split("-")[1]) - 10000
        im = Image.open(png).convert("RGB").resize((400, 400), Image.LANCZOS)
        phase, stale, refused, lost = log[t]
        canvas = Image.new("RGB", (400, 452), (24, 24, 28))
        canvas.paste(im, (0, 52))
        d = ImageDraw.Draw(canvas)
        color = {"healthy": (140, 220, 140), "PARTITIONED": (255, 110, 100), "healed": (140, 200, 255)}[phase]
        d.text((10, 6), f"{policy}   tick {t}   network: {phase}", fill=color, font=f)
        d.text((10, 28), f"stale reads {stale}    refused {refused}    lost writes {lost}", fill=(230, 230, 230), font=f)
        frames.append(canvas.quantize(colors=96, method=Image.MEDIANCUT, dither=Image.NONE))
    out = INFO / f"partition-{policy.lower()}.gif"
    durations = [70] * len(frames)
    durations[-1] = 2500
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

    ap, cp = load("claims-ap-cut"), load("claims-cp-cut")

    def share(rows, f):
        return [f(r) for r in rows]

    stale = lambda r: json.loads(r["stale-by-phase"].replace(" ", ","))[1] / max(1, json.loads(r["reads-by-phase"].replace(" ", ","))[1])  # noqa: E731
    refused = lambda r: json.loads(r["refused-by-phase"].replace(" ", ","))[1] / max(1, json.loads(r["refused-by-phase"].replace(" ", ","))[1] + json.loads(r["answered-by-phase"].replace(" ", ","))[1])  # noqa: E731
    fig, axes = plt.subplots(1, 2, figsize=(8, 3.4), dpi=110)
    for ax, title, f in ((axes[0], "Reads that were stale", stale), (axes[1], "Requests refused", refused)):
        for i, (label, rows, color) in enumerate((("AP", ap, "#e8822a"), ("CP", cp, "#2f6db5"))):
            ys = share(rows, f)
            xs = [i + (j - 9.5) * 0.025 for j in range(len(ys))]
            ax.scatter(xs, ys, s=22, color=color, alpha=0.85)
            ax.plot([i - 0.3, i + 0.3], [sorted(ys)[len(ys) // 2]] * 2, color="#333333", lw=1.5)
        ax.set_xticks([0, 1], ["AP", "CP"])
        ax.set_xlim(-0.6, 1.6)
        ax.set_ylim(0, 1)
        ax.set_title(title + "\nwhile the network was cut", fontsize=10)
        ax.yaxis.set_major_formatter(matplotlib.ticker.PercentFormatter(1.0))
        ax.grid(axis="y", color="#dddddd")
        for s in ("top", "right"):
            ax.spines[s].set_visible(False)
    fig.text(0.5, 0.01, "20 seeds each, cut at tick 300, healed at tick 700; a dot is one seed, the bar its median",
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
    frame = (f'go if ticks mod 2 = 0 [ export-view (word "{D}/" policy "-" (10000 + ticks) ".png") '
             f'file-open (word "{D}/" policy ".log") file-print (word ticks ";" phase-name ";" stale-reads ";" refused ";" '
             'lost-writes ";" disagreeing) file-close ]')
    still = f'go if ticks = 500 [ export-view (word "{D}/still-" policy ".png") ]'
    setup = work / "pictures.xml"
    setup.write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n<experiments>\n'
        + experiment("gif", ["AP", "CP"], frame, 330, [("scripted-partition?", "true"), ("cut-at", "80"), ("heal-at", "240"), ("seed", "1")])
        + experiment("stills", ["AP", "CP"], still, 501, [("scripted-partition?", "true"), ("seed", "1")])
        + "</experiments>\n", encoding="utf-8")
    model = str(here / "cap-theorem.nlogox")
    for name in ("gif", "stills"):
        r = nlrun.run(model, name, str(work / f"{name}.csv"), str(setup))
        if r.returncode != 0:
            sys.exit(f"{name}: NetLogo failed\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")
    for policy in ("AP", "CP"):
        gif(work, policy)
        shutil.copyfile(work / f"still-{policy}.png", INFO / f"cut-{policy.lower()}.png")
    if len(sys.argv) > 2:
        chart(pathlib.Path(sys.argv[2]))


if __name__ == "__main__":
    main()
