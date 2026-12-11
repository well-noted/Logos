"""Build analysis/heatwave-fires-analysis.ipynb (without outputs); run it with any Jupyter kernel afterwards to fill in the outputs."""
import pathlib

import nbformat as nbf

out = pathlib.Path(__file__).resolve().parents[1] / "heatwave-fires-analysis.ipynb"
cells = []


def md(s):
    cells.append(nbf.v4.new_markdown_cell(s.strip("\n")))


def code(s):
    cells.append(nbf.v4.new_code_cell(s.strip("\n")))


md(r"""
# Heatwave fires: analysis of the 1941 and 2021 comparison

## What this notebook does

The model spreads fire on the real ground of the North Shore of Vancouver (22 lightning starts, 1941) and of Lytton (2021), hour by hour, under each summer's real weather, and lets you swap the weathers. Its Info reports what the runs gave: how much burned under each summer's weather, what the splices gave, how the Lytton fire came out, and what initial attack did.

This notebook reads the saved run tables and the weather files and recomputes the numbers the Info states. It also writes out the Fire Behavior Prediction (FBP) System's spread equations the Info shows and checks them against the model's spread test case. It does not run the model. The last section compares each computed number with the one written in the Info.

**This is a teaching and research model, not a fire forecast.** Nothing here is for planning or any decision about real fires.
""")

md(r"""
## Data

All files are in `data/`, with a data dictionary beside each.

| File | What it is | License and credit |
|---|---|---|
| `h6-1941`, `h7-2021` | the North Shore's 22 starts under 1941 and under 2021 weather (ERA5), 20 seeds | model results, GPL-3.0-or-later |
| `h7b-*`, `h7c-*` | the same, with each window's own day 0, and with Vancouver airport temperatures and rain | same |
| `h8-*` | the two splices of the weathers | same |
| `h11-supp-*` | the same starts with initial attack on | same |
| `h5b-lytton` | the Lytton fire on the 2026 fuel grid, one run | same |
| `fixture-S1-flat-wind-n16` | the spread test case: one start, flat ground, steady wind | same |
| `weather/era5-*` | ERA5 hourly weather of the two windows | CC BY 4.0, Copernicus Climate Change Service (Hersbach et al. 2023); contains modified Copernicus Climate Change Service information 2026 |
| `weather/stations-daily` | daily station records of Environment and Climate Change Canada | credited in its dictionary |

The results from the 2014b fuel grid are **not** shipped: that grid comes with an internal-use-only agreement, and so does everything made from it. The notebook says where it would use them and leaves those numbers unchecked.
""")

code(r"""
import csv, json, math, datetime as dt
import numpy as np
import pandas as pd
import matplotlib
import matplotlib.pyplot as plt

C41, C21 = "#8b5a2b", "#2f7fbf"
plt.rcParams.update({"figure.dpi": 100, "axes.spines.top": False, "axes.spines.right": False})

def read_runs(name):
    with open(f"data/{name}.csv", encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    h = next(i for i, r in enumerate(rows) if r and r[0] == "[run number]")
    d = pd.DataFrame([dict(zip(rows[h], r)) for r in rows[h + 1:] if r])
    for c in ("seed", "burned-ha", "held-count", "caught-count", "largest-fire-ha", "median-fire-ha", "stopped-share"):
        d[c] = pd.to_numeric(d[c])
    d["fire-sizes"] = d["fire-sizes"].map(lambda s: json.loads(s.replace(" ", ",")))
    d["lytton-metrics"] = d["lytton-metrics"].map(lambda s: json.loads(s.replace(" ", ",")))
    return d.sort_values("seed").set_index("seed")

R = {n: read_runs(n) for n in ["h6-1941", "h7-2021", "h7b-1941", "h7b-2021", "h7c-1941", "h7c-2021", "h8-1941-then-2021",
                                "h8-2021-then-1941", "h11-supp-1941", "h11-supp-2021", "h5b-lytton"]}
print({n: len(d) for n, d in R.items()})
""")

