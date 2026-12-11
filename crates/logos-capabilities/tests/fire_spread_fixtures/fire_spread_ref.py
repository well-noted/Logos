"""Reference implementation of the fire-spread specification.

Plain Python 3, standard library only. It is the definition the spec's fixtures come from: every
operation is written in the order the spec fixes, so a NetLogo or Rust version that follows the
spec gives the same bits.

    python fire_spread_ref.py            write the fixture CSVs beside this file and print a summary
    python fire_spread_ref.py --trace F  also write every exp, ln and pow call (arguments and result,
                                         as hex bits) to F, for checking against Java's StrictMath

exp and ln are fdlibm's, written out below (Java's StrictMath, which NetLogo uses); a power is
exp(y * ln x). The trace file lets a run be checked against Java's StrictMath (spec, section 6).
"""
import hashlib
import heapq
import math
import pathlib
import struct
import sys
from fractions import Fraction

TRACE = []


def _rec(name, args, result):
    TRACE.append((name, args, result))
    return result


# ---------------------------------------------------------------- StrictMath (fdlibm 5.3) exp and log
# Java defines StrictMath.exp and StrictMath.log as fdlibm 5.3's e_exp.c and e_log.c; NetLogo's
# `exp` and `ln` are those. Python's math module uses the platform's library, which differs in the
# last bit for some arguments, so the two are written out here, step for step as fdlibm does them.
# fdlibm: Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved. Developed at SunSoft,
# a Sun Microsystems, Inc. business. Permission to use, copy, modify, and distribute this software
# is freely granted, provided that this notice is preserved.

def _bits(x):
    return struct.unpack(">Q", struct.pack(">d", x))[0]


def _from_bits(b):
    return struct.unpack(">d", struct.pack(">Q", b & 0xFFFFFFFFFFFFFFFF))[0]


def _high(x):
    return _bits(x) >> 32


def _signed32(u):
    return u - (1 << 32) if u & 0x80000000 else u


def _with_high(x, high):
    return _from_bits(((high & 0xFFFFFFFF) << 32) | (_bits(x) & 0xFFFFFFFF))


LN2_HI = _from_bits(0x3FE62E42FEE00000)
LN2_LO = _from_bits(0x3DEA39EF35793C76)
TWO54 = _from_bits(0x4350000000000000)
ONE_THIRD = _from_bits(0x3FD5555555555555)
LG1 = _from_bits(0x3FE5555555555593)
LG2 = _from_bits(0x3FD999999997FA04)
LG3 = _from_bits(0x3FD2492494229359)
LG4 = _from_bits(0x3FCC71C51D8E78AF)
LG5 = _from_bits(0x3FC7466496CB03DE)
LG6 = _from_bits(0x3FC39A09D078C69F)
LG7 = _from_bits(0x3FC2F112DF3E5244)
INV_LN2 = _from_bits(0x3FF71547652B82FE)
EXP_OVER = _from_bits(0x40862E42FEFA39EF)
EXP_UNDER = _from_bits(0xC0874910D52D3051)
TWO_M1000 = _from_bits(0x0170000000000000)
P1 = _from_bits(0x3FC555555555553E)
P2 = _from_bits(0xBF66C16C16BEBD93)
P3 = _from_bits(0x3F11566AAF25DE2C)
P4 = _from_bits(0xBEBBBD41C5D26BF1)
P5 = _from_bits(0x3E66376972BEA4D0)


