"""Reference implementation of the Logos memetics library (memetics.nls).

Plain Python 3, standard library only. It is the definition the fixtures in this folder come
from: every rule is written again here from the rules in the header of memetics.nls, drawing
from a port of NetLogo's own generator (MersenneTwisterFast), in the same order as the NetLogo
code, so that a NetLogo run from the same seed gives the same bits.

    python memetics_ref.py            write cases.json beside this file and print a summary
    python memetics_ref.py --check    check that cases.json is what this script writes now
"""
import json
import math
import pathlib
import struct
import sys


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




# ---------------------------------------------------------------- NetLogo's generator
class NetLogoRng:
    """MersenneTwisterFast as NetLogo 7.0.4 uses it: `random-seed n`, `random-float`, `random-normal`.

    MT19937 seeded with init_genrand (Knuth's multiplier 1812433253); a double is the 26 high
    bits of one word then the 27 high bits of the next (Luke's nextDouble; Matsumoto's genrand_res53
    takes 27 and 26 and gives a different double); a normal is the polar (Marsaglia) method with a
    cached second value, using fdlibm's log and an exactly rounded sqrt. `draws` counts the
    uniform doubles taken (a normal takes two or more per pair, none when it uses its cache).
    """

    N, M = 624, 397

    def __init__(self, seed):
        self.mt = [0] * self.N
        self.mt[0] = seed & 0xFFFFFFFF
        for i in range(1, self.N):
            p = self.mt[i - 1]
            self.mt[i] = (1812433253 * (p ^ (p >> 30)) + i) & 0xFFFFFFFF
        self.mti = self.N
        self.have_next = False
        self.next_gauss = 0.0
        self.draws = 0

    def _generate(self):
        mt = self.mt
        for k in range(self.N):
            y = (mt[k] & 0x80000000) | (mt[(k + 1) % self.N] & 0x7FFFFFFF)
            v = mt[(k + self.M) % self.N] ^ (y >> 1)
            if y & 1:
                v ^= 0x9908B0DF
            mt[k] = v
        self.mti = 0

    def _word(self):
        if self.mti >= self.N:
            self._generate()
        y = self.mt[self.mti]
        self.mti += 1
        y ^= y >> 11
        y ^= (y << 7) & 0x9D2C5680
        y ^= (y << 15) & 0xEFC60000
        y ^= y >> 18
        return y & 0xFFFFFFFF

    def double(self):
        """random-float 1"""
        a = self._word() >> 6
        b = self._word() >> 5
        self.draws += 1
        return (a * 134217728 + b) / 9007199254740992.0

    def normal(self):
        """random-normal 0 1"""
        if self.have_next:
            self.have_next = False
            return self.next_gauss
        while True:
            v1 = 2 * self.double() - 1
            v2 = 2 * self.double() - 1
            s = v1 * v1 + v2 * v2
            if s < 1 and s != 0:
                break
        mult = math.sqrt(-2 * strict_log(s) / s)
        self.next_gauss = v2 * mult
        self.have_next = True
        return v1 * mult

    def pick(self, n):
        """meme-pick-index n"""
        return math.floor(self.double() * n)


def in_order_sum(xs):
    t = 0
    for x in xs:
        t = t + x
    return t


def counts(xs):
    seen = []
    for x in xs:
        if x not in seen:
            seen.append(x)
    return [(v, sum(1 for y in xs if y == v)) for v in seen]


# ---------------------------------------------------------------- (a) neutral copying
def wf_step(rng, variants, mu, nxt):
    n = len(variants)
    out = []
    for _ in range(n):
        if rng.double() < mu:
            out.append(nxt)
            nxt += 1
        else:
            out.append(variants[rng.pick(n)])
    return out, nxt


def moran_step(rng, variants, mu, nxt):
    n = len(variants)
    dead = rng.pick(n)
    v = list(variants)
    if rng.double() < mu:
        v[dead] = nxt
        return v, nxt + 1
    v[dead] = variants[rng.pick(n)]
    return v, nxt


