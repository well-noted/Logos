"""A social-values player at E among four deterministic players in irrigation-gabm: E's investment
and tokens, round by round, for the first games (the paths behind sv_probe.py's means).

    python compare/sv_paths.py [games] [full|limited] [others]
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import compare_rules as c  # noqa: E402
from gabm_run import gabm_games  # noqa: E402

n = int(sys.argv[1]) if len(sys.argv) > 1 else 20
tr = sys.argv[2] if len(sys.argv) > 2 else "full"
other = sys.argv[3] if len(sys.argv) > 3 else "selfish"
msg = {"full": "global", "limited": "local"}[tr]
trg = {"full": "Fullcommunication", "limited": "Limitedcommunication"}[tr]
g = gabm_games("x", msg, n, seed=100, extra=dict(c.APPENDIX, Treatment=trg),
               player_types=" ".join([other] * 4) + " social-values", vision="treatment")
for game in g:
    print("inv", [r["inv"][4] for r in game], " tok", [r["harvest"][4] for r in game], " infra", [r["infra"] for r in game][:4])
