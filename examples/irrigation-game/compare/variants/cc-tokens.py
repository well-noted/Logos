# The current rules, and the extraction ratio counted in tokens (crops) rather than water (try_lineups.py).
# (The file is one list that the script reads with eval(), so a comment, not a docstring.)
[
    ("current", []),
    ("extraction ratio in tokens (crops)", [("    let ebar mean [ water ] of others\n    let ratio-e ifelse-value (ebar > 0) [ min (list 1 (water / ebar)) ] [ 0 ]",
                                            "    let ebar mean [ tokens-w ] of others\n    let ratio-e ifelse-value (ebar > 0) [ min (list 1 (tokens-w / ebar)) ] [ 0 ]")]),
]