def copy_error(rng, x, abs_sd, weber):
    return x + rng.normal() * (abs_sd + weber * abs(x))


def wf_step_values(rng, values, abs_sd, weber):
    n = len(values)
    out = []
    for _ in range(n):
        parent = values[rng.pick(n)]
        out.append(copy_error(rng, parent, abs_sd, weber))
    return out


def heterozygosity(xs):
    n = len(xs)
    t = 0
    for _, c in counts(xs):
        f = c / n
        t = t + f * f
    return 1 - t


def ewens_expected_variants(n, theta):
    t = 0
    for i in range(n):
        t = t + theta / (theta + i)
    return t


def wf_expected_heterozygosity(n, mu):
    keep = (1 - mu) * (1 - mu)
    same = (keep / n) / (1 - keep * (1 - 1 / n))
    return (1 - 1 / n) * (1 - same)


# ---------------------------------------------------------------- (b) biases
def tie_break(rng, xs):
    if len(xs) == 1:
        return xs[0]
    return xs[rng.pick(len(xs))]


def bias_choose(rng, bias, demos, vals, s):
    if bias == "unbiased":
        return demos[rng.pick(len(demos))]
    if rng.double() >= s:
        return demos[rng.pick(len(demos))]
    if bias in ("conformist", "anti-conformist"):
        cs = counts(demos)
        target = max(c for _, c in cs) if bias == "conformist" else min(c for _, c in cs)
        return tie_break(rng, [v for v, c in cs if c == target])
    if bias == "prestige":
        top = max(vals)
        return tie_break(rng, [d for d, v in zip(demos, vals) if v == top])
    total = in_order_sum(vals)
    target = rng.double() * total
    run = 0
    for d, v in zip(demos, vals):
        run = run + v
        if target < run:
            return d
    return demos[-1]


def bias_step(rng, bias, variants, vals, k, s, mu, nxt):
    n = len(variants)
    out = []
    for _ in range(n):
        if rng.double() < mu:
            out.append(nxt)
            nxt += 1
        else:
            idx = [rng.pick(n) for _ in range(k)]
            demos = [variants[i] for i in idx]
            dvals = [vals[i] for i in idx] if vals else []
            out.append(bias_choose(rng, bias, demos, dvals, s))
    return out, nxt


def conformist_expected(p, s):
    return p + s * p * (1 - p) * (2 * p - 1)


def anticonformist_expected(p, s):
    return p - 2 * s * p * (1 - p) * (2 * p - 1)


def prestige_expected(p, s, k):
    none = 1
    for _ in range(k):
        none = none * (1 - p)
    return (1 - s) * p + s * (1 - none)


def content_expected(p, a, s):
    return (1 - s) * p + s * ((p * a) / (p * a + (1 - p)))


# ---------------------------------------------------------------- (c) Axelrod
def axelrod_overlap(a, b):
    return sum(1 for x, y in zip(a, b) if x == y) / len(a)


def axelrod_interact(rng, a, b):
    f = len(a)
    diff = [i for i, (x, y) in enumerate(zip(a, b)) if x != y]
    u = rng.double()
    overlap = (f - len(diff)) / f
    if u < overlap and diff:
        k = diff[rng.pick(len(diff))]
        new = list(a)
        new[k] = b[k]
        return new
    return a


def axelrod_step(rng, cultures, nbrs):
    a = rng.pick(len(cultures))
    ns = nbrs[a]
    if not ns:
        return cultures
    b = ns[rng.pick(len(ns))]
    new = axelrod_interact(rng, cultures[a], cultures[b])
    out = list(cultures)
    out[a] = new
    return out


def axelrod_regions(cultures, nbrs):
    seen = [False] * len(cultures)
    count = 0
    for s in range(len(cultures)):
        if seen[s]:
            continue
        count += 1
        seen[s] = True
        stack = [s]
        while stack:
            cur = stack.pop()
            for j in nbrs[cur]:
                if not seen[j] and cultures[j] == cultures[cur]:
                    seen[j] = True
                    stack.append(j)
    return count


