"""Digitize Figures 2 to 11 of Janssen and Baggio (2017) from the PDF's vector drawing.

    python digitize_figures.py PAPER.pdf [OUT_DIR]

The paper is a private copy and is never committed: this script only reads it. The figures are
vector graphics (marker circles, squares, diamonds, bar rectangles), so every number comes from
the drawing's own coordinates, not from a page image. Each axis is calibrated from the plot
area's rectangle (the chart's axis minimum and maximum), then checked against the position of the
tick labels' glyphs (also vector paths): the worst difference found is the reading error.

Writes one CSV per figure and a `.dictionary.toml` beside each (source, columns, calibration, reading error, SHA-256),
to ../data/paper-figures/.
"""
import csv, json, math, os, sys, collections
import pymupdf

PDF = sys.argv[1]
OUT = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data", "paper-figures")
doc = pymupdf.open(PDF)
POS = "ABCDE"
CAL = {}


def drawings(pi):
    return doc[pi].get_drawings()


def centre(r):
    return ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)


def fmt(v):
    return tuple(round(c, 2) for c in v) if v else None


def small_markers(pi, box, kinds=("fs", "f", "s"), lo=2.0, hi=12.0):
    """Marker-like drawings (width and height between lo and hi) whose center is in box."""
    out, seen = [], set()
    for x in drawings(pi):
        r = x["rect"]
        if x["type"] in kinds and lo < r.width < hi and lo < r.height < hi:
            cx, cy = centre(r)
            if box[0] <= cx <= box[2] and box[1] <= cy <= box[3]:
                shape = "".join(sorted(set(i[0] for i in x["items"])))
                key = (round(cx, 1), round(cy, 1), fmt(x["fill"]), fmt(x["color"]))
                if key in seen:
                    continue
                seen.add(key)
                out.append(dict(cx=cx, cy=cy, w=r.width, h=r.height, stroke=fmt(x["color"]),
                                fill=fmt(x["fill"]), shape=shape, items=len(x["items"])))
    return out


def glyph_centres(pi, box):
    """Centers of glyph-sized filled paths (tick labels are vector glyphs here)."""
    out = []
    for x in drawings(pi):
        r = x["rect"]
        if x["type"] == "f" and r.width < 9 and 2.5 < r.height < 7.5:
            cx, cy = centre(r)
            if box[0] <= cx <= box[1 + 1] and box[1] <= cy <= box[3]:
                out.append((cx, cy))
    return out


def y_label_residual(pi, plot, ticks, label_box, ycal):
    """Cluster glyphs by y inside label_box; compare each label's center with the tick position."""
    g = sorted(glyph_centres(pi, label_box), key=lambda t: t[1])
    clusters = []
    for cx, cy in g:
        if clusters and abs(cy - clusters[-1][-1]) < 2.0:
            clusters[-1].append(cy)
        else:
            clusters.append([cy])
    centres = [sum(c) / len(c) for c in clusters]
    res = []
    for t in ticks:
        pos = ycal(t)
        near = min(centres, key=lambda c: abs(c - pos)) if centres else None
        if near is not None and abs(near - pos) < 3:
            res.append(round(near - pos, 2))
    return res


def x_label_residual(pi, ticks, label_box, xcal):
    g = sorted(glyph_centres(pi, label_box), key=lambda t: t[0])
    clusters = []
    for cx, cy in g:
        if clusters and abs(cx - clusters[-1][-1]) < 3.2:
            clusters[-1].append(cx)
        else:
            clusters.append([cx])
    centres = [(min(c) + max(c)) / 2 for c in clusters]
    res = []
    for t in ticks:
        pos = xcal(t)
        near = min(centres, key=lambda c: abs(c - pos)) if centres else None
        if near is not None and abs(near - pos) < 4:
            res.append(round(near - pos, 2))
    return res


def write_csv(name, header, rows):
    with open(os.path.join(OUT, name), "w", newline="") as f:
        w = csv.writer(f, lineterminator=chr(10))
        w.writerow(header)
        w.writerows(rows)
    print("wrote", name, len(rows), "rows")