def strict_log(x):
    hx = _signed32(_high(x))
    lx = _bits(x) & 0xFFFFFFFF
    k = 0
    if hx < 0x00100000:
        if ((hx & 0x7FFFFFFF) | lx) == 0:
            return -math.inf
        if hx < 0:
            return math.nan
        k -= 54
        x *= TWO54
        hx = _signed32(_high(x))
    if hx >= 0x7FF00000:
        return x + x
    k += (hx >> 20) - 1023
    hx &= 0x000FFFFF
    i = (hx + 0x95F64) & 0x00100000
    x = _with_high(x, hx | (i ^ 0x3FF00000))
    k += i >> 20
    f = x - 1.0
    dk = float(k)
    if (0x000FFFFF & (2 + hx)) < 3:
        if f == 0.0:
            return 0.0 if k == 0 else dk * LN2_HI + dk * LN2_LO
        r = f * f * (0.5 - ONE_THIRD * f)
        return f - r if k == 0 else dk * LN2_HI - ((r - dk * LN2_LO) - f)
    s = f / (2.0 + f)
    z = s * s
    w = z * z
    t1 = w * (LG2 + w * (LG4 + w * LG6))
    t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)))
    r = t2 + t1
    if ((hx - 0x6147A) | (0x6B851 - hx)) > 0:
        hfsq = 0.5 * f * f
        if k == 0:
            return f - (hfsq - s * (hfsq + r))
        return dk * LN2_HI - ((hfsq - (s * (hfsq + r) + dk * LN2_LO)) - f)
    if k == 0:
        return f - s * (f - r)
    return dk * LN2_HI - ((s * (f - r) - dk * LN2_LO) - f)


def strict_exp(x):
    hx = _high(x)
    negative = hx >> 31 == 1
    hx &= 0x7FFFFFFF
    if hx >= 0x40862E42:
        if hx >= 0x7FF00000:
            if ((hx & 0x000FFFFF) | (_bits(x) & 0xFFFFFFFF)) != 0:
                return x + x
            return 0.0 if negative else x
        if x > EXP_OVER:
            return math.inf
        if x < EXP_UNDER:
            return 0.0
    hi = lo = 0.0
    k = 0
    if hx > 0x3FD62E42:
        if hx < 0x3FF0A2B2:
            if negative:
                hi, lo, k = x + LN2_HI, -LN2_LO, -1
            else:
                hi, lo, k = x - LN2_HI, LN2_LO, 1
        else:
            k = int(INV_LN2 * x + (-0.5 if negative else 0.5))
            t = float(k)
            hi = x - t * LN2_HI
            lo = t * LN2_LO
        x = hi - lo
    elif hx < 0x3E300000:
        return 1.0 + x
    t = x * x
    c = x - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))))
    if k == 0:
        return 1.0 - ((x * c) / (c - 2.0) - x)
    y = 1.0 - ((lo - (x * c) / (2.0 - c)) - hi)
    if k >= -1021:
        return _with_high(y, _high(y) + (k << 20))
    return _with_high(y, _high(y) + ((k + 1000) << 20)) * TWO_M1000


def s_exp(x):
    return _rec("exp", (x,), strict_exp(x))


def s_ln(x):
    return _rec("log", (x,), strict_log(x))


def s_pow(x, y):
    """A power with a non-integer exponent is defined as exp(y * ln x), never as pow (spec 6.2)."""
    return s_exp(y * s_ln(x))


# ---------------------------------------------------------------- fuels (FBP)
# code: (name, a, b, c, q, bui0), from ST-X-3's parameter table (printed p. 60).
FUELS = {
    1: ("C-7", 45.0, 0.0305, 2.0, 0.85, 106.0),
    2: ("C-5", 30.0, 0.0697, 4.0, 0.80, 56.0),
}
NONFUEL = 0


# ---------------------------------------------------------------- terrain (Horn 1981, logos-landscape's rule)
def horn_gradient(z, width, height, cell):
    """(zx, zy) per cell: rise per meter to the east and to the north. Row 0 is the north edge.
    A neighbor past the edge counts as the center value (logos-landscape's edge_estimates)."""
    out = []
    eight = 8.0 * cell
    for r in range(height):
        for c in range(width):
            e = z[r * width + c]

            def at(dr, dc):
                rr, cc = r + dr, c + dc
                if 0 <= rr < height and 0 <= cc < width:
                    return z[rr * width + cc]
                return e

            a, b, cc_ = at(-1, -1), at(-1, 0), at(-1, 1)
            d, f = at(0, -1), at(0, 1)
            g, h, i = at(1, -1), at(1, 0), at(1, 1)
            zx = ((cc_ + 2.0 * f + i) - (a + 2.0 * d + g)) / eight
            zy = ((a + 2.0 * b + cc_) - (g + 2.0 * h + i)) / eight
            out.append((zx, zy))
    return out