def axelrod_active_links(cultures, nbrs):
    c = 0
    for i, ci in enumerate(cultures):
        for j in nbrs[i]:
            o = axelrod_overlap(ci, cultures[j])
            if 0 < o < 1:
                c += 1
    return c


def grid_nbrs(w, h):
    """Von Neumann neighbours on a w by h grid that does not wrap, agent index = y * w + x."""
    out = []
    for y in range(h):
        for x in range(w):
            ns = []
            for dx, dy in ((0, 1), (1, 0), (0, -1), (-1, 0)):
                if 0 <= x + dx < w and 0 <= y + dy < h:
                    ns.append((y + dy) * w + x + dx)
            out.append(ns)
    return out


# ---------------------------------------------------------------- (d) naming game
def ng_interact(rng, s, h, nxt):
    if not s:
        word = nxt
        s = [word]
        nxt += 1
    else:
        word = s[rng.pick(len(s))]
    if word in h:
        return [word], [word], nxt, True
    return s, h + [word], nxt, False


def ng_apply(inv, sp, hr, rng, nxt):
    s, h, nxt, ok = ng_interact(rng, inv[sp], inv[hr], nxt)
    out = list(inv)
    out[sp] = s
    out[hr] = h
    return out, nxt, ok


def ng_step_mixed(rng, inv, nxt):
    n = len(inv)
    sp = rng.pick(n)
    hr = rng.pick(n - 1)
    if hr >= sp:
        hr += 1
    return ng_apply(inv, sp, hr, rng, nxt)


def ng_step(rng, inv, nbrs, nxt):
    sp = rng.pick(len(inv))
    ns = nbrs[sp]
    if not ns:
        return inv, nxt, False
    hr = ns[rng.pick(len(ns))]
    return ng_apply(inv, sp, hr, rng, nxt)


def ng_converged(inv):
    return len(inv[0]) == 1 and all(w == inv[0] for w in inv)


# ---------------------------------------------------------------- (e) bounded confidence
def deffuant_pair(xi, xj, d, mu):
    if abs(xi - xj) < d:
        return xi + mu * (xj - xi), xj + mu * (xi - xj)
    return xi, xj


def deffuant_step(rng, xs, d, mu):
    n = len(xs)
    i = rng.pick(n)
    j = rng.pick(n - 1)
    if j >= i:
        j += 1
    a, b = deffuant_pair(xs[i], xs[j], d, mu)
    out = list(xs)
    out[i] = a
    out[j] = b
    return out


def hk_update(xs, eps):
    out = []
    for xi in xs:
        t = 0
        c = 0
        for xj in xs:
            if abs(xi - xj) <= eps:
                t = t + xj
                c += 1
        out.append(t / c)
    return out


def bc_cluster_sizes(xs, tol):
    sizes = []
    size = 0
    prev = 0
    for x in sorted(xs):
        if size == 0:
            size = 1
        elif x - prev > tol:
            sizes.append(size)
            size = 1
        else:
            size += 1
        prev = x
    if size > 0:
        sizes.append(size)
    return sizes


# ---------------------------------------------------------------- the fixture cases
# Each case is a NetLogo command (run in the host model of tests/memetics.rs, whose globals are
# res and who defines the grid-nbrs, ring-nbrs and make-agents helpers) that leaves its result
# in `res`, and the result this script computes. `next` is the next `random-float 1` the
# generator gives afterwards: it checks how many draws the rule took, not only what it made.
# Numbers are written as strings of repr(), which round-trip exactly.

def num(x):
    if isinstance(x, bool):
        return x
    if isinstance(x, (list, tuple)):
        return [num(v) for v in x]
    return repr(float(x))


CASES = []


def case(name, command, fn, seed, into=None):
    rng = NetLogoRng(seed if seed is not None else 0)
    result = fn(rng)
    nxt = repr(rng.double()) if seed is not None else None
    (CASES if into is None else into).append(
        {"name": name, "command": command, "expect": num(result), "next": nxt})


