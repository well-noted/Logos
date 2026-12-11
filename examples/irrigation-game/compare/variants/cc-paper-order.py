# The cc players' updates in the paper's order: communication, investment, equation 3, water, equation 2 (try_lineups.py).
# (The file is one list that the script reads with eval(), so a comment, not a docstring.)
[
    ("paper order: communication, investment, eq. 3, water, eq. 2", [
        ("  ask farmers [ decide-investment ]\n  before-investing\n", "  before-investing\n  ask farmers [ decide-investment ]\n  after-investing\n"),
        ("to after-water\n", "to after-investing\n  ask farmers with [ ptype = \"cc\" ] [\n    let others other-farmers\n    let ibar mean [ gave ] of others\n    let ratio-i ifelse-value (ibar > 0) [ min (list 1 (gave / ibar)) ] [ 1 ]\n    set ec (1 - lambda-inv) * ec + lambda-inv * ratio-i\n  ]\nend\n\nto after-water\n"),
        ("    set ec (1 - lambda-inv) * ec + lambda-inv * ratio-i\n    set ec (1 - lambda-ext) * ec + lambda-ext * ratio-e\n  ]\n  ask farmers with [ ptype = \"sv\" ]", "    set ec (1 - lambda-ext) * ec + lambda-ext * ratio-e\n  ]\n  ask farmers with [ ptype = \"sv\" ]"),
    ]),
]