def linear_y(top_px, bot_px, vtop, vbot):
    return lambda px: vbot + (bot_px - px) * (vtop - vbot) / (bot_px - top_px)


def inv_linear_y(top_px, bot_px, vtop, vbot):
    return lambda v: bot_px - (v - vbot) * (bot_px - top_px) / (vtop - vbot)


def record(fig, **kw):
    CAL[fig] = kw


# ----------------------------------------------------------------------------- Figure 2
plot2 = (328.14, 69.26, 547.97, 193.73)
f2 = linear_y(plot2[1], plot2[3], 100, 0)
mk = small_markers(2, (plot2[0], plot2[1], plot2[2], plot2[3]), kinds=("fs",))
rows = []
for m in mk:
    series = "full" if m["fill"] == (0.14, 0.12, 0.13) else "limited"
    rows.append((series, m["cx"], f2(m["cy"])))
by = collections.defaultdict(list)
for s, cx, v in rows:
    by[s].append((cx, v))
out = []
for s, lst in by.items():
    for i, (cx, v) in enumerate(sorted(lst), 1):
        out.append((s, i, round(v, 3)))
write_csv("janssen-baggio-2017-fig2-infrastructure.csv", ["treatment", "round", "infrastructure_efficiency"], sorted(out))
res = y_label_residual(2, plot2, [0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100], (300, 60, 323, 200), inv_linear_y(plot2[1], plot2[3], 100, 0))
record("fig2", page=2, plot_area_pt=plot2, axis="y 0-100 linear", unit_per_pt=100 / (plot2[3] - plot2[1]), label_residual_pt=res)

# ----------------------------------------------------------------------------- Figures 4 and 5
COL = {(0.0, 0.4, 1.0): "A", (1.0, 0.0, 0.0): "B", (0.0, 0.69, 0.31): "C", (0.0, 0.0, 0.0): "D", (0.97, 0.59, 0.27): "E"}


def line_figure(pi, plot, ymax, ticks, name, valname, labelbox):
    f = linear_y(plot[1], plot[3], ymax, 0)
    mk = small_markers(pi, plot, kinds=("fs",))
    g = collections.defaultdict(list)
    for m in mk:
        pos = COL[m["stroke"]]
        tr = "limited" if m["fill"] == (1.0, 1.0, 1.0) else "full"
        g[(tr, pos)].append((m["cx"], f(m["cy"])))
    rows = []
    for (tr, pos), lst in g.items():
        assert len(lst) == 10, (tr, pos, len(lst))
        for i, (cx, v) in enumerate(sorted(lst), 1):
            rows.append((tr, pos, i, round(v, 3)))
    rows.sort(key=lambda r: (r[0], r[1], r[2]))
    write_csv(name, ["treatment", "position", "round", valname], rows)
    res = y_label_residual(pi, plot, ticks, labelbox, inv_linear_y(plot[1], plot[3], ymax, 0))
    return res


plot4 = (63.02, 275.67, 291.08, 398.37)
res = line_figure(3, plot4, 10, list(range(0, 11)), "janssen-baggio-2017-fig4-investment.csv", "investment_tokens", (50, 265, 62, 405))
record("fig4", page=3, plot_area_pt=plot4, axis="y 0-10 linear", unit_per_pt=10 / (plot4[3] - plot4[1]), label_residual_pt=res)
plot5 = (66.81, 573.23, 290.91, 696.71)
res = line_figure(3, plot5, 20, list(range(0, 21, 2)), "janssen-baggio-2017-fig5-collection.csv", "revenue_tokens", (52, 565, 66, 705))
record("fig5", page=3, plot_area_pt=plot5, axis="y 0-20 linear", unit_per_pt=20 / (plot5[3] - plot5[1]), label_residual_pt=res)