# ---------------------------------------------------------------- 1 weather
md(r"""
## 1. The weather: what ERA5 gives for the North Shore in 1941 and 2021

**Claims in the Info.** In ERA5's weather for the North Shore, the days after the 1941 heat were not as wet as the newspapers' coast was: about 1.4 mm of rain over days +2 to +4. The coast's 2021 heat peaked on June 26 to 28, one to three days before day 0, which is set by Lytton's peak (June 29). Days are local standard time (UTC - 8); day 0 is 1941-07-16 and 2021-06-29.
""")
code(r"""
DAY0 = {"1941": dt.date(1941, 7, 16), "2021": dt.date(2021, 6, 29)}

def era5(place, year):
    d = pd.read_csv(f"data/weather/era5-{place}-{year}-hourly.csv", parse_dates=["time_utc"])
    d["day"] = (d["time_utc"] - pd.Timedelta(hours=8)).dt.date
    return d

def daily(d):
    g = d.groupby("day")
    out = pd.DataFrame({"max_c": g["temp_c"].max(), "rain_mm": g["precip_mm"].sum(), "hours": g["temp_c"].count()})
    return out[out["hours"] == 24]

ns = {y: daily(era5("north-shore", y)) for y in DAY0}
def by_day(y, lo=-3, hi=8):
    rows = []
    for k in range(lo, hi + 1):
        d = DAY0[y] + dt.timedelta(k)
        rows.append({"day": f"{k:+d}", "date": str(d), "max temperature (C)": round(ns[y].loc[d, "max_c"], 1), "rain (mm)": round(ns[y].loc[d, "rain_mm"], 1)})
    return pd.DataFrame(rows).set_index("day")
w41, w21 = by_day("1941"), by_day("2021")
rain41 = sum(ns["1941"].loc[DAY0["1941"] + dt.timedelta(k), "rain_mm"] for k in (2, 3, 4))
rain21 = sum(ns["2021"].loc[DAY0["2021"] + dt.timedelta(k), "rain_mm"] for k in range(1, 8))
print(f"rain 1941, days +2 to +4: {rain41:.2f} mm | rain 2021, days +1 to +7: {rain21:.2f} mm")
print(f"day-0 maximum: 1941 {ns['1941'].loc[DAY0['1941'], 'max_c']:.2f} C, 2021 {ns['2021'].loc[DAY0['2021'], 'max_c']:.2f} C")
pd.concat({"1941 (day 0 = Jul 16)": w41, "2021 (day 0 = Jun 29)": w21}, axis=1)
""")
code(r"""
fig, (a, b) = plt.subplots(2, 1, figsize=(6.8, 5.2), sharex=True)
for y, c in (("1941", C41), ("2021", C21)):
    ks = list(range(-7, 9))
    ds = [DAY0[y] + dt.timedelta(k) for k in ks]
    a.plot(ks, [ns[y].loc[d, "max_c"] for d in ds], "-o", ms=3.5, color=c, label=y)
    b.bar(np.array(ks) + (-0.2 if y == "1941" else 0.2), [ns[y].loc[d, "rain_mm"] for d in ds], 0.4, color=c, label=y)
a.set_ylabel("Daily maximum (C)"); b.set_ylabel("Rain (mm)"); b.set_xlabel("Day relative to day 0 (local standard time)")
a.axvline(0, color="#999999", lw=0.8); b.axvline(0, color="#999999", lw=0.8); a.legend(frameon=False)
a.set_title("North Shore window, ERA5 area-weighted mean", loc="left", fontsize=10)
fig.tight_layout()
""")
code(r"""
pre = ns["2021"].loc[DAY0["2021"] - dt.timedelta(7):DAY0["2021"], "max_c"]
top3 = pre.sort_values(ascending=False).index[:3]
print("the three hottest days of June 22 to 29, 2021, on the coast:", sorted(str(d) for d in top3))
print("hottest of all:", str(pre.idxmax()), f"({pre.max():.1f} C)", "| days before day 0:", (DAY0["2021"] - pre.idxmax()).days)
""")
md(r"On the coast, 1941's heat is still at its peak at day 0 and the rain that follows is light (about 1.4 mm over three days). 2021's coastal heat peaks June 26 to 28 and is already falling by day 0, which the model takes from Lytton's peak, not the coast's.")

