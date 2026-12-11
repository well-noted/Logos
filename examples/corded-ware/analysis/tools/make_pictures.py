"""Make the Info tab's pictures from seeded NetLogo 7.0.4 runs (headless; export-view) and a chart of the claim runs.

    python tools/make_pictures.py WORK-DIR [CLAIMS-DIR]

WORK-DIR holds the frames (any scratch folder). Writes to info/:
  takeover.gif        seed 1, takeover: the basin every 10 years from 2900 to 2300 BCE, with the year written in;
  three-endings.png   seed 1 at 2475 BCE under takeover, out-migration and drift, side by side;
  claims-chart.png    from CLAIMS-DIR's tables (tests/check_claims.py), if given: R1a-M417 share of men at 2475 BCE
                      per mechanism, and adult mean wealth by phase.
Needs NetLogo 7.0.4 (tools/nlrun.py), Pillow, and matplotlib for the chart.
"""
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


def font(size):
    for name in ("segoeui.ttf", "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            pass
    return ImageFont.load_default()


def run_frames(work, name, mechanism, every, until):
    d = work / name
    if d.exists():
        shutil.rmtree(d)
    d.mkdir(parents=True)
    settings = dict(DEFAULTS, **{"narrowing-mechanism": mechanism, "seed": 1})
    cs = "".join(f'<enumeratedValueSet variable="{k}"><value value="{value(v)}"/></enumeratedValueSet>'
                 for k, v in settings.items())
    go = f'go if year mod {every} = 0 and year >= {until} [ export-view (word "{d.as_posix()}/f" (10000 - year) ".png") ]'
    setup = f'setup export-view "{d.as_posix()}/f7100.png"'
    xml = ('<?xml version="1.0" encoding="utf-8"?><experiments><experiment name="pics" repetitions="1" '
           f'sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="{2900 - until}"><setup>{escape(setup)}</setup>'
           f"<go>{escape(go)}</go><metrics><metric>ticks</metric></metrics><constants>{cs}</constants></experiment>"
           "</experiments>")
    (work / f"{name}.xml").write_text(xml, encoding="utf-8")
    r = nlrun.run(str(here / "corded-ware.nlogox"), "pics", str(work / f"{name}.csv"), str(work / f"{name}.xml"))
    if r.returncode != 0:
        sys.exit(f"{name}: NetLogo failed\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")
    return sorted(d.glob("f*.png"))


def label(img, text):
    img = img.convert("RGB")
    dr = ImageDraw.Draw(img)
    f = font(22)
    dr.rectangle([0, 0, img.width, 34], fill=(20, 20, 20))
    dr.text((10, 5), text, fill=(255, 255, 255), font=f)
    return img


def main():
    work = pathlib.Path(sys.argv[1]).resolve()
    work.mkdir(parents=True, exist_ok=True)
    INFO.mkdir(exist_ok=True)
    frames = run_frames(work, "takeover", "takeover", 10, 2300)
    imgs = []
    for p in frames:
        year = 10000 - int(p.stem[1:])
        imgs.append(label(Image.open(p), f"{year} BCE  (takeover, seed 1)").resize((492, 396)))
    imgs[0].save(INFO / "takeover.gif", save_all=True, append_images=imgs[1:], duration=180, loop=0, optimize=True)
    print("wrote takeover.gif", len(imgs), "frames")
    ends = []
    for m in ["takeover", "out-migration", "drift"]:
        fr = run_frames(work, f"end-{m}", m, 25, 2475)
        ends.append(label(Image.open(fr[-1]), f"{m}, 2475 BCE"))
    w, h = ends[0].size
    sheet = Image.new("RGB", (3 * w + 20, h), (255, 255, 255))
    for i, im in enumerate(ends):
        sheet.paste(im, (i * (w + 10), 0))
    sheet.resize((sheet.width * 2 // 3, sheet.height * 2 // 3)).save(INFO / "three-endings.png")
    print("wrote three-endings.png")
    if len(sys.argv) > 2:
        chart(pathlib.Path(sys.argv[2]))


def chart(claims):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    sys.path.insert(0, str(here / "tests"))
    from check_claims import load  # noqa: E402
    names = {"claims-takeover": "takeover", "claims-out-migration": "out-migration", "claims-drift": "drift"}
    data = {v: load(claims / f"{k}.csv") for k, v in names.items()}
    fig, ax = plt.subplots(1, 2, figsize=(10, 4))
    for i, (m, runs) in enumerate(data.items()):
        ys = [r["m417_2475"] for r in runs]
        ax[0].scatter([i + (j - 10) * 0.012 for j in range(len(ys))], ys, s=18)
    ax[0].axhline(0.9, color="gray", ls="--", lw=1)
    ax[0].set_xticks(range(3), list(data))
    ax[0].set_ylabel("R1a-M417 share of men, 2475 BCE")
    ax[0].set_title("Lineage narrowing, 20 seeds each")
    for m, runs in data.items():
        means = [sum(r[ph]["mean"] for r in runs) / len(runs) for ph in ("early", "middle", "late")]
        ax[1].plot([1, 2, 3], means, marker="o", label=m)
    ax[1].set_xticks([1, 2, 3], ["early", "middle", "late"])
    ax[1].set_ylabel("mean adult grave wealth (0-6)")
    ax[1].set_title("Grave wealth by phase (seed means)")
    ax[1].legend()
    fig.tight_layout()
    fig.savefig(INFO / "claims-chart.png", dpi=110)
    print("wrote claims-chart.png")


if __name__ == "__main__":
    main()