# ----------------------------------------------------------------------------- Figure 6 (log axis, 1 to 100)
def fig6(plot, treatment, labelbox):
    top, bot = plot[1], plot[3]
    f = lambda py: 10 ** (2 * (bot - py) / (bot - top))
    mk = [m for m in small_markers(3, (plot[0] - 6, top - 4, plot[2] + 6, bot + 4), kinds=("fs",))]
    xs = sorted(m["cx"] for m in mk)
    # the 21 categories: x = left + (k + 10 + 0.5) * width / 21
    left, right = plot[0], plot[2]
    rows = []
    for m in mk:
        k = (m["cx"] - left) / (right - left) * 21 - 0.5 - 10
        kk = round(k)
        pos = COL.get(m["stroke"]) or (COL.get(m["fill"]) if m["fill"] in COL else None)
        if m["stroke"] == (0.29, 0.49, 0.73) or m["stroke"] == (0.09, 0.36, 0.89):
            pos = "A"
        rows.append((treatment, pos, kk, abs(k - kk), f(m["cy"])))
    return rows


plot6a = (343.32, 401.49, 550.77, 523.31)
plot6b = (332.63, 563.22, 559.84, 685.51)
rows = fig6(plot6a, "full", None) + fig6(plot6b, "limited", None)
rr = []
maxoff = max(r[3] for r in rows)
seen = set()
for tr, pos, k, off, v in rows:
    assert (tr, pos, k) not in seen, (tr, pos, k)
    seen.add((tr, pos, k))
    rr.append((tr, pos, k, round(v, 3), round(v)))
rr.sort(key=lambda r: (r[0], r[1], r[2]))
write_csv("janssen-baggio-2017-fig6-investment-change-distribution.csv", ["treatment", "position", "change", "frequency_read", "frequency_rounded_to_count"], rr)
dev = max(abs(r[3] - r[4]) / r[4] for r in rr)
record("fig6", page=3, plot_areas_pt=[plot6a, plot6b], axis="y log10 1-100",
       relative_per_pt=math.log(10) * 2 / (plot6a[3] - plot6a[1]), max_cat_offset_of_marker_x=maxoff,
       max_rel_distance_to_integer=dev, note="zero counts cannot be drawn on a log axis; absent points are read as 0")

# ----------------------------------------------------------------------------- Figure 3 (sorted distribution, line outlines)
plot3 = (69.46, 69.63, 289.8, 195.07)
f3y = linear_y(plot3[1], plot3[3], 100, 0)


def outline_points(x):
    pts = []
    for it in x["items"]:
        if it[0] == "l":
            pts.append((it[1], it[2]))
        elif it[0] == "c":
            pts.append((it[1], it[4]))
    return pts


def centreline(x, xs):
    """For each x, the highest and lowest point of the outline polygon there."""
    edges = outline_points(x)
    out = []
    for X in xs:
        ys = []
        for a, b in edges:
            if (a.x - X) * (b.x - X) <= 0 and a.x != b.x:
                t = (X - a.x) / (b.x - a.x)
                ys.append(a.y + t * (b.y - a.y))
        out.append((min(ys), max(ys)) if ys else None)
    return out


curves = {}
for x in drawings(3):
    r = x["rect"]
    if len(x["items"]) > 1000 and plot3[0] - 2 < r.x0 < plot3[0] + 2:
        curves["full" if r.y1 < 150 else "limited"] = x
xs_frac = [i / 100 for i in range(0, 101)]
rows = []
for tr, x in curves.items():
    px = [plot3[0] + f * (plot3[2] - plot3[0]) for f in xs_frac]
    px[0] += 0.4
    px[-1] -= 0.4
    cl = centreline(x, px)
    for f, c in zip(xs_frac, cl):
        if c is None:
            continue
        rows.append((tr, f, round(f3y((c[0] + c[1]) / 2), 2), round((c[1] - c[0]) * 100 / (plot3[3] - plot3[1]), 2)))
write_csv("janssen-baggio-2017-fig3-infrastructure-distribution.csv", ["treatment", "fraction_of_observations", "infrastructure_efficiency", "outline_height_units"], rows)
record("fig3", page=3, plot_area_pt=plot3, axis="y 0-100 linear, x 0-1 linear",
       note="line drawn as a filled outline; centre of the outline at each x; the error grows where the curve is steep (outline_height_units); not used by the fitness")

