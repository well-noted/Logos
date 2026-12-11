"""Digitize the per-round model curves of the supplementary Appendix of Janssen and Baggio (2017):
Figures A4 to A15 (infrastructure, change in investment, the two Ginis, investment and extraction per position).

    python digitize_supplement.py SUPPLEMENT.docx [OUT_DIR]

The supplement (a .docx, private copy, not in this repository) holds each figure as an EMF vector picture. compare/emf_read.py
reads its drawing records (markers, plot-area rectangle, tick-label positions) and this script maps marker centers to values.
Axis calibration: the plot-area rectangle spans the axis from its lowest to its highest tick label (checked: the rectangle's
height equals the label spacing times the label span to within 1 logical unit). Writes CSVs and a dictionary beside each.
"""
import collections
import csv
import hashlib
import math
import os
import re
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import emf_read as emf  # noqa: E402

DOCX = sys.argv[1]
OUT = sys.argv[2] if len(sys.argv) > 2 else os.path.join(HERE, "..", "data", "paper-figures")
POS = "ABCDE"
BLUE, RED = 0xFF0000, 0xFF  # COLORREF is 0xBBGGRR
POSCOL = {0xBB7E4A: "A", 0x484BBE: "B", 0x54B998: "C", 0xA0607D: "D", 0xC5AA46: "E"}


def bb(pts):
    xs = [p[0] for p in pts]; ys = [p[1] for p in pts]
    return min(xs), min(ys), max(xs), max(ys)


def markers(prims):
    out = {}
    for p in prims:
        if p[0] in ("polygon", "bezier") and len(p[1]) >= 3:
            x0, y0, x1, y1 = bb(p[1])
            w, h = x1 - x0, y1 - y0
            if 8 < w < 120 and 8 < h < 120 and abs(w - h) < 0.35 * max(w, h):
                pen = p[2][3] if p[2] and p[2][3] is not None else None
                br = p[3][3] if p[3] and p[3][3] is not None else None
                col = pen if pen not in (None, 0xFFFFFF) else (br if br not in (None, 0xFFFFFF) else (pen if pen is not None else br))
                kind = "bez" if p[0] == "bezier" else "poly" + str(len(p[1]))
                key = (round((x0 + x1) / 4), round((y0 + y1) / 4), col, kind)
                out[key] = dict(x=(x0 + x1) / 2, y=(y0 + y1) / 2, col=col, kind=kind, w=w)
    return list(out.values())


def plot_rect(prims):
    best = None
    for p in prims:
        if p[0] == "polygon" and len(p[1]) == 5 and p[3] and p[3][3] == 0xFFFFFF:
            x0, y0, x1, y1 = bb(p[1])
            if 1500 < x1 - x0 < 4400 and y1 - y0 > 800 and x0 > 5:
                if best is None or (x1 - x0) * (y1 - y0) > (best[2] - best[0]) * (best[3] - best[1]):
                    best = (x0, y0, x1, y1)
    return best


def ycal(texts, rect, log=False):
    """value of a y coordinate: linear (or log10) between the lowest and highest numeric tick label, tied to the plot rectangle."""
    labs = []
    for t in texts:
        s = t[2].strip()
        if t[0] < rect[0] and re.fullmatch(r"[0-9.]+", s):
            labs.append((float(s), t[1]))
    labs.sort(key=lambda a: a[0])
    vlo, vhi = labs[0][0], labs[-1][0]
    # text y is the label's top; spacing gives the scale in pixels per label unit
    span_px = labs[0][1] - labs[-1][1]
    rect_px = rect[3] - rect[1]
    f = (lambda v: math.log10(v)) if log else (lambda v: v)
    rng = f(vhi) - f(vlo)
    resid = abs(span_px - rect_px)
    def val(y):
        u = (rect[3] - y) / rect_px * rng + f(vlo)
        return 10 ** u if log else u
    return val, dict(vmin=vlo, vmax=vhi, label_span_px=round(span_px, 2), rect_px=round(rect_px, 2), residual_px=round(resid, 2), units_per_px=rng / rect_px)