def seeded(seed, body):
    return f"random-seed {seed} {body}"


def make_cases():
    case("uniform-tape", seeded(42, "set res n-values 6 [ random-float 1 ]"),
         lambda r: [r.double() for _ in range(6)], 42)
    case("normal-tape", seeded(42, "set res n-values 7 [ random-normal 0 1 ]"),
         lambda r: [r.normal() for _ in range(7)], 42)
    case("pick-index", seeded(8, "set res n-values 12 [ meme-pick-index 7 ]"),
         lambda r: [r.pick(7) for _ in range(12)], 8)

    # (a) neutral copying
    case("wf-step", seeded(3, "set res meme-wf-step (n-values 15 [ i -> i ]) 0.2 15"),
         lambda r: list(wf_step(r, list(range(15)), 0.2, 15)), 3)

    def wf_many(r):
        v, nxt = [i % 3 for i in range(20)], 3
        for _ in range(40):
            v, nxt = wf_step(r, v, 0.05, nxt)
        return [v, nxt]
    case("wf-40-generations",
         seeded(5, "let w (list (n-values 20 [ i -> i mod 3 ]) 3) repeat 40 [ set w meme-wf-step (item 0 w) 0.05 (item 1 w) ] set res w"),
         wf_many, 5)

    def moran_many(r):
        v, nxt = list(range(10)), 10
        for _ in range(200):
            v, nxt = moran_step(r, v, 0.03, nxt)
        return [v, nxt]
    case("moran-200-steps",
         seeded(6, "let w (list (n-values 10 [ i -> i ]) 10) repeat 200 [ set w meme-moran-step (item 0 w) 0.03 (item 1 w) ] set res w"),
         moran_many, 6)

    case("copy-error", seeded(9, "set res n-values 5 [ i -> meme-copy-error (i + 1) 0.1 0.05 ]"),
         lambda r: [copy_error(r, i + 1, 0.1, 0.05) for i in range(5)], 9)

    def values_many(r):
        v = [i * 0.5 for i in range(10)]
        for _ in range(5):
            v = wf_step_values(r, v, 0.2, 0.01)
        return v
    case("wf-values-5-generations",
         seeded(2, "set res n-values 10 [ i -> i * 0.5 ] repeat 5 [ set res meme-wf-step-values res 0.2 0.01 ]"),
         values_many, 2)

    # (b) biases, one learner at a time
    demos, vals = [1, 2, 3, 3, 2], [0.5, 2, 1, 2, 0.1]
    for bias in ("unbiased", "conformist", "anti-conformist", "prestige", "content"):
        case(f"bias-choose-{bias}",
             seeded(11, f'set res n-values 24 [ meme-bias-choose "{bias}" [1 2 3 3 2] [0.5 2 1 2 0.1] 0.7 ]'),
             lambda r, b=bias: [bias_choose(r, b, demos, vals, 0.7) for _ in range(24)], 11)
    pop = [i % 5 for i in range(30)]
    pay = [(i % 5) + 1 for i in range(30)]
    for bias in ("unbiased", "conformist", "anti-conformist", "prestige", "content"):
        def gens(r, b=bias):
            v, nxt = list(pop), 5
            for _ in range(3):
                v, nxt = bias_step(r, b, v, pay, 5, 0.8, 0.02, nxt)
            return [v, nxt]
        case(f"bias-step-{bias}",
             seeded(12, f'let w (list (n-values 30 [ i -> i mod 5 ]) 5) repeat 3 [ set w meme-bias-step "{bias}" (item 0 w) (n-values 30 [ i -> (i mod 5) + 1 ]) 5 0.8 0.02 (item 1 w) ] set res w'),
             gens, 12)

    # (c) Axelrod, list version and agent version make the same numbers
    nb = grid_nbrs(4, 4)

    def axel(r):
        c = [[r.pick(4) for _ in range(3)] for _ in range(16)]
        for _ in range(300):
            c = axelrod_step(r, c, nb)
        return [c, axelrod_regions(c, nb), axelrod_active_links(c, nb)]
    axel_cmd = (
        "set res n-values 16 [ n-values 3 [ meme-pick-index 4 ] ] "
        "let m (grid-nbrs 4 4) "
        "repeat 300 [ set res meme-axelrod-step res m ] "
        "set res (list res (meme-axelrod-regions res m) (meme-axelrod-active-links res m))"
    )
    case("axelrod-list-300-steps", seeded(13, axel_cmd), axel, 13)
    agent_cmd = (
        "make-agents 4 4 3 4 "
        "let a sort turtles "
        "repeat 300 [ meme-axelrod-agent-step a [ t -> [nbrs] of t ] [ t -> [culture] of t ] [ [t c] -> ask t [ set culture c ] ] ] "
        "let cs map [ t -> [culture] of t ] a "
        "set res (list cs (meme-axelrod-regions cs (grid-nbrs 4 4)) (meme-axelrod-active-links cs (grid-nbrs 4 4)))"
    )
    case("axelrod-agent-300-steps", seeded(13, agent_cmd), axel, 13)

    # (d) naming game
    def ng_mixed(r):
        inv, nxt = [[] for _ in range(10)], 0
        for _ in range(300):
            inv, nxt, _ok = ng_step_mixed(r, inv, nxt)
        return [inv, nxt, sum(len(w) for w in inv)]
    case("naming-mixed-300-steps",
         seeded(14, "let w (list (n-values 10 [ i -> [] ]) 0 true) repeat 300 [ set w meme-ng-step-mixed (item 0 w) (item 1 w) ] set res (list (item 0 w) (item 1 w) (meme-ng-total-words (item 0 w)))"),
         ng_mixed, 14)
    ring = [[(i + 1) % 10, (i - 1) % 10] for i in range(10)]

    def ng_ring(r):
        inv, nxt = [[] for _ in range(10)], 0
        for _ in range(300):
            inv, nxt, _ok = ng_step(r, inv, ring, nxt)
        return [inv, nxt, ng_converged(inv)]
    case("naming-ring-300-steps",
         seeded(15, "let w (list (n-values 10 [ i -> [] ]) 0 true) repeat 300 [ set w meme-ng-step (item 0 w) (ring-nbrs 10) (item 1 w) ] set res (list (item 0 w) (item 1 w) (meme-ng-converged? (item 0 w)))"),
         ng_ring, 15)

    # (e) bounded confidence
    def deff(r):
        xs = [r.double() for _ in range(12)]
        for _ in range(200):
            xs = deffuant_step(r, xs, 0.3, 0.5)
        return [xs, bc_cluster_sizes(xs, 0.01)]
    case("deffuant-200-steps",
         seeded(4, "set res n-values 12 [ random-float 1 ] repeat 200 [ set res meme-deffuant-step res 0.3 0.5 ] set res (list res (meme-bc-cluster-sizes res 0.01))"),
         deff, 4)

    def hk(r):
        xs = [r.double() for _ in range(15)]
        for _ in range(5):
            xs = hk_update(xs, 0.25)
        return [xs, bc_cluster_sizes(xs, 1e-9)]
    case("hk-5-updates",
         seeded(16, "set res n-values 15 [ random-float 1 ] repeat 5 [ set res meme-hk-update res 0.25 ] set res (list res (meme-bc-cluster-sizes res 0.000000001))"),
         hk, 16)

    # helpers and expectations (no draws)
    case("expectations", "set res (list (meme-conformist-expected 0.3 0.8) (meme-anticonformist-expected 0.7 0.5) (meme-prestige-expected 0.4 0.6 3) (meme-content-expected 0.25 3 0.9) (meme-ewens-expected-variants 50 2) (meme-wf-expected-heterozygosity 50 0.02) (meme-heterozygosity [1 1 2 3 3 3]) (meme-richness [1 1 2 3 3 3]))",
         lambda r: [conformist_expected(0.3, 0.8), anticonformist_expected(0.7, 0.5), prestige_expected(0.4, 0.6, 3),
                    content_expected(0.25, 3, 0.9), ewens_expected_variants(50, 2), wf_expected_heterozygosity(50, 0.02),
                    heterozygosity([1, 1, 2, 3, 3, 3]), 3], None)
    case("deffuant-pair", "set res (list (meme-deffuant-pair 0.2 0.5 0.4 0.3) (meme-deffuant-pair 0.2 0.9 0.4 0.3))",
         lambda r: [list(deffuant_pair(0.2, 0.5, 0.4, 0.3)), list(deffuant_pair(0.2, 0.9, 0.4, 0.3))], None)