# ---------------------------------------------------------------- 2 equations
md(r"""
## 2. The spread equations, and the test case

**Claim.** The model passes fire to its neighbors at the FBP System's rate for the fuel. The Info writes the equations (the picture shows fuel C-7, FFMC 90, BUI 80, a steady 15 km/h wind blowing east, 100 m patches, 16 directions):

$$\mathrm{ISI} = 0.208\, e^{0.05039\,W}\, f(F), \quad f(F) = 91.9\, e^{-0.1386\,m}\Big(1 + \frac{m^{5.31}}{4.93\times 10^{7}}\Big), \quad m = \frac{147.2\,(101 - F)}{59.5 + F}$$

$$R_{\mathrm{SI}} = a\,\big[1 - e^{-b\,\mathrm{ISI}}\big]^{c}, \qquad R = R_{\mathrm{SI}} \cdot \mathrm{BE}, \qquad \mathrm{BE} = \exp\!\Big(50 \ln q \Big(\frac{1}{\mathrm{BUI}} - \frac{1}{\mathrm{BUI}_0}\Big)\Big)$$

For C-7: $a = 45$, $b = 0.0305$, $c = 2.0$, $q = 0.85$, $\mathrm{BUI}_0 = 106$. The fire is an ellipse: its head rate is $R$; its back rate uses the wind turned around, $\mathrm{ISI}_{back} = 0.208\, e^{-0.05039\,W} f(F)$. The model's saved test case (S1) holds the minute at which fire reaches each patch.
""")
code(r"""
def f_ffmc(F):
    m = 147.2 * (101 - F) / (59.5 + F)
    return 91.9 * math.exp(-0.1386 * m) * (1 + m ** 5.31 / 4.93e7)

def isi_of(F, W, back=False):
    return 0.208 * math.exp((-1 if back else 1) * 0.05039 * W) * f_ffmc(F)

A, B, Cc, Q, BUI0 = 45.0, 0.0305, 2.0, 0.85, 106.0     # fuel C-7
F, BUI, W = 90.0, 80.0, 15.0
BE = math.exp(50 * math.log(Q) * (1 / BUI - 1 / BUI0))
isi, bisi = isi_of(F, W), isi_of(F, W, back=True)
rsi = A * (1 - math.exp(-B * isi)) ** Cc
ROS = rsi * BE
BROS = A * (1 - math.exp(-B * bisi)) ** Cc * BE
LB = 1 + 8.729 * (1 - math.exp(-0.030 * W)) ** 2.155
pd.DataFrame({"value": {"ISI": isi, "RSI (m/min)": rsi, "BE": BE, "head rate R (m/min)": ROS, "back rate (m/min)": BROS, "length-to-breadth": LB}}).round(4)
""")
code(r"""
fix = np.array([[np.nan if v == "" else float(v) for v in line.split(",")] for line in open("data/fixture-S1-flat-wind-n16.csv").read().splitlines()])
mid = fix.shape[0] // 2
east = fix[mid, mid:]                 # minutes to reach 0, 1, 2, ... patches east of the start
west = fix[mid, mid::-1]
k = np.arange(len(east))
pred_east, pred_west = 100 * k / ROS, 100 * k / BROS
print("head (east) arrival times, first 4 patches:", np.round(east[:4], 4), "| predicted:", np.round(pred_east[:4], 4))
print("back (west) arrival times, patches 1 to 3:", np.round(west[1:4], 3), "| predicted:", np.round(pred_west[1:4], 3))
print("largest difference along the axis, head:", float(np.nanmax(np.abs(east - pred_east))), "| back:", float(np.nanmax(np.abs(west[1:11] - pred_west[1:11]))))
""")
code(r"""
hours = 10
grid = np.where(fix <= hours * 60, fix / 60, np.nan)
edges = (np.arange(fix.shape[0] + 1) - mid - 0.5) / 10.0     # km from the start
fig, ax = plt.subplots(figsize=(7.4, 4.4))
ax.set_facecolor("#ececec")
mesh = ax.pcolormesh(edges, -edges, grid, cmap=plt.get_cmap("YlOrRd_r", hours), vmin=0, vmax=hours, edgecolors="white", linewidth=0.3)
# the ellipse at 4 hours: head R, back BROS, length-to-breadth LB, the start on the major axis
t = np.linspace(0, 2 * np.pi, 361)
a_axis = (ROS + BROS) / 2 * 240 / 1000
b_axis = a_axis / LB
ctr = (ROS - BROS) / 2 * 240 / 1000
ax.plot(ctr + a_axis * np.cos(t), b_axis * np.sin(t), color="#1f4fbf", lw=2.2, label="FBP ellipse at 4 hours")
ax.plot([0], [0], "*", color="black", ms=12, label="the start")
ax.set_xlim(-0.5, edges[-1]); ax.set_ylim(-0.6, 0.65); ax.set_aspect("equal")
ax.set_xlabel("km east of the start"); ax.set_ylabel("km north of the start")
fig.colorbar(mesh, ax=ax, label="Hour in which fire reaches the patch", shrink=0.8)
ax.legend(frameon=False, loc="upper left", fontsize=8)
ax.set_title("Test case S1: flat C-7, FFMC 90, BUI 80, wind 15 km/h to the east", loc="left", fontsize=10)
fig.tight_layout()
""")
md(r"The head and back rates written above give the saved arrival times along the wind's line exactly. The ellipse drawn here is the one the Info's picture shows at 4 hours, with the fire's start on its major axis.")

