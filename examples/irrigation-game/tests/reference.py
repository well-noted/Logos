"""The irrigation game's rules, written again in Python from Janssen and Baggio (2017) alone
(Table 1, Figure 1, Section 2), as an independent check of the NetLogo model on scripted
decisions. Nothing here comes from the code of CoMSES model 4488 or of any model of it."""

DELIV_UPPER = [45, 51, 55, 58, 61, 65, 70, 80, 100]
DELIV_VALUE = [0, 5, 10, 15, 20, 25, 30, 35, 40]
# Figure 1: tokens by water: <150: 0; 150-199: 1; 200-249: 4; 250-299: 10; 300-349: 15; 350-399: 18;
# 400-499: 19; 500-549: 20; then symmetric (the text: "more than 549 units, the earnings decline"), 0 at 900.
TOKEN_STEPS = [(0, 0), (150, 1), (200, 4), (250, 10), (300, 15), (350, 18), (400, 19), (500, 20),
               (550, 19), (650, 18), (700, 15), (750, 10), (800, 4), (850, 1), (900, 0)]


def delivery(level):
    for up, val in zip(DELIV_UPPER, DELIV_VALUE):
        if level <= up:
            return val
    return DELIV_VALUE[-1]


def tokens(water):
    out = 0
    for lo, val in TOKEN_STEPS:
        if water >= lo:
            out = val
    return out


def play(investments, targets, n=5, rounds=10, supply=30, rate=25, secs=50, start=75, decay=25):
    """investments[r][p]: tokens; targets[r][p]: close the gate once this much water is collected."""
    level = start
    out = []
    for r in range(rounds):
        inv = investments[r]
        level = max(0, min(100, level + sum(inv)))
        flow = min(supply, delivery(level))
        water = [0] * n
        for _ in range(secs):
            avail = flow
            for p in range(n):
                if water[p] < targets[r][p]:
                    take = min(rate, avail)
                    water[p] += take
                    avail -= take
        tok = [tokens(w) for w in water]
        earn = [10 - inv[p] + tok[p] for p in range(n)]
        out.append({"infra": level, "inv": list(inv), "water": water, "tokens": tok, "earn": earn})
        level = max(0, level - decay)
    return out
