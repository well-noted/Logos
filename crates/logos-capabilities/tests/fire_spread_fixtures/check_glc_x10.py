"""Check fire_spread_ref.py's FBP surface spread against the published test cases of Wotton,
Alexander and Taylor (2009), Information Report GLC-X-10: inputs from Table 4 (p. 25), outputs
WSV, BE, SF, ISI and RSS (surface rate of spread, m/min) from Table 5 (p. 26), transcribed by hand
from the report. Also the elliptical rates of Table 3 (p. 20).

    python check_glc_x10.py

Only the surface fuel types the spec covers are checked: C-1 to C-5, C-7, D-1, S-1 to S-3
(equation 26), M-1 and M-2 (27, 28 and 42a), and O-1a and O-1b (36, 35a/b, 43a/b, 80). C-6 and
M-3/M-4 are not in the spec. The report prints three decimals; a case passes when every value
rounds to the printed one (|ours - printed| <= 0.0005, or 0.05 for one-decimal values).
"""
import math

import fire_spread_ref as f

# case: (fuel, FFMC, BUI, WS, WDIR (from), GS, SAZ, PC, C)
TABLE4 = {
    1: ("C-1", 90, 130, 20, 0, 15, 90, None, None),
    2: ("C-2", 97, 119, 20.4, 0, 75, 135, None, None),
    3: ("C-3", 95, 30, 50, 0, 0, 0, None, None),
    4: ("C-4", 85, 82, 0, None, 75, 135, None, None),
    5: ("C-5", 88, 56, 3.4, 0, 23, 0, None, None),
    7: ("C-7", 88.8, 15, 22.1, 270, 15, 180, None, None),
    8: ("D-1", 98, 100, 50, 270, 35, 180, None, None),
    9: ("M-1", 90, 40, 15.5, 180, 25, 0, 55, None),
    10: ("M-2", 97, 150, 41, 180, 50, 20, 10, None),
    13: ("O-1a", 95, 20, 35, 180, 50, 90, None, 90),
    14: ("O-1b", 85, 40, 0.5, 180, 0, None, None, 55),
    15: ("O-1b", 95, 40, 35, 180, 10, 90, None, 45),
    16: ("S-1", 95, 130, 15, 180, 20, 45, None, None),
    17: ("S-2", 87, 63, 0, 0, 0, 0, None, None),
    18: ("S-3", 89, 20, 0, 0, 30, 90, None, None),
}
# case: (WSV, BE, SF, ISI, RSS)
TABLE5 = {
    1: (20.086, 1.033, 1.437, 11.796, 5.569),
    2: (127.689, 1.137, 10.00, 136.138, 121.104),
    3: (50, 0.781, 1, 86.707, 80.517),
    4: (32.997, 1.034, 10.00, 11.113, 16.657),
    5: (0.004, 1, 1.832, 3.219, 0.049),
    7: (22.429, 0.628, 1.437, 11.175, 2.358),
    8: (52.425, 1.118, 2.725, 134.432, 31.212),
    9: (24.753, 0.946, 1.953, 14.924, 13.307),
    10: (65.616, 1.16, 4.654, 129.9, 18.057),
    13: (46.175, 1, 4.654, 80.396, 134.693),
    14: (0.5, 1, 1, 2.161, 0.402),
    15: (35.135, 1, 1.25, 50.849, 13.299),
    16: (22.511, 1.307, 1.669, 26.915, 45.111),
    17: (0, 1, 1, 2.789, 1.012),
    18: (6.224, 0.775, 2.3, 5.083, 1.399),
}
PARAMS = {  # ST-X-3 p. 60
    "C-1": (90, 0.0649, 4.5, 0.90, 72), "C-2": (110, 0.0282, 1.5, 0.70, 64), "C-3": (110, 0.0444, 3.0, 0.75, 62),
    "C-4": (110, 0.0293, 1.5, 0.80, 66), "C-5": (30, 0.0697, 4.0, 0.80, 56), "C-7": (45, 0.0305, 2.0, 0.85, 106),
    "D-1": (30, 0.0232, 1.6, 0.90, 32), "S-1": (75, 0.0297, 1.3, 0.75, 38), "S-2": (40, 0.0438, 1.7, 0.75, 63),
    "S-3": (55, 0.0829, 3.2, 0.75, 31), "O-1a": (190, 0.0310, 1.4, 1.00, 1), "O-1b": (250, 0.0350, 1.7, 1.00, 1),
    "M-1": (None, None, None, 0.80, 50), "M-2": (None, None, None, 0.80, 50),
}


def fuel(name):
    a, b, c, q, bui0 = PARAMS[name]
    return (name, float(a or 0), float(b or 0), float(c or 0), q, float(bui0))


def curing(cc):  # GLC-X-10 eqs. 35a, 35b
    return 0.005 * (f.s_exp(0.061 * cc) - 1.0) if cc < 58.8 else 0.176 + 0.02 * (cc - 58.8)


def case(n):
    name, ffmc, bui, ws, wdir, gs, saz, pc, cc = TABLE4[n]
    u = v = 0.0
    if ws and wdir is not None:
        waz = math.radians((wdir + 180) % 360)
        u, v = ws * math.sin(waz), ws * math.cos(waz)
    zx = zy = 0.0
    if gs:
        g = gs / 100.0
        s_ = math.radians(saz)
        zx, zy = g * math.sin(s_), g * math.cos(s_)
    if name in ("M-1", "M-2"):
        return f.fbp_mixed(name, pc, float(ffmc), float(bui), u, v, zx, zy, fuel("C-2"), fuel("D-1"))
    cf = curing(cc) if cc is not None else None
    return f.fbp_cell(fuel(name), float(ffmc), float(bui), u, v, zx, zy, cf=cf, detail=True)


def main():
    fails = 0
    for n in TABLE5:
        d = case(n)
        ours = (d["wsv"], d["be"], d["sf"], d["isi"], d["ros"])
        row = []
        for label, o, p in zip(("WSV", "BE", "SF", "ISI", "RSS"), ours, TABLE5[n]):
            decimals = len(repr(float(p)).split(".")[1]) if "." in repr(float(p)) else 0
            tol = 0.5 * 10 ** -max(decimals, 2) if label != "WSV" or p >= 1 else 0.0005
            ok = abs(o - p) <= tol + 1e-12
            fails += not ok
            row.append(f"{label} {o:.4f}/{p}{'' if ok else ' MISMATCH'}")
        print(f"case {n:2d} {TABLE4[n][0]:4s}  " + "  ".join(row))
    # Table 3: C-2, FFMC 92, WS 15, BUI 64, flat
    st = f.fbp_cell(fuel("C-2"), 92.0, 64.0, 15.0, 0.0, 0.0, 0.0)
    printed = {0: 17.16, 15: 14.29, 30: 9.72, 45: 6.6, 60: 4.78, 75: 3.71, 90: 3.07, 105: 2.67, 120: 2.43,
               135: 2.28, 150: 2.20, 165: 2.17, 180: 2.16}
    worst = 0.0
    for deg, p in printed.items():
        t = math.radians(deg)
        worst = max(worst, abs(f.rate(st, math.cos(t), math.sin(t)) - p))
    print(f"Table 3: ROS {st[0]:.4f} BROS {st[1]:.4f} LB {st[2]:.4f}; largest difference from the printed ROS(theta) {worst:.4f} m/min")
    print("failures:", fails)


if __name__ == "__main__":
    main()