# ---------------------------------------------------------------- 3 swap
md(r"""
## 3. The North Shore: 1941 lightning under each summer's weather

**Claim (table in the Info).** The 22 starts of 1941, 20 seeds (1 to 20), `fixed-seed?` on. Medians of total burned area, and the median of the 2021-to-1941 ratio seed by seed:

| Run | 1941 weather | 2021 weather | Ratio |
|---|---|---|---|
| ERA5 weather and the design's day 0 | 5798 ha | 2356 ha | 0.40 |
| Each window's own hottest day as day 0 | 3979 ha | 2806 ha | 0.71 |
| Vancouver airport temperatures and rain | 9966 ha | 8362 ha | 0.85 |
| 2014b grid (a median) | 4864 ha | 1882 ha | 0.38 (0.40 on the 2026 grid) |

The question the Info asks is whether the weather after the heat decides how much burns. It found 1941's weather burned about two and a half times as much as 2021's from the same starts, and that with each window's own day 0, or the airport's temperatures, the gap narrows but 1941 still burns more.
""")
code(r"""
pairs = {"ERA5, design's day 0": ("h6-1941", "h7-2021"), "ERA5, each window's own day 0": ("h7b-1941", "h7b-2021"),
         "Vancouver airport temperatures and rain": ("h7c-1941", "h7c-2021")}
rows, ratios = [], {}
for name, (a, b) in pairs.items():
    x41, x21 = R[a]["burned-ha"], R[b]["burned-ha"]
    ratio = x21 / x41
    ratios[name] = ratio
    rows.append({"run": name, "median burned, 1941 weather (ha)": x41.median(), "median burned, 2021 weather (ha)": x21.median(),
                 "median of the ratio 2021 / 1941": round(ratio.median(), 2), "seeds with ratio >= 3": int((ratio >= 3).sum()),
                 "seeds with ratio < 1": int((ratio < 1).sum())})
t3 = pd.DataFrame(rows).set_index("run")
t3
""")
code(r"""
fig, axes = plt.subplots(1, 2, figsize=(8.6, 3.6))
ax = axes[0]
for i, (name, (a, b)) in enumerate(pairs.items()):
    x41, x21 = R[a]["burned-ha"], R[b]["burned-ha"]
    ax.scatter(x41, x21, s=18, alpha=0.85, label=name)
lim = 12000
ax.plot([0, lim], [0, lim], color="#aaaaaa", lw=1); ax.set_xlim(0, lim); ax.set_ylim(0, lim)
ax.set_xlabel("Burned under 1941 weather (ha)"); ax.set_ylabel("Burned under 2021 weather (ha)")
ax.legend(frameon=False, fontsize=7, loc="lower right"); ax.set_title("One dot per seed (gray: equal)", loc="left", fontsize=9)
ax = axes[1]
for i, (name, r) in enumerate(ratios.items()):
    ax.plot(i + (np.arange(20) - 9.5) * 0.02, r.values, "o", ms=3.5)
    ax.plot([i - 0.3, i + 0.3], [r.median()] * 2, color="#333333")
ax.axhline(1, color="#aaaaaa", lw=1); ax.set_xticks(range(3), ["design's\nday 0", "own\nday 0", "airport"], fontsize=8)
ax.set_ylim(0, 1.2); ax.set_ylabel("Ratio 2021 / 1941, seed by seed"); ax.set_title("The ratio stays under 1 (claim asked 5)", loc="left", fontsize=9)
fig.tight_layout()
""")
md(r"Every seed sits below the equal line under every weather source: the claim made in advance (2021 burning at least 5 times as much) failed, and the model's 1941 weather burns more. The 2014b-grid row of the Info's table needs the internal-use grid's results; see the optional cell below.")
code(r"""
import os
opt = "data/internal-2014b"
if os.path.isdir(opt):
    print("2014b-grid tables found:", sorted(os.listdir(opt)))
else:
    print("The 2014b-grid run tables are not shipped (the grid's agreement allows internal use only); that row of the Info's table is not recomputed here.")
""")