# ---------------------------------------------------------------- the ensembles
# Each is a procedure of the host model in tests/memetics.rs (named in `command`) that runs many
# seeded replicates; the Python below does the same sums in the same order, so NetLogo's number
# must equal this one bit for bit. The tests then compare it with the published or analytic
# target, with a stated tolerance (tests/memetics.rs).
ENSEMBLES = []


def ens(name, command, value):
    ENSEMBLES.append({"name": name, "command": command, "expect": num(value)})


def run_fixation(s0, reps, n, p0):
    wins = 0
    for r in range(reps):
        rng = NetLogoRng(s0 + r)
        v = [0] * p0 + [1] * (n - p0)
        nx = 2
        while len(set(v)) > 1:
            v, nx = wf_step(rng, v, 0, nx)
        if v[0] == 0:
            wins += 1
    return wins / reps


def run_diversity(s0, reps, n, mu, burn, gap, samples):
    hs = 0
    ks = 0
    cnt = 0
    for r in range(reps):
        rng = NetLogoRng(s0 + r)
        v, nx = list(range(n)), n
        for _ in range(burn):
            v, nx = wf_step(rng, v, mu, nx)
        for _ in range(samples):
            for _ in range(gap):
                v, nx = wf_step(rng, v, mu, nx)
            hs = hs + heterozygosity(v)
            ks = ks + len(set(v))
            cnt += 1
    return [hs / cnt, ks / cnt]