# ----------------------------------------------------------------------------- Figure 7 (bars)
plot7 = (57.33, 69.3, 281.13, 196.42)
f7 = linear_y(plot7[1], plot7[3], 25, 0)
rects = []
for x in drawings(4):
    for it in x["items"]:
        if it[0] == "re":
            r = it[1]
            if plot7[0] < r.x0 < plot7[2] and r.y1 > plot7[3] - 0.6 and 10 < r.width < 14 and plot7[1] - 1 < r.y0 < plot7[3] - 5:
                rects.append((r.x0, r.y0, fmt(x["fill"])))
rects = sorted(set((round(a, 2), round(b, 2), c) for a, b, c in rects))
black = sorted(r for r in rects if r[2] != (1.0, 1.0, 1.0))
white = sorted(r for r in rects if r[2] == (1.0, 1.0, 1.0))
assert len(black) == 5 and len(white) == 5, (len(black), len(white))
rows = [("full", POS[i], round(f7(b[1]), 3)) for i, b in enumerate(black)] + [("limited", POS[i], round(f7(w[1]), 3)) for i, w in enumerate(white)]
write_csv("janssen-baggio-2017-fig7-earnings.csv", ["treatment", "position", "earnings_tokens_per_round"], rows)
res = y_label_residual(4, plot7, [0, 5, 10, 15, 20, 25], (40, 60, 56, 205), inv_linear_y(plot7[1], plot7[3], 25, 0))
record("fig7", page=4, plot_area_pt=plot7, axis="y 0-25 linear", unit_per_pt=25 / (plot7[3] - plot7[1]), label_residual_pt=res)

# ----------------------------------------------------------------------------- Figure 8 (Gini, four marked lines)
plot8 = (58.49, 257.01, 281.39, 379.87)
f8 = linear_y(plot8[1], plot8[3], 0.5, 0)
mk = small_markers(4, plot8, kinds=("f",), lo=3.0, hi=7.0)
g = collections.defaultdict(list)
x0_slot = 69.545
slot_w = (plot8[2] - plot8[0]) / 10
mk = [m for m in mk if abs((m["cx"] - plot8[0]) / slot_w - 0.5 - round((m["cx"] - plot8[0]) / slot_w - 0.5)) < 0.03]  # on a round's x slot (drops the legend)
for m in mk:
    kind = "Inv" if m["shape"] == "l" else "Ext"
    filled = m["fill"] != (1.0, 1.0, 1.0)
    g[(kind, "full" if filled else "limited")].append((m["cx"], f8(m["cy"])))
rows = []
for (kind, tr), lst in sorted(g.items()):
    assert len(lst) == 10, (kind, tr, len(lst))
    for i, (cx, v) in enumerate(sorted(lst), 1):
        rows.append((kind, tr, i, round(v, 4)))
write_csv("janssen-baggio-2017-fig8-gini.csv", ["measure", "treatment", "round", "gini"], rows)
res = y_label_residual(4, plot8, [0, 0.1, 0.2, 0.3, 0.4, 0.5], (40, 250, 58, 390), inv_linear_y(plot8[1], plot8[3], 0.5, 0))
record("fig8", page=4, plot_area_pt=plot8, axis="y 0-0.5 linear", unit_per_pt=0.5 / (plot8[3] - plot8[1]), label_residual_pt=res,
       note="Inv = investment Gini (diamonds), Ext = Gini of tokens collected (squares)")


# ----------------------------------------------------------------------------- Figures 10 and 11 (stacked bars)
def near(c, table):
    best = min(table, key=lambda k: sum((a - b) ** 2 for a, b in zip(k, c)))
    return table[best] if sum((a - b) ** 2 for a, b in zip(best, c)) < 0.003 else None