# ---------------------------------------------------------------- 4 splices
md(r"""
## 4. The splices

**Claim.** Burned area as a share of the full 2021 run, seed by seed (median): weather of 1941 up to day 0, then 2021: 1.080; 2021 then 1941: 2.331. Handing the fires to 1941's weather after day 0 burned more than 2021's full run did.
""")
code(r"""
full21 = R["h7-2021"]["burned-ha"]
sp1 = R["h8-1941-then-2021"]["burned-ha"] / full21
sp2 = R["h8-2021-then-1941"]["burned-ha"] / full21
t4 = pd.DataFrame({"median share of the full 2021 area": [sp1.median(), sp2.median()],
                   "min": [sp1.min(), sp2.min()], "max": [sp1.max(), sp2.max()],
                   "seeds above 1": [int((sp1 > 1).sum()), int((sp2 > 1).sum())]},
                  index=["1941 up to day 0, then 2021", "2021 up to day 0, then 1941"]).round(3)
t4
""")
code(r"""
fig, ax = plt.subplots(figsize=(6, 3.2))
for i, s in enumerate((sp1, sp2)):
    ax.plot(i + (np.arange(20) - 9.5) * 0.02, s.values, "o", ms=4, color=[C41, C21][i])
    ax.plot([i - 0.3, i + 0.3], [s.median()] * 2, color="#333333")
ax.axhline(1, color="#aaaaaa", lw=1)
ax.set_xticks([0, 1], ["1941 then 2021", "2021 then 1941"]); ax.set_ylabel("Burned, share of the full 2021 run")
fig.tight_layout()
""")
md(r"The weather after day 0 is what moves the total: the splice that ends in 1941's weather burns more than twice as much as 2021's full run, the one that ends in 2021's weather burns about as much.")