MODEL_NAMES = ["Full", "Limited", "random", "selfish", "cooperation", "mix", "CC-F", "CC-L", "SV-F", "SV-L"]


def model_series(data, rect, ncat):
    """The ten series of A4-A7 by color and shape; returns {name: {slot: marker}}."""
    slot = (rect[2] - rect[0]) / ncat
    def pick(cols, kinds):
        got = collections.defaultdict(list)
        for m in data:
            if m["col"] in cols and m["kind"] in kinds:
                got[round((m["x"] - rect[0]) / slot - 0.5)].append(m)
        return got
    blue_c, red_c = {BLUE}, {RED}
    ser = {
        "Full": pick(blue_c, {"poly4"}), "Limited": pick(red_c, {"poly4"}),
        "CC-F": pick(blue_c, {"bez"}), "CC-L": pick(red_c, {"bez"}),
        "SV-F": pick(blue_c, {"poly3", "poly7"}), "SV-L": pick(red_c, {"poly3", "poly7"}),
    }
    sq = {"random": {0x0}, "selfish": {0x4696F7}, "cooperation": {0x59BB9B, 0x50D092}, "mix": {0xA03070, 0xA26480}}
    for k, cols in sq.items():
        ser[k] = pick(cols, {"poly4", "poly5"})
    # Fig. A7 draws markers of a second series (all at the baseline, value 0) in black beside random's: keep random's own (the highest)
    for k, lst in ser["random"].items():
        if len(lst) > 1:
            sel = [m["y"] for m in ser["selfish"].get(k, [])]
            rest = [m for m in lst if not any(abs(m["y"] - y) < 6 for y in sel)]
            ser["random"][k] = [max(rest, key=lambda m: m["y"])] if rest else lst[:1]
            # the second black marker sits at the selfish value (or the baseline when selfish is 0): the one farther from it is random's
    return slot, ser


def write_csv(name, header, rows):
    with open(os.path.join(OUT, name), "w", newline="") as f:
        w = csv.writer(f, lineterminator=chr(10))
        w.writerow(header)
        w.writerows(rows)
    print("wrote", name, len(rows), "rows")


def q(s):
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


CITE = ("Janssen, M. A., and Baggio, J. A. (2017). Using agent-based models to compare behavioral theories on experimental data: "
        "Application for irrigation games. Journal of Environmental Psychology 52: 194-203. doi:10.1016/j.jenvp.2016.04.018. Supplementary data (Appendix), doi:10.1016/j.jenvp.2016.04.003")
CAL = {}
NOTES = {}