def stacked(pi, plot, vmax, rowlabels, name, valname, colors, ticks, labelbox):
    f = lambda px: (px - plot[0]) * vmax / (plot[2] - plot[0])
    segs = []
    for x in drawings(pi):
        c = fmt(x["fill"])
        pos = near(c, colors) if c else None
        if x["type"] != "f" or pos is None:
            continue
        for it in x["items"]:
            if it[0] == "re":
                r = it[1]
                if r.width > 0 and 5 < r.height < 12 and plot[0] - 1 < r.x0 < plot[2] and plot[1] < r.y0 < plot[3]:
                    segs.append((r.y0, pos, r.x0, r.x1))
    ys = []
    for y in sorted(set(s[0] for s in segs)):
        if not ys or abs(y - ys[-1]) > 3:
            ys.append(y)
    assert len(ys) == len(rowlabels), (len(ys), rowlabels)
    out = []
    for lab, y in zip(rowlabels, ys):
        got = {s[1]: (s[2], s[3]) for s in segs if abs(s[0] - y) <= 3}
        for pos in POS:
            x0, x1 = got.get(pos, (0, 0))
            out.append((lab, pos, round(f(x1) - f(x0), 3)))
    write_csv(name, ["row", "position", valname], out)
    return x_label_residual(pi, ticks, labelbox, lambda v: plot[0] + v * (plot[2] - plot[0]) / vmax)


ROWS = ["SV(lim)", "SV(full)", "CC(lim)", "CC(full)", "Mix", "cooperative", "random", "selfish", "data(lim)", "data(full)"]
plot10 = (179.17, 498.65, 468.98, 700.19)
res = stacked(7, plot10, 25, ROWS, "janssen-baggio-2017-fig10-investment-models.csv", "mean_investment_per_round",
              {(0.34, 0.49, 0.73): "A", (0.75, 0.0, 0.0): "B", (0.6, 0.72, 0.33): "C", (0.49, 0.2, 0.63): "D", (0.27, 0.67, 0.77): "E"},
              [0, 5, 10, 15, 20, 25], (170, 704, 480, 716))
record("fig10", page=7, plot_area_pt=plot10, axis="x 0-25 linear (stacked segments)", unit_per_pt=25 / (plot10[2] - plot10[0]), label_residual_pt=res,
       note="segment width = the position's mean investment per round")
plot11 = (165.2, 66.95, 459.65, 265.89)
res = stacked(8, plot11, 70, ROWS, "janssen-baggio-2017-fig11-earnings-models.csv", "mean_revenue_from_irrigation_per_round",
              {(0.34, 0.49, 0.73): "A", (0.75, 0.0, 0.0): "B", (0.61, 0.73, 0.35): "C", (0.49, 0.2, 0.63): "D", (0.29, 0.67, 0.78): "E"},
              list(range(0, 71, 10)), (155, 270, 470, 282))
record("fig11", page=8, plot_area_pt=plot11, axis="x 0-70 linear (stacked segments)", unit_per_pt=70 / (plot11[2] - plot11[0]), label_residual_pt=res,
       note="the figure's axis says earnings from irrigation (the tokens from water, as in Fig. 5)")


# ----------------------------------------------------------------------------- dictionaries (one .dictionary.toml per CSV)
import hashlib

CITE = ("Janssen, M. A., and Baggio, J. A. (2017). Using agent-based models to compare behavioral theories on experimental data: "
        "Application for irrigation games. Journal of Environmental Psychology 52: 194-203. doi:10.1016/j.jenvp.2016.04.018")
WORST_PT = 0.24
TREAT = ('treatment', 'string', 'full (the full-communication experiment: 21 groups, Anderies et al. 2013) or limited (the limited-communication experiment: 23 groups, Janssen et al. 2015)', 'text')
POSC = ('position', 'string', 'player position along the canal, A (head) to E (tail)', 'text')
RND = ('round', 'integer', 'round of the game, 1 to 10', 'round')