# ---------------------------------------------------------------- 5 Lytton
md(r"""
## 5. Lytton 2021

**Claim.** On the 2026 fuel grid, the run burned 8887 ha, and only 29 ha of them are inside the mapped perimeter (83,607 ha): the fuels inside the perimeter are mostly mapped as ground that no longer burns, so the test cannot succeed. The 2014b-grid row (148,504 ha, 1.78 times the mapped area; 85% of the perimeter burned; overlap 0.61; village reached 1.4 hours after the start) comes from the internal-use grid and is not recomputed here.
""")
code(r"""
lm = R["h5b-lytton"].iloc[0]["lytton-metrics"]
labels = ["burned (ha)", "mapped perimeter (ha)", "burned inside the perimeter (ha)", "Sorensen overlap", "hours until the village is reached (-1: never)",
          "share of the perimeter that cannot burn on this grid", "meters the start moved to burnable ground"]
t5 = pd.DataFrame({"value": dict(zip(labels, lm))})
t5
""")
code(r"""
v = dict(zip(labels, lm))
fig, ax = plt.subplots(figsize=(6.2, 2.6))
ax.barh(["mapped perimeter", "burned (model)", "burned inside the perimeter"], [v["mapped perimeter (ha)"], v["burned (ha)"], v["burned inside the perimeter (ha)"]], color=["#aaaaaa", "#d9632b", "#2f7fbf"])
ax.set_xlabel("Hectares"); ax.set_title("Lytton, 2026 fuel grid, 2021 weather", loc="left", fontsize=10)
fig.tight_layout()
""")
md(r"On the 2026 grid the model's fire is a small fraction of the mapped one, almost all outside it, which is why the Info reports this test as not testable on that grid and does not tune it.")

# ---------------------------------------------------------------- 6 temperatures
md(r"""
## 6. ERA5 runs cold at Lytton

**Claim.** On the 2014b grid the run overshoots the perimeter, and ERA5's weather at Lytton runs about 7 degrees cold. This notebook reads that as the average, over the 2021 days with a station record, of the Lytton stations' daily mean temperature minus ERA5's daily mean for the Lytton window (the Info does not say which statistic it means).
""")
code(r"""
st = pd.read_csv("data/weather/stations-daily.csv", dtype={"climate_id": str})
st = st[st["climate_id"].isin(["1114746", "1114738"])].copy()
st["day"] = pd.to_datetime(st["date"]).dt.date
sm = st.groupby("day").agg(station_mean=("mean_temp_c", "mean"), station_max=("max_temp_c", "max"))
e = era5("lytton", "2021")
em = e.groupby("day").agg(era5_mean=("temp_c", "mean"), era5_max=("temp_c", "max"))
j = sm.join(em, how="inner").dropna()
j["mean difference"] = j["station_mean"] - j["era5_mean"]
j["max difference"] = j["station_max"] - j["era5_max"]
print("days compared:", len(j), "| mean difference in daily mean temperature (C):", round(j["mean difference"].mean(), 2),
      "| in daily maximum (C):", round(j["max difference"].mean(), 2))
fig, ax = plt.subplots(figsize=(6.6, 3.2))
ax.plot(j.index, j["station_mean"], "-", color="#c82828", lw=1.2, label="station (Lytton RCS, Lytton A), daily mean")
ax.plot(j.index, j["era5_mean"], "-", color="#2f7fbf", lw=1.2, label="ERA5, Lytton window, daily mean")
ax.set_ylabel("Temperature (C)"); ax.legend(frameon=False, fontsize=8); fig.autofmt_xdate()
fig.tight_layout()
""")
md(r"The reanalysis is cooler than the valley-floor stations on almost every day, by several degrees: 30 km cells of mountains, as the Info says.")