def main():
    z = zipfile.ZipFile(DOCX)
    emfs = {i: z.read(f"word/media/image{i}.emf") for i in range(2, 16)}
    import tempfile
    tmp = tempfile.mkdtemp(prefix="supp_")
    paths = {}
    for i, b in emfs.items():
        paths[i] = os.path.join(tmp, f"image{i}.emf")
        open(paths[i], "wb").write(b)
    produced = []

    def one(i):
        prims, texts, _ = emf.read(paths[i])
        rect = plot_rect(prims)
        return prims, texts, rect, markers(prims)

    # --- A4, A6, A7: the ten series per round
    for i, fig, fname, col, title, log in ((4, "A4", "supp-figA4-infrastructure", "infrastructure_efficiency", "the average infrastructure over the rounds", False),
                                           (6, "A6", "supp-figA6-gini-investment", "gini", "Gini levels for the investments", False),
                                           (7, "A7", "supp-figA7-gini-extraction", "gini", "Gini levels for the extraction", False)):
        prims, texts, rect, ms = one(i)
        val, cal = ycal(texts, rect)
        slot = (rect[2] - rect[0]) / 10
        ongrid = []
        for m in ms:
            fx = (m["x"] - rect[0]) / slot - 0.5
            if rect[0] < m["x"] < rect[2] and abs(fx - round(fx)) < 0.04 and rect[1] - 5 < m["y"] < rect[3] + 5:
                ongrid.append(m)
        _, ser = model_series(ongrid, rect, 10)
        rows = []
        for name in MODEL_NAMES:
            got = ser[name]
            for k in range(10):
                if k in got:
                    ys = [m["y"] for m in got[k]]
                    rows.append((name, k + 1, round(val(sum(ys) / len(ys)), 4), round((max(ys) - min(ys)) * cal["units_per_px"], 4)))
                else:
                    rows.append((name, k + 1, "", ""))
        write_csv(fname + ".csv", ["series", "round", col, "duplicate_spread"], rows)
        CAL[fname] = (fig, title, cal, rows, col, "series", "model or data series: Full and Limited are the human data (full and limited communication); random, selfish, cooperation, mix, CC-F, CC-L, SV-F, SV-L are the models (CC and SV with full (F) or limited (L) communication)")
        produced.append(fname)

    # --- A5: distribution of changes in investment (log axis, fraction of observations, 21 changes)
    prims, texts, rect, ms = one(5)
    val, cal = ycal(texts, rect, log=True)
    slot = (rect[2] - rect[0]) / 21
    ongrid = [m for m in ms if rect[0] < m["x"] < rect[2] and abs((m["x"] - rect[0]) / slot - 0.5 - round((m["x"] - rect[0]) / slot - 0.5)) < 0.05 and rect[1] - 5 < m["y"] < rect[3] + 5]
    _, ser = model_series(ongrid, rect, 21)
    rows = []
    for name in MODEL_NAMES:
        for k in range(21):
            if k in ser[name]:
                ys = [m["y"] for m in ser[name][k]]
                rows.append((name, k - 10, "%.6g" % val(sum(ys) / len(ys))))
    write_csv("supp-figA5-investment-change-fractions.csv", ["series", "change", "fraction_of_observations"], rows)
    CAL["supp-figA5-investment-change-fractions"] = ("A5", "the change in investment per person between rounds", cal, rows, "fraction_of_observations", "series", "as A4; log axis 0.0001 to 1; a change whose fraction is 0 cannot be drawn and has no row")

    # --- A8-A15: per position, two panels of ten rounds
    spec = {8: ("A8", "investment", "random and selfish actors"), 9: ("A9", "investment", "cooperative and mix"), 10: ("A10", "investment", "conditional cooperation, unconstrained and constrained"),
            11: ("A11", "investment", "social values, unconstrained and constrained"), 12: ("A12", "extraction", "selfish and random actors"), 13: ("A13", "extraction", "mix and cooperative"),
            14: ("A14", "extraction", "conditional cooperation"), 15: ("A15", "extraction", "social values")}
    for i, (fig, kind, what) in spec.items():
        prims, texts, rect, ms = one(i)
        val, cal = ycal(texts, rect)
        # panel titles: the texts above the plot's first row, in x order
        titles = sorted([t for t in texts if t[2].strip() not in list(POS) and not re.fullmatch(r"[0-9.]+", t[2].strip()) and t[2].strip() not in ("Investment", "Extraction", "Round")], key=lambda t: t[0])
        names = []
        for t in titles:
            if names and abs(t[1] - names[-1][1]) < 40 and t[0] - names[-1][2] < 400:
                names[-1] = (names[-1][0] + " " + t[2].strip(), names[-1][1], t[0])
            else:
                names.append((t[2].strip(), t[1], t[0]))
        panel_names = [n[0] for n in names]
        rows = []
        series_pts = {}
        for pcol, pos in POSCOL.items():
            pts = sorted([m for m in ms if m["col"] == pcol and m["kind"] == "bez" and rect[0] < m["x"] < rect[2]], key=lambda m: m["x"])
            if len(pts) == 40 and pos == "A":
                # Fig. A14 draws positions A and E in the same color: at each round the higher marker is read as A, the lower as E
                byx = collections.defaultdict(list)
                for m in pts:
                    byx[round(m["x"] / 4)].append(m)
                series_pts["A"] = [sorted(v, key=lambda m: m["y"])[0] for _, v in sorted(byx.items())]
                series_pts["E"] = [sorted(v, key=lambda m: m["y"])[1] for _, v in sorted(byx.items())]
                NOTES[fig] = "positions A and E are drawn in the same colour in this figure; at each round the higher marker is read as A and the lower as E (A reaches the water first and takes more)"
            elif len(pts) == 20:
                series_pts[pos] = pts
        for pos in POS:
            pts = series_pts.get(pos)
            assert pts is not None and len(pts) == 20, (fig, pos)
            for j, m in enumerate(pts):
                panel = panel_names[0 if j < 10 else 1] if len(panel_names) >= 2 else str(j // 10)
                rows.append((panel, pos, j % 10 + 1, round(val(m["y"]), 4)))
        fname = f"supp-fig{fig}-{kind}-per-position"
        write_csv(fname + ".csv", ["panel", "position", "round", kind + "_tokens"], rows)
        CAL[fname] = (fig, what, cal, rows, kind + "_tokens", "panel", "panel title as printed in the figure; positions A (head) to E (tail)" + (" " + NOTES[fig] if fig in NOTES else ""))
        produced.append(fname)

    # --- dictionaries
    for fname, (fig, what, cal, rows, col, keycol, note) in CAL.items():
        path = os.path.join(OUT, fname + ".csv")
        raw = open(path, "rb").read()
        sha = hashlib.sha256(raw).hexdigest()
        err = round(1.0 * cal["units_per_px"], 5)
        if fname.endswith("fractions"):
            err = "a factor of about %.3f (log axis: 1 logical unit)" % (10 ** cal["units_per_px"])
        lines = [
            f"description = {q('Per-round model curves from the supplementary Appendix of Janssen and Baggio (2017), Figure ' + fig + ': ' + what + '. Values read from the figure and credited to the authors.')}",
            f"source = {q(CITE + '. Figure ' + fig + ' of the Appendix (the figure is an EMF vector picture in the supplement .docx).')}",
            'url = "https://doi.org/10.1016/j.jenvp.2016.04.003"',
            'retrieved = "2026-11-13"',
            'format = "csv"',
            f"license = {q('Values read from a figure in the supplementary data of a copyrighted journal article (Elsevier); the authors hold the data. Used as data with credit, not as the figure; no page images are included. Cite Janssen and Baggio (2017), Appendix Figure ' + fig + ', wherever the numbers are shown or used. Do not republish the supplement or its figure images.')}",
            "",
            "[credit]",
            'author = "Marco A. Janssen and Jacopo A. Baggio"',
            f"cite = {q(CITE)}",
            "",
            "[how_the_series_was_built]",
            "method = " + q("The figure is a vector picture (EMF): marker polygons and circles are drawing records with coordinates, which compare/digitize_supplement.py reads through compare/emf_read.py (world transforms applied); no raster image is measured."),
            "axis_calibration = " + q(f"the plot-area rectangle spans the axis from {cal['vmin']} to {cal['vmax']} (the lowest and highest tick labels); the labels' own spacing ({cal['label_span_px']} logical units) agrees with the rectangle's height ({cal['rect_px']}) to {cal['residual_px']} units"),
            "note = " + q(note),
            "",
            "[reading_error]",
            ("value = " + str(err)) if not isinstance(err, str) else ("value = 0.0"),
            "unit = " + q("axis units" if not isinstance(err, str) else err),
            "basis = " + q("one logical unit of the drawing (marker centres are stored to half a unit) times the axis units per logical unit"),
            "",
            "[derived]",
            'by = "compare/digitize_supplement.py, from the supplement .docx (a private copy; not in this repository)"',
            f"rows = {raw.decode().count(chr(10)) - 1}",
            f"output_sha256 = {q(sha)}",
            "",
            "[[column]]", f"name = {q(keycol if keycol != 'panel' else 'panel')}", 'type = "string"', 'unit = "text"', "description = " + q(note), "",
        ]
        header = raw.decode().split("\n")[0].split(",")
        for h in header[1:]:
            ctype = "integer" if h in ("round", "change") else ("string" if h in ("position",) else "real")
            lines += ["[[column]]", f"name = {q(h)}", f"type = {q(ctype)}", 'unit = "see description"', f"description = {q(h.replace('_', ' ') + ' (' + what + ')')}", ""]
        open(os.path.join(OUT, fname + ".dictionary.toml"), "w", encoding="utf-8", newline="\n").write("\n".join(lines))
    print("done")


if __name__ == "__main__":
    main()
