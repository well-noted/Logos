"""Make the Info tab's pictures from seeded NetLogo 7.0.4 runs (headless; export-view).

    python tools/make_pictures.py WORK-DIR

WORK-DIR is any scratch folder (emptied first). Writes to info/:
  near-miss.png   North Shore, the 1941 lightning under 2021 weather, seed 1, at day +6 (hour 192);
  own-weather.png the same starts under 1941 weather, seed 1, day +6;
  near-miss.gif   the same 2021 run, every 3rd hour from hour 90 to 240;
  lytton.png      Lytton, 2021 weather and start, at the end, over the 1941 fires and 2021 perimeter background;
  ellipse.png     the spec's fixture S1 (16 moves) drawn as the hour of arrival, with the FBP ellipse (matplotlib).
Needs NetLogo 7.0.4 (tools/nlrun.py), Pillow, and matplotlib (the ellipse only).
"""
import math
import pathlib
import shutil
import sys
from xml.sax.saxutils import escape

from PIL import Image, ImageDraw, ImageFont

here = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(here / "tools"))
import nlrun  # noqa: E402
from build_model import DEFAULTS, PLACES, value  # noqa: E402

INFO = here / "info"


def font(size):
    for name in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()


def experiment(name, go, ticks, **over):
    s = dict(DEFAULTS)
    s["seed"] = 1
    s["fixed-seed?"] = True  # the pictures are seeded runs
    s.update({k.replace("Q", "?").replace("_", "-"): v for k, v in over.items()})
    cs = "".join(f'<enumeratedValueSet variable="{k}"><value value="{value(v)}"/></enumeratedValueSet>' for k, v in s.items())
    return (f'<experiment name="{name}" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" '
            f'timeLimit="{ticks}"><setup>setup</setup><go>{escape(go)}</go><metrics><metric>ticks</metric></metrics>'
            f"<constants>{cs}</constants></experiment>")


def run(work, name, go, ticks, **over):
    xml = '<?xml version="1.0" encoding="utf-8"?><experiments>' + experiment(name, go, ticks, **over) + "</experiments>"
    (work / f"{name}.xml").write_text(xml, encoding="utf-8")
    r = nlrun.run(str(here / "heatwave-fires.nlogox"), name, str(work / f"{name}.csv"), str(work / f"{name}.xml"), timeout=3600)
    if r.returncode != 0:
        sys.exit(f"{name} failed\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")


def caption(img, text):
    w, h = img.size
    out = Image.new("RGB", (w, h + 28), "white")
    out.paste(img, (0, 0))
    ImageDraw.Draw(out).text((8, h + 6), text, fill="black", font=font(14))
    return out