# ---------------------------------------------------------------- 7 suppression
md(r"""
## 7. Initial attack (the `suppression?` switch)

**Claim.** Crews reach each fire `attack-hours` after it starts and catch it if it is no larger than `catch-ha` (both assumptions). The Info reports: it caught at least one fire in every seed under 1941 weather, and it caught every fire under 2021 weather, the opposite of the claim made in advance (which expected the 2021 summer to be harder to fight).
""")
code(r"""
s41, s21 = R["h11-supp-1941"], R["h11-supp-2021"]
share = lambda d: d["caught-count"] / d["held-count"]
t7 = pd.DataFrame({
    "seeds with at least one fire caught (of 20)": [int((s41["caught-count"] >= 1).sum()), int((s21["caught-count"] >= 1).sum())],
    "seeds where every held fire was caught": [int((s41["caught-count"] == s41["held-count"]).sum()), int((s21["caught-count"] == s21["held-count"]).sum())],
    "median share of held fires caught": [round(share(s41).median(), 3), round(share(s21).median(), 3)],
    "median burned with attack (ha)": [s41["burned-ha"].median(), s21["burned-ha"].median()],
    "median burned without attack (ha)": [R["h6-1941"]["burned-ha"].median(), R["h7-2021"]["burned-ha"].median()],
}, index=["1941 weather", "2021 weather"])
print("burned with attack <= burned without, every seed: 1941", bool((s41["burned-ha"] <= R["h6-1941"]["burned-ha"]).all()),
      "| 2021", bool((s21["burned-ha"] <= R["h7-2021"]["burned-ha"]).all()))
t7
""")
code(r"""
fig, ax = plt.subplots(figsize=(6, 3.2))
for i, (lab, d, c) in enumerate((("1941 weather", s41, C41), ("2021 weather", s21, C21))):
    ax.plot(i + (np.arange(20) - 9.5) * 0.02, share(d).sort_index().values, "o", ms=4, color=c)
    ax.plot([i - 0.3, i + 0.3], [share(d).median()] * 2, color="#333333")
ax.set_xticks([0, 1], ["1941 weather", "2021 weather"]); ax.set_ylabel("Share of held fires caught"); ax.set_ylim(-0.05, 1.05)
fig.tight_layout()
""")
md(r"In 2021's weather the fires are small by the time crews arrive and nearly all are caught; in 1941's they have grown past the catch size in most seeds. That is the opposite of what the claim expected, and the Info reports it as such.")