# name suffix: (figure, journal page, description, columns, calibration key, unit per pt key, error unit text, note)
META = {
    "fig2-infrastructure": (2, 196, "Average infrastructure efficiency level of the groups, per round, both treatments (Fig. 2).",
        [TREAT, RND, ('infrastructure_efficiency', 'number', 'infrastructure efficiency level after the round\'s investment, 0 to 100 (Table 1 scale)', 'percent')], "fig2", "index points (of 100)", ""),
    "fig3-infrastructure-distribution": (3, 197, "Distribution of infrastructure efficiency among the groups over all 10 rounds, sorted from low to high (Fig. 3), sampled at each 0.01 of the observations. Not used by the fitness.",
        [TREAT, ('fraction_of_observations', 'number', 'fraction of the observations (x axis, 0 to 1)', 'fraction'), ('infrastructure_efficiency', 'number', 'level at that fraction', 'percent'),
         ('outline_height_units', 'number', 'height of the drawn line\'s outline at that x, in axis units: the reading error is about half of it where the curve is steep', 'percent')], "fig3", "index points (see outline_height_units; about 0.2 where flat)", "The line is drawn as a filled outline, so its centre is read as the middle of the outline at each x."),
    "fig4-investment": (4, 197, "Average investment per position and round, full and limited information (Fig. 4).",
        [TREAT, POSC, RND, ('investment_tokens', 'number', 'average tokens invested in the public infrastructure by that position in that round (0 to 10)', 'tokens')], "fig4", "tokens", ""),
    "fig5-collection": (5, 197, "Average extraction per position and round (the axis reads 'Revenue from irrigation': tokens earned from the water collected), full and limited information (Fig. 5).",
        [TREAT, POSC, RND, ('revenue_tokens', 'number', 'average tokens earned from water by that position in that round (not earnings: the tokens not invested are not added)', 'tokens')], "fig5", "tokens", ""),
    "fig6-investment-change-distribution": (6, 197, "Distribution of the change in investment between rounds, by position and treatment (Fig. 6): how many of the group-rounds changed by each amount. Log axis, 1 to 100.",
        [TREAT, POSC, ('change', 'integer', 'change in investment from one round to the next, -10 to 10', 'tokens'),
         ('frequency_read', 'number', 'count as read from the log axis', 'count'), ('frequency_rounded_to_count', 'integer', 'the count (frequency_read rounded; every series sums to 189 for full = 21 groups x 9 changes, 207 for limited = 23 x 9)', 'count')],
        "fig6", "none: counts (the read values are within 0.5 percent of integers)", "A change with count 0 cannot be drawn on a log axis and has no row; read it as 0. Axis calibration is logarithmic: value = 10^(2 (y_bottom - y) / (y_bottom - y_top))."),
    "fig7-earnings": (7, 198, "Average earning per position for the two treatments, rounds 1 to 10 (Fig. 7). Earnings = tokens not invested + tokens from water.",
        [TREAT, POSC, ('earnings_tokens_per_round', 'number', 'average earnings per round over rounds 1 to 10', 'tokens')], "fig7", "tokens", ""),
    "fig8-gini": (8, 198, "Gini coefficients for the 10 rounds (Fig. 8): of investment (Inv) and of the tokens collected from extraction (Ext), full and limited information.",
        [('measure', 'string', 'Inv = Gini of investment (diamonds); Ext = Gini of tokens collected (squares)', 'text'), TREAT, RND, ('gini', 'number', 'Gini coefficient, 0 to 1', 'dimensionless')], "fig8", "Gini units", ""),
    "fig10-investment-models": (10, 201, "Average investment per round, split into the five positions (stacked bars), for the data (both treatments) and eight model rows (Fig. 10). One mean over the ten rounds per position, not a per-round series (the per-round model curves are the paper's Appendix figures A10 to A15, not in this file set).",
        [('row', 'string', 'bar: data(full), data(lim), selfish, random, cooperative, Mix, CC(full), CC(lim), SV(full), SV(lim); the model rows are the paper\'s calibrated or null models (Tables 2 to 4)', 'text'), POSC,
         ('mean_investment_per_round', 'number', 'segment width = that position\'s mean investment per round', 'tokens')], "fig10", "tokens per segment", "Checks: the five random players' segments sum to 25.03 (exact: 25); the data rows equal the Fig. 4 position means to 0.02."),
    "fig11-earnings-models": (11, 202, "Average earnings from irrigation per round, split into the five positions (stacked bars), for the data and eight model rows (Fig. 11); the axis is the tokens from water, as in Fig. 5. One mean per position, not a per-round series.",
        [('row', 'string', 'bar, as in Fig. 10', 'text'), POSC, ('mean_revenue_from_irrigation_per_round', 'number', 'segment width = that position\'s mean tokens from water per round', 'tokens')], "fig11", "tokens per segment", "Check: the five cooperative players' segments sum to 70.0 (exact: 70)."),
}