def main():
    work = pathlib.Path(sys.argv[1]).resolve()
    shutil.rmtree(work, ignore_errors=True)
    work.mkdir(parents=True)
    INFO.mkdir(exist_ok=True)
    w = str(work).replace("\\", "/")
    ns = dict(place=PLACES[0], ignitions="1941 lightning")
    run(work, "nm", f'go if ticks = 192 [ export-view "{w}/near-miss.png" ]', 192, weather="2021", **ns)
    run(work, "ow", f'go if ticks = 192 [ export-view "{w}/own-weather.png" ]', 192, weather="1941", **ns)
    run(work, "gif", f'go if ticks >= 90 and ticks mod 3 = 0 [ export-view (word "{w}/f-" (10000 + ticks) ".png") ]', 240,
        weather="2021", **ns)
    run(work, "ly", f'go if ticks = 360 [ export-view "{w}/lytton.png" ]', 360, place=PLACES[1],
        ignitions="2021 Lytton start", weather="2021", background="1941 fires and the 2021 perimeter")
    caption(Image.open(work / "near-miss.png").convert("RGB"),
            "North Shore, 1941 lightning, 2021 weather: day +6 (seed 1)").save(INFO / "near-miss.png")
    caption(Image.open(work / "own-weather.png").convert("RGB"),
            "North Shore, 1941 lightning, 1941 weather: day +6 (seed 1)").save(INFO / "own-weather.png")
    caption(Image.open(work / "lytton.png").convert("RGB"),
            "Lytton, 2021: model fire (brown) over the mapped perimeter (yellow), end of day +12").save(INFO / "lytton.png")
    frames = [Image.open(p).convert("RGB") for p in sorted(work.glob("f-*.png"))]
    frames = [f.resize((f.width * 3 // 4, f.height * 3 // 4)).convert("P", palette=Image.ADAPTIVE) for f in frames]
    frames[0].save(INFO / "near-miss.gif", save_all=True, append_images=frames[1:], duration=120, loop=0, optimize=True)
    ellipse_picture()
    print("pictures written to", INFO)


def ellipse_picture():
    """The spec's fixture S1 (flat, C-7, FFMC 90, BUI 80, 15 km/h wind toward the east, 16 moves) as the hour in which
    fire reaches each 100 m patch, with the FBP ellipse at 4 hours drawn over it. Nothing random is in it."""
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    from matplotlib.colors import BoundaryNorm, ListedColormap
    from matplotlib.patches import Patch

    fix = here.parents[1] / "research" / "heatwave-fires" / "fixtures"
    rows = [[None if v == "" else float(v) for v in line.split(",")] for line in (fix / "S1-flat-wind-n16.csv").read_text().splitlines()]
    n = len(rows)
    mid = n // 2  # the start patch: row and column 10
    hours = 10
    grid = [[(t / 60.0 if t is not None and t <= hours * 60 else float("nan")) for t in row] for row in rows]
    colors = plt.get_cmap("YlOrRd_r")([i / (hours - 1) * 0.85 for i in range(hours)])
    fig, ax = plt.subplots(figsize=(7.6, 4.6), dpi=110)
    ax.set_facecolor("#ececec")
    edges = [(c - mid - 0.5) / 10.0 for c in range(n + 1)]  # km from the start, 0.1 km per patch
    ax.pcolormesh(edges, [-e for e in edges], grid, cmap=ListedColormap(colors), norm=BoundaryNorm(list(range(hours + 1)), hours),
                  edgecolors="white", linewidth=0.3)
    sys.path.insert(0, str(fix))
    import fire_spread_ref as ref
    st = ref.fbp_cell(ref.FUELS[1], 90.0, 80.0, 15.0, 0.0, 0.0, 0.0)
    xs, ys = [], []
    for k in range(361):
        a = math.radians(k)
        rr = ref.rate(st, math.cos(a), math.sin(a)) * 240 / 1000.0  # km reached in 240 minutes
        xs.append(rr * math.cos(a))
        ys.append(rr * math.sin(a))
    ax.plot(xs, ys, color="#1f4fbf", linewidth=2.2)
    ax.plot([0], [0], marker="*", color="black", markersize=13)
    ax.annotate("", xy=(0.0, 0.52), xytext=(-0.45, 0.52), arrowprops=dict(arrowstyle="-|>", color="#222222", lw=2))
    ax.text(-0.45, 0.56, "wind 15 km/h, blowing east", fontsize=10, color="#222222")
    ax.set_xlim(-0.5, edges[-1])  # the fire never goes far west of the start in ten hours
    ax.set_ylim(-0.6, 0.65)
    ax.set_aspect("equal")
    ax.set_xlabel("km east of the start")
    ax.set_ylabel("km north of the start")
    ax.set_title("How fast fire spreads from one start in a steady wind\n(no firefighting: this is the spread rate alone)", fontsize=12)
    handles = [Patch(facecolor=colors[i], label=f"{i} to {i + 1} hours") for i in range(hours)]
    handles += [Patch(facecolor="#ececec", edgecolor="#999999", label=f"after {hours} hours"),
                plt.Line2D([0], [0], color="#1f4fbf", lw=2.2, label="FBP ellipse at 4 hours"),
                plt.Line2D([0], [0], marker="*", color="black", lw=0, markersize=11, label="the start")]
    ax.legend(handles=handles, title="Fire reaches the patch", loc="center left", bbox_to_anchor=(1.02, 0.5), fontsize=9, title_fontsize=10, frameon=False)
    fig.text(0.01, 0.01, "Test case S1: flat ground, fuel C-7, FFMC 90, BUI 80, wind 15 km/h, 100 m patches, 16 directions.", fontsize=8.5, color="#333333")
    fig.tight_layout(rect=(0, 0.03, 1, 1))
    fig.savefig(INFO / "ellipse.png", facecolor="white")
    plt.close(fig)


if __name__ == "__main__":
    main()