# ---------------------------------------------------------------- FBP surface spread for one cell
# Every equation below is checked against ST-X-3 (with its 1994 errata) and GLC-X-10 (spec, section 1.1);
# each function names its equations. check_glc_x10.py runs GLC-X-10's published test cases.
def ffmc_moisture(ffmc):  # ST-X-3 eq. 46
    return 147.2 * (101.0 - ffmc) / (59.5 + ffmc)


def f_ffmc(m):  # ST-X-3 eq. 45
    return 91.9 * s_exp(-0.1386 * m) * (1.0 + s_pow(m, 5.31) / 49300000.0)


def f_wind(w):  # ST-X-3 eqs. 53 and 53a
    if w > 40.0:
        return 12.0 * (1.0 - s_exp(-0.0818 * (w - 28.0)))
    return s_exp(0.05039 * w)


def rsi(fuel, isi, cf=None):
    """ST-X-3 eq. 26 (C-1 to C-5, C-7, D-1, S-1 to S-3); for grass (O-1a, O-1b) eq. 36, times the
    curing factor CF."""
    _, a, b, c, _, _ = fuel
    r = a * s_pow(1.0 - s_exp(-b * isi), c)
    return r if cf is None else r * cf


def bui_effect(fuel, bui):
    """ST-X-3 eq. 54. BUI = 0 (where 1/BUI has no value) gives 1: the spec's guard, not the report's."""
    _, _, _, _, q, bui0 = fuel
    if bui <= 0.0:
        return 1.0
    return s_exp(50.0 * s_ln(q) * (1.0 / bui - 1.0 / bui0))


def slope_factor(gs):
    """GLC-X-10 eqs. 39a and 39b (ST-X-3 eq. 39 capped at 60%, revised to 70%)."""
    if gs >= 70.0:
        return 10.0
    return s_exp(3.533 * s_pow(gs / 100.0, 1.2))


def isf_of(fuel, rsf, cf=None):
    """GLC-X-10 eqs. 41a and 41b (43a and 43b for grass, with CF x a)."""
    _, a, b, c, _, _ = fuel
    top = a if cf is None else cf * a
    inner = 1.0 - s_pow(rsf / top, 1.0 / c)
    if inner < 0.01:
        return s_ln(0.01) / (0.0 - b)
    return s_ln(inner) / (0.0 - b)


def wse_of(isf, ff):
    """GLC-X-10 eqs. 44a to 44e. Above 0.999 x ISImax (ISImax = 2.496 x f(F)) the ISF is set to
    0.999 x ISImax before eq. 44b, as GLC-X-10's text says (p. 13); eq. 44c's 112.45 is that value
    rounded (28 - ln(0.001) / 0.0818 = 112.447...), and the report's test case 2 needs the unrounded one."""
    wse1 = s_ln(isf / (0.208 * ff)) / 0.05039
    if wse1 <= 40.0:
        return wse1
    top = 0.999 * (2.496 * ff)
    if isf > top:
        isf = top
    return 28.0 - s_ln(1.0 - isf / (2.496 * ff)) / 0.0818