def run_value_variance(s0, reps, n, sd, burn, gap, samples):
    tot = 0
    cnt = 0
    for r in range(reps):
        rng = NetLogoRng(s0 + r)
        v = [0] * n
        for _ in range(burn):
            v = wf_step_values(rng, v, sd, 0)
        for _ in range(samples):
            for _ in range(gap):
                v = wf_step_values(rng, v, sd, 0)
            mn = in_order_sum(v) / n
            ss = 0
            for x in v:
                ss = ss + (x - mn) * (x - mn)
            tot = tot + ss / n
            cnt += 1
    return tot / cnt


def run_bias(seed, bias, p, s, trials):
    rng = NetLogoRng(seed)
    hits = 0
    for _ in range(trials):
        demos = [1 if rng.double() < p else 0 for _ in range(3)]
        vals = [2 if d == 1 else 1 for d in demos]
        if bias_choose(rng, bias, demos, vals, s) == 1:
            hits += 1
    return hits / trials


def run_content(seed, n_ones, n, a, s, trials):
    rng = NetLogoRng(seed)
    demos = [1] * n_ones + [0] * (n - n_ones)
    vals = [a if d == 1 else 1 for d in demos]
    hits = 0
    for _ in range(trials):
        if bias_choose(rng, "content", demos, vals, s) == 1:
            hits += 1
    return hits / trials


def run_axelrod(s0, reps, w, f, q):
    nb = grid_nbrs(w, w)
    tot = 0
    for r in range(reps):
        rng = NetLogoRng(s0 + r)
        c = [[rng.pick(q) for _ in range(f)] for _ in range(w * w)]
        steps = 0
        while steps < 400000 and axelrod_active_links(c, nb) > 0:
            for _ in range(1000):
                c = axelrod_step(rng, c, nb)
            steps += 1000
        tot = tot + axelrod_regions(c, nb)
    return tot / reps