# ---------------------------------------------------------------- check
md("## Check against the Info")
code(r"""
checks = []
def check(label, info, got, ok):
    checks.append((label, info, got, "OK" if ok else "DIFFERS"))
near = lambda x, y, tol: abs(x - y) <= tol

check("Rain, 1941, days +2 to +4", "about 1.4 mm", f"{rain41:.2f} mm", near(rain41, 1.4, 0.05))
check("2021 coast heat peak", "June 26 to 28", ", ".join(sorted(str(d)[5:] for d in top3)), sorted(str(d) for d in top3) == ["2021-06-26", "2021-06-27", "2021-06-28"])
check("Peak is one to three days before day 0", "1 to 3 days", f"{(DAY0['2021'] - pre.idxmax()).days} day(s) for the hottest day", 1 <= (DAY0["2021"] - pre.idxmax()).days <= 3)
check("Spread test: head arrival times", "equations reproduce the test case", f"largest difference {float(np.nanmax(np.abs(east - pred_east))):.2e} min", float(np.nanmax(np.abs(east - pred_east))) < 1e-9)
check("Spread test: back arrival times", "equations reproduce the test case", f"largest difference {float(np.nanmax(np.abs(west[1:11] - pred_west[1:11]))):.2e} min", float(np.nanmax(np.abs(west[1:11] - pred_west[1:11]))) < 1e-6)
for label, key, a41, a21, rr in (("ERA5, design's day 0", "ERA5, design's day 0", 5798, 2356, 0.40),
                                 ("ERA5, each window's own day 0", "ERA5, each window's own day 0", 3979, 2806, 0.71),
                                 ("Airport temperatures and rain", "Vancouver airport temperatures and rain", 9966, 8362, 0.85)):
    row = t3.loc[key]
    # the median of 20 seeds can fall between two whole hectares (x.5); the Info prints it rounded to even, as "{:.0f}" does
    check(f"{label}: burned under 1941 weather", f"{a41} ha", f"{row['median burned, 1941 weather (ha)']:.0f} ha", f"{row['median burned, 1941 weather (ha)']:.0f}" == str(a41))
    check(f"{label}: burned under 2021 weather", f"{a21} ha", f"{row['median burned, 2021 weather (ha)']:.0f} ha", f"{row['median burned, 2021 weather (ha)']:.0f}" == str(a21))
    check(f"{label}: ratio", f"{rr:.2f}", f"{row['median of the ratio 2021 / 1941']:.2f}", row["median of the ratio 2021 / 1941"] == rr)
r1 = t3.loc["ERA5, design's day 0", "median of the ratio 2021 / 1941"]
check("1941 weather burns about two and a half times as much as 2021's", "about 2.5", f"{1 / r1:.2f}", near(1 / r1, 2.5, 0.1))
check("With own day 0 or airport records the gap narrows but 1941 still burns more", "ratios 0.71 and 0.85, under 1 in every seed",
      f"under 1 in {int(t3.loc[[k for k in t3.index[1:]], 'seeds with ratio < 1'].min())} to 20 seeds",
      bool((t3.loc[list(t3.index[1:]), "seeds with ratio < 1"] == 20).all()))
check("Claim of ratio at least 5 failed in every check", "failed", f"seeds with ratio >= 3: {int(t3['seeds with ratio >= 3'].sum())} of 60", int(t3["seeds with ratio >= 3"].sum()) == 0)
check("Splice 1941 then 2021 (share of full 2021)", "1.080", f"{sp1.median():.3f}", round(sp1.median(), 3) == 1.080)
check("Splice 2021 then 1941 (share of full 2021)", "2.331", f"{sp2.median():.3f}", round(sp2.median(), 3) == 2.331)
check("Splice to 1941 burns more than 2021's full run", "more", f"{int((sp2 > 1).sum())} of 20 seeds above 1", bool((sp2 > 1).all()))
check("Lytton, 2026 grid: burned", "8887 ha", f"{v['burned (ha)']:g} ha", v["burned (ha)"] == 8887)
check("Lytton, 2026 grid: inside the mapped perimeter", "29 ha", f"{v['burned inside the perimeter (ha)']:g} ha", v["burned inside the perimeter (ha)"] == 29)
check("Lytton: mapped perimeter", "83,607 ha", f"{v['mapped perimeter (ha)']:,.0f} ha", v["mapped perimeter (ha)"] == 83607)
check("ERA5 cold at Lytton", "about 7 degrees", f"{j['mean difference'].mean():.1f} (daily mean temperature, 2021)", near(j["mean difference"].mean(), 7, 0.5))
check("Attack caught at least one fire in every seed (1941 weather)", "every seed", f"{int((s41['caught-count'] >= 1).sum())} of 20", bool((s41["caught-count"] >= 1).all()))
check("Attack caught every fire under 2021 weather", "every fire", f"every held fire caught in {int((s21['caught-count'] == s21['held-count']).sum())} of 20 seeds; median share {share(s21).median():.3f}",
      bool((s21["caught-count"] == s21["held-count"]).all()))
res = pd.DataFrame(checks, columns=["Number", "Info says", "Computed", "Result"])
print(res["Result"].value_counts().to_dict())
res
""")

md(r"""
## Limits

- **Not a re-run.** The notebook reads saved runs and weather files; it cannot show that the model produces them.
- **The 2014b grid.** Its results (the fourth row of the Info's table and the Lytton row on that grid) are not shipped, so they are not recomputed here.
- **Fire weather.** The model computes the Canadian Fire Weather Index System hour by hour. The saved tables carry only the highest index of each run, not the daily series, so the Info's sentence that 1941's fire weather stays above 2021's for five days after day 0 is not recomputed.
- **Fire shapes.** The tables hold fire sizes, not maps. The picture of the burned North Shore and Lytton comes from live runs and is not reproduced.
- **A weather reanalysis, not observations.** ERA5 has 30 km cells and no valley winds; section 6 shows how far it runs below the stations.
- **What the claims mean.** The model is a teaching and research model, not a forecast, and the comparison is a finding about these weather series and this model, not a verdict on history.

## How to run it

Run the cells from top to bottom. It reads only the files in `data/`, needs no network, and takes a few seconds. It uses pandas, numpy and matplotlib.
""")

nb = nbf.v4.new_notebook()
nb["cells"] = cells
nb["metadata"] = {"kernelspec": {"display_name": "Python 3", "language": "python", "name": "python3"}, "language_info": {"name": "python"}}
nbf.write(nb, out)
print("wrote", out)