def _spread(rsi_at, isf, ff, be, u, v, zx, zy, grass):
    """Shared tail of the FBP calculation: the net wind (ST-X-3 eqs. 47 to 49, as vectors), ISI
    (52, 53, 53a), the head rate (55), the back rate (75 to 77, with the 1994 erratum), and LB
    (79, or 80a/80b for grass)."""
    gnorm = math.sqrt(zx * zx + zy * zy)
    wx, wy = u, v
    if gnorm > 0.0:
        wse = wse_of(isf, ff)
        wx = u + (wse * zx) / gnorm
        wy = v + (wse * zy) / gnorm
    wsv = math.sqrt(wx * wx + wy * wy)
    isi = 0.208 * f_wind(wsv) * ff
    ros = rsi_at(isi) * be
    out = {"wsv": wsv, "isi": isi, "be": be, "ros": ros}
    if wsv == 0.0:
        out.update(bros=ros, lb=1.0, hx=0.0, hy=0.0)
        return out
    bisi = 0.208 * s_exp(-0.05039 * wsv) * ff
    out["bros"] = rsi_at(bisi) * be
    if grass:
        out["lb"] = 1.1 * s_pow(wsv, 0.464) if wsv >= 1.0 else 1.0
    else:
        out["lb"] = 1.0 + 8.729 * s_pow(1.0 - s_exp(-0.030 * wsv), 2.155)
    out["hx"], out["hy"] = wx / wsv, wy / wsv
    return out


def _state(d):
    return (d["ros"], d["bros"], d["lb"], d["hx"], d["hy"], d["wsv"])


def fbp_cell(fuel, ffmc, bui, u, v, zx, zy, cf=None, detail=False):
    """The cell's spread state: (ros, bros, lb, hx, hy, wsv), rates in m/min, (hx, hy) the head
    direction as a unit vector (east, north), wsv in km/h. u, v: wind toward east and north, km/h.
    cf: the grass curing factor (O-1a, O-1b), else None. detail=True returns a dict with the
    intermediate values too (sf, isf, isi, be)."""
    m = ffmc_moisture(ffmc)
    ff = f_ffmc(m)
    be = bui_effect(fuel, bui)
    gnorm = math.sqrt(zx * zx + zy * zy)
    sf, isf = 1.0, None
    if gnorm > 0.0:
        sf = slope_factor(100.0 * gnorm)
        isz = 0.208 * ff
        rsf = rsi(fuel, isz, cf) * sf
        isf = isf_of(fuel, rsf, cf)
    d = _spread(lambda i: rsi(fuel, i, cf), isf, ff, be, u, v, zx, zy, cf is not None)
    d.update(sf=sf, isf=isf)
    return d if detail else _state(d)


def fbp_mixed(kind, pc, ffmc, bui, u, v, zx, zy, c2, d1, detail=True):
    """M-1 (ST-X-3 eq. 27) and M-2 (eq. 28) with percent conifer pc; the slope by GLC-X-10 eq. 42a;
    q 0.80 and BUI0 50 (ST-X-3 p. 60)."""
    m = ffmc_moisture(ffmc)
    ff = f_ffmc(m)
    be = bui_effect(("M", 0.0, 0.0, 0.0, 0.80, 50.0), bui)
    deciduous = 1.0 if kind == "M-1" else 0.2

    def rsi_m(i):
        return (pc / 100.0) * rsi(c2, i) + deciduous * ((100.0 - pc) / 100.0) * rsi(d1, i)
    gnorm = math.sqrt(zx * zx + zy * zy)
    sf, isf = 1.0, None
    if gnorm > 0.0:
        sf = slope_factor(100.0 * gnorm)
        isz = 0.208 * ff
        isf = (pc / 100.0) * isf_of(c2, rsi(c2, isz) * sf) + (1.0 - pc / 100.0) * isf_of(d1, rsi(d1, isz) * sf)
    d = _spread(rsi_m, isf, ff, be, u, v, zx, zy, False)
    d.update(sf=sf, isf=isf)
    return d if detail else _state(d)