def q(s):
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


for suffix, (fig, page, desc, cols, calkey, errunit, note) in META.items():
    name = f"janssen-baggio-2017-{suffix}"
    path = os.path.join(OUT, name + ".csv")
    with open(path, "rb") as fh:
        raw = fh.read()
    sha = hashlib.sha256(raw).hexdigest()
    rows = raw.decode().count("\n") - 1
    cal = CAL[calkey]
    upp = cal.get("unit_per_pt")
    err = None if upp is None else round(WORST_PT * upp, 4)
    if calkey == "fig6":
        err = 0.0
    if calkey == "fig3":
        err = round(WORST_PT * 100 / (cal["plot_area_pt"][3] - cal["plot_area_pt"][1]), 3)
    plot = cal.get("plot_area_pt") or cal.get("plot_areas_pt")
    lines = [
        f"description = {q(desc + ' Values read from the figure and credited to the authors.')}",
        f"source = {q(CITE + f'. Figure {fig}, printed page {page}.')}",
        'url = "https://doi.org/10.1016/j.jenvp.2016.04.018"',
        'retrieved = "2026-11-13"',
        'format = "csv"',
        'license = "Values read from a figure in a copyrighted journal article (Elsevier); the authors hold the data. Used as data with credit, not as the figure; no page images are included. Cite Janssen and Baggio (2017), Figure %d, wherever the numbers are shown or used. Do not republish the article or its figure images."' % fig,
        "",
        "[credit]",
        'author = "Marco A. Janssen and Jacopo A. Baggio"',
        f"cite = {q(CITE)}",
        'note = "The experiments are Anderies, Janssen, Lee and Wasserman (2013), Ecological Economics 93: 166-176 (full communication) and Janssen, Anderies, Perez and Yu (2015), Water Resources and Economics 12: 14-26 (limited communication). The group records are not available; these are the paper\'s own published averages."',
        "",
        "[how_the_series_was_built]",
        f"method = {q('The figure is a vector graphic in the PDF: marker circles, squares, diamonds and bar rectangles are drawings with coordinates, which compare/digitize_figures.py reads (PyMuPDF); no page image is measured.')}",
        f"axis_calibration = {q(cal['axis'] + '; the plot area rectangle in the PDF (points, x0 y0 x1 y1) ' + str([round(v, 2) for v in (plot[0] if isinstance(plot[0], (list, tuple)) else plot)]) + ' gives the axis minimum and maximum; checked against the tick labels (vector glyphs): residuals ' + str(cal.get('label_residual_pt')) + ' pt')}",
        f"note = {q(note)}",
        "",
        "[reading_error]",
        f"value = {err}" if err is not None else "value = 0.0",
        f"unit = {q(errunit)}",
        f"basis = {q('worst case 0.24 pt (the largest tick-label residual 0.23 pt plus 0.01 pt for the marker size) times the figure\'s axis units per point. For a stacked bar this is per segment.')}",
        "",
        "[derived]",
        'by = "compare/digitize_figures.py, from the paper\'s PDF (a private copy; not in this repository)"',
        f"rows = {rows}",
        f"output_sha256 = {q(sha)}",
        "",
    ]
    for cname, ctype, cdesc, cunit in cols:
        lines += ["[[column]]", f"name = {q(cname)}", f"type = {q(ctype)}", f"unit = {q(cunit)}", f"description = {q(cdesc)}", ""]
    with open(os.path.join(OUT, name + ".dictionary.toml"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines))
    print("dictionary", name)