def run_ng(s0, reps, n):
    tt = 0
    pk = 0
    for r in range(reps):
        rng = NetLogoRng(s0 + r)
        inv, nxt, ok = [[] for _ in range(n)], 0, False
        t = 0
        peak = 0
        every = max(1, n // 10)
        while True:
            inv, nxt, ok = ng_step_mixed(rng, inv, nxt)
            t += 1
            if t % every == 0:
                peak = max(peak, sum(len(w) for w in inv))
            if ok and ng_converged(inv):
                break
        tt = tt + t
        pk = pk + peak
    return [tt / reps, pk / reps]


def run_deffuant(s0, reps, n, steps, d, mu, minsize):
    tot = 0
    for r in range(reps):
        rng = NetLogoRng(s0 + r)
        xs = [rng.double() for _ in range(n)]
        for _ in range(steps):
            xs = deffuant_step(rng, xs, d, mu)
        tot = tot + len([s for s in bc_cluster_sizes(xs, 0.02) if s >= minsize])
    return tot / reps


def run_hk(n, eps, iters):
    xs = [(i + 0.5) / n for i in range(n)]
    for _ in range(iters):
        xs = hk_update(xs, eps)
    return len(bc_cluster_sizes(xs, 1e-6))


def make_ensembles():
    ens("fixation-n20-p0.3", "set res ens-fixation 100 200 20 6", run_fixation(100, 200, 20, 6))
    ens("diversity-n50-mu0.02", "set res ens-diversity 500 60 50 0.02 200 20 5", run_diversity(500, 60, 50, 0.02, 200, 20, 5))
    ens("value-variance-n30", "set res ens-value-variance 900 40 30 1 300 30 5", run_value_variance(900, 40, 30, 1, 300, 30, 5))
    for bias, p, s in (("conformist", 0.3, 0.8), ("conformist", 0.7, 0.8), ("anti-conformist", 0.7, 0.5),
                       ("anti-conformist", 0.3, 0.5), ("prestige", 0.3, 0.6)):
        ens(f"bias-{bias}-p{p}-s{s}", f'set res ens-bias 21 "{bias}" {p} {s} 20000', run_bias(21, bias, p, s, 20000))
    ens("content-p0.25-a3-s0.9", "set res ens-content 22 10 40 3 0.9 20000", run_content(22, 10, 40, 3, 0.9, 20000))
    for q in (2, 10, 30, 100):
        ens(f"axelrod-6x6-f5-q{q}", f"set res ens-axelrod 300 8 6 5 {q}", run_axelrod(300, 8, 6, 5, q))
    for n in (50, 100, 200, 400):
        ens(f"naming-mixed-n{n}", f"set res ens-ng 1000 10 {n}", run_ng(1000, 10, n))
    for d in (0.5, 0.2, 0.1):
        ens(f"deffuant-n100-d{d}", f"set res ens-deffuant 40 6 100 40000 {d} 0.5 5", run_deffuant(40, 6, 100, 40000, d, 0.5, 5))
    ens("hk-n100", "set res (list (ens-hk 100 0.3 100) (ens-hk 100 0.2 100) (ens-hk 100 0.15 100) (ens-hk 100 0.1 100) (ens-hk 100 0.05 100))",
        [run_hk(100, e, 100) for e in (0.3, 0.2, 0.15, 0.1, 0.05)])


def write_cases(path):
    make_cases()
    make_ensembles()
    out = {"cases": CASES, "ensembles": ENSEMBLES}
    path.write_text(json.dumps(out, indent=1) + "\n", encoding="utf8", newline="\n")
    return len(CASES), len(ENSEMBLES)


if __name__ == "__main__":
    here = pathlib.Path(__file__).parent
    if "--check" in sys.argv:
        make_cases()
        make_ensembles()
        current = json.loads((here / "cases.json").read_text(encoding="utf8"))
        same = current == {"cases": CASES, "ensembles": ENSEMBLES}
        print("cases.json matches" if same else "cases.json DIFFERS")
        sys.exit(0 if same else 1)
    print("cases and ensembles written to cases.json:", write_cases(here / "cases.json"))