def rate(state, ux, uy):
    """Rate of spread (m/min) toward the unit direction (ux, uy): the distance, per minute, from the
    ignition point to the ellipse along that direction, the ignition point lying on the major axis,
    BROS from the back of the ellipse (GLC-X-10 eq. 94, written without trigonometry)."""
    ros, bros, lb, hx, hy, wsv = state
    if wsv == 0.0:
        return ros
    p = ux * hx + uy * hy
    q = ux * hy - uy * hx
    k = p * p + (q * q) * (lb * lb)
    cc = (ros - bros) / 2.0
    return (cc * p + math.sqrt((cc * cc) * (p * p) + k * (ros * bros))) / k


# ---------------------------------------------------------------- moves and crossing weights
def crossing(dx, dy):
    """The cells a straight move from a cell's center to (dx, dy) cells away crosses, in order
    from the start, as ((dcol, drow_south), weight) with integer weights over a common
    denominator. dx counts east, dy counts south (rows). Segments of zero length (a corner) drop out."""
    ts = {Fraction(0), Fraction(1)}
    for n, d in ((dx, 0), (dy, 1)):
        if n != 0:
            for k in range(abs(n)):
                ts.add(Fraction(2 * k + 1, 2 * abs(n)))
    ts = sorted(ts)
    parts = []
    for t0, t1 in zip(ts, ts[1:]):
        if t1 == t0:
            continue
        tm = (t0 + t1) / 2
        x, y = dx * tm, dy * tm
        cell = (math.floor(x + Fraction(1, 2)), math.floor(y + Fraction(1, 2)))
        parts.append((cell, t1 - t0))
    den = 1
    for _, f in parts:
        den = den * f.denominator // math.gcd(den, f.denominator)
    return [(cell, int(f * den)) for cell, f in parts], den


def moves(n):
    """The neighborhood: 8, 16 or 32 moves (dx east, dy south), clockwise by heading from north."""
    out = []
    for dx in range(-3, 4):
        for dy in range(-3, 4):
            if (dx, dy) == (0, 0) or math.gcd(abs(dx), abs(dy)) != 1:
                continue
            span = max(abs(dx), abs(dy))
            if n == 8 and span > 1 or n == 16 and span > 2 or n == 32 and span > 3:
                continue
            if n == 16 and span == 2 and min(abs(dx), abs(dy)) != 1:
                continue
            out.append((dx, dy))
    # clockwise from north: heading = atan2(east, north); sorted by exact comparison of
    # quadrant and cross product, so no floating point decides the order
    def key(m):
        dx, dy = m
        e, nth = dx, -dy
        quadrant = 0 if (e >= 0 and nth > 0) else 1 if (e > 0 and nth <= 0) else 2 if (e <= 0 and nth < 0) else 3
        return (quadrant, Fraction(e, nth) if quadrant in (0, 2) and nth != 0 else (Fraction(-nth, e) if e != 0 else 0))
    out.sort(key=key)
    return out


# ---------------------------------------------------------------- the travel-time core
def travel_time(width, height, cell, usable, sources, slowness, n, starts=(0.0,)):
    """Dijkstra over the grid. slowness(index, ux, uy, seg) gives the cost per meter (min/m for
    fire) in cell `index` toward the unit direction (ux east, uy north) while condition segment
    `seg` holds; segment s holds from starts[s] to starts[s + 1]. A move that is under way when the
    segment changes finishes the rest of its length at the next segment's cost. Returns arrival
    times (None where unreached)."""
    table = []
    for dx, dy in moves(n):
        parts, den = crossing(dx, dy)
        length = cell * math.sqrt(float(dx * dx + dy * dy))
        norm = math.sqrt(float(dx * dx + dy * dy))
        table.append((dx, dy, parts, float(den), length, dx / norm, (0 - dy) / norm))
    best = [math.inf] * (width * height)
    done = [False] * (width * height)
    heap = []
    for s in sorted(sources):
        if usable[s]:
            best[s] = 0.0
            heapq.heappush(heap, (0.0, s))
    while heap:
        t, i = heapq.heappop(heap)
        if done[i]:
            continue
        done[i] = True
        r, c = divmod(i, width)
        for dx, dy, parts, den, length, ux, uy in table:
            rr, cc = r + dy, c + dx
            if not (0 <= rr < height and 0 <= cc < width):
                continue
            j = rr * width + cc
            if done[j]:
                continue
            cells = [(r + pr) * width + (c + pc) for (pc, pr), _ in parts]
            if not all(usable[k] for k in cells):
                continue

            def move_time(seg):
                total = 0.0
                for idx, (k, (_, w)) in enumerate(zip(cells, parts)):
                    term = slowness(k, ux, uy, seg)
                    if w != 1:
                        term = float(w) * term
                    total = term if idx == 0 else total + term
                return (total / den) * length

            seg = 0
            for s_i, t0 in enumerate(starts):
                if t >= t0:
                    seg = s_i
            now, rest = t, 1.0
            while True:
                tau = move_time(seg)
                if seg + 1 == len(starts) or now + rest * tau <= starts[seg + 1]:
                    through = now + rest * tau
                    break
                rest = rest - (starts[seg + 1] - now) / tau
                now = starts[seg + 1]
                seg += 1
            if through < best[j]:
                best[j] = through
                heapq.heappush(heap, (through, j))
    return [best[i] if done[i] else None for i in range(width * height)]


# ---------------------------------------------------------------- fixtures
W = H = 21
CELL = 100.0
CENTER = 10 * W + 10


def fire_case(z, fuel_codes, ffmc, bui, weather, n):
    """weather: list of (t_start_min, u, v), the first at 0, piecewise constant."""
    grad = horn_gradient(z, W, H, CELL)
    usable = [code != NONFUEL for code in fuel_codes]
    states = []
    for t0, u, v in weather:
        states.append([fbp_cell(FUELS[code], ffmc, bui, u, v, *grad[i]) if usable[i] else None
                       for i, code in enumerate(fuel_codes)])
    starts = tuple(w[0] for w in weather)

    def slowness(k, ux, uy, seg):
        return 1.0 / rate(states[seg][k], ux, uy)

    return travel_time(W, H, CELL, usable, [CENTER], slowness, n, starts), states


def write_grid(path, values):
    lines = []
    for r in range(H):
        row = values[r * W:(r + 1) * W]
        lines.append(",".join("" if v is None else repr(v) for v in row))
    text = "\n".join(lines) + "\n"
    path.write_bytes(text.encode("utf-8"))
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def main():
    here = pathlib.Path(__file__).resolve().parent
    flat = [0.0] * (W * H)
    slope = [30.0 * (H - 1 - (i // W)) for i in range(W * H)]  # rises 30 m per 100 m to the north
    c7 = [1] * (W * H)
    brk = list(c7)
    for r in range(2, H):
        brk[r * W + 13] = NONFUEL  # a fuel break, one cell wide, open in rows 0 and 1
    east = [(0.0, 15.0, 0.0)]
    calm = [(0.0, 0.0, 0.0)]
    turn = [(0.0, 15.0, 0.0), (60.0, 0.0, 15.0)]  # wind toward east, then toward north after an hour
    cases = [
        ("S0-flat-calm", flat, c7, calm),
        ("S1-flat-wind", flat, c7, east),
        ("S2-slope-calm", slope, c7, calm),
        ("S3-slope-wind", slope, c7, east),
        ("S4-flat-wind-break", flat, brk, east),
        ("S5-flat-wind-turns", flat, c7, turn),
    ]
    summary = []
    for name, z, fuel, weather in cases:
        for n in (8, 16, 32):
            arrival, states = fire_case(z, fuel, 90.0, 80.0, weather, n)
            digest = write_grid(here / f"{name}-n{n}.csv", arrival)
            summary.append((name, n, arrival, states, digest))
    # single-cell values
    m = ffmc_moisture(90.0)
    print("FFMC 90: m =", repr(m), " f(F) =", repr(f_ffmc(m)))
    print("C-7, BUI 80: BE =", repr(bui_effect(FUELS[1], 80.0)))
    print("flat, 15 km/h:", [repr(x) for x in fbp_cell(FUELS[1], 90.0, 80.0, 15.0, 0.0, 0.0, 0.0)])
    print("30% slope, calm:", [repr(x) for x in fbp_cell(FUELS[1], 90.0, 80.0, 0.0, 0.0, 0.0, 0.3)])
    print("30% slope, 15 km/h east:", [repr(x) for x in fbp_cell(FUELS[1], 90.0, 80.0, 15.0, 0.0, 0.0, 0.3)])
    for n in (8, 16, 32):
        print("moves", n, [(mv, crossing(*mv)) for mv in moves(n) if mv[0] >= 0 and mv[1] < 0][:6])
    for name, n, arrival, states, digest in summary:
        row = arrival[10 * W:11 * W]
        col = [arrival[r * W + 10] for r in range(H)]
        print(f"\n{name} n={n} sha256={digest}")
        print("  center row, cols 10..20:", ", ".join("-" if v is None else repr(v) for v in row[10:]))
        print("  center column, rows 10..0 (north):", ", ".join("-" if v is None else repr(v) for v in col[10::-1]))
        print("  reached:", sum(v is not None for v in arrival), " max:", repr(max(v for v in arrival if v is not None)))
    # closed-form check and grid-direction bias, homogeneous cases, cells 5 or more from any edge
    print("\nclosed-form check (homogeneous interior cells): max and mean |t_grid / t_exact - 1|")
    for name, n, arrival, states, digest in summary:
        if name not in ("S0-flat-calm", "S1-flat-wind", "S3-slope-wind", "S2-slope-calm"):
            continue
        worst, tot, cnt = 0.0, 0.0, 0
        for i, t in enumerate(arrival):
            r, c = divmod(i, W)
            if i == CENTER or not (3 <= r <= H - 4 and 3 <= c <= W - 4):
                continue
            ex, ny = (c - 10) * CELL, (10 - r) * CELL
            dist = math.sqrt(ex * ex + ny * ny)
            exact = dist / rate(states[0][CENTER], ex / dist, ny / dist)
            err = abs(t / exact - 1.0)
            worst = max(worst, err)
            tot += err
            cnt += 1
        print(f"  {name} n={n}: max {worst:.4%}, mean {tot / cnt:.4%}")
    print("\nisotropic grid bias in the limit (max over directions of path length / straight length - 1):")
    for n in (8, 16, 32):
        mv = [(dx, -dy) for dx, dy in moves(n) if dx >= 0 and -dy >= 0]
        worst = 0.0
        for step in range(1, 4500):
            ang = math.pi / 4 * step / 4500
            tx, ty = math.cos(ang), math.sin(ang)
            best = math.inf
            for a in mv:
                for b in mv:
                    det = a[0] * b[1] - a[1] * b[0]
                    if det == 0:
                        continue
                    la = (tx * b[1] - ty * b[0]) / det
                    lb_ = (a[0] * ty - a[1] * tx) / det
                    if la < -1e-12 or lb_ < -1e-12:
                        continue
                    best = min(best, la * math.hypot(*a) + lb_ * math.hypot(*b))
            worst = max(worst, best - 1.0)
        print(f"  {n} moves: {worst:.4%}")
    if "--trace" in sys.argv:
        out = pathlib.Path(sys.argv[sys.argv.index("--trace") + 1])
        seen = set()
        lines = []
        for name, args, result in TRACE:
            key = (name, args)
            if key in seen:
                continue
            seen.add(key)
            lines.append(" ".join([name] + [x.hex() for x in args] + [result.hex()]))
        out.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
        print(f"\n{len(lines)} distinct transcendental calls written to {out.name}")


if __name__ == "__main__":
    main()
