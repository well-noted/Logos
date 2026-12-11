"""Record what NetLogo 7.0.4 reports for a library equation, as the bits of each double.

    python tools/equations/golden.py <id> [<id> ...]      (or --all)

For each equation id of equations/catalog.jsonl (kind "reporter") it builds a stub model that
includes the equation's library file (equations/nls/<libraryFile>, copied beside the stub
unchanged), runs the reporter headless in NetLogo 7.0.4 on every argument vector of
equations/cases/<id>.txt, and writes equations/golden/<id>.txt:

    # header lines
    <the case's arguments, as written> => 0x<the 16 hex digits of the double>
    <arguments> => [0x... 0x...]          (a list of numbers)
    <arguments> => error                  (NetLogo raised a runtime error)

The native engine's test (crates/logos-capabilities/tests/equation_reporters.rs) runs the same
reporter on the same literals and compares the bits. If the library file does not compile in
NetLogo, the script fails.

NetLogo prints -0 as 0, and no NetLogo primitive shows the sign of a zero, so a zero is recorded as
0x0000000000000000 and its sign is not compared: the one known gap in the bit rule.

The golden goes through NetLogo's printed numbers. NetLogo prints a whole number within the range of
a Java long as its digits and any other double with Java's Double.toString, which writes enough
digits to tell the double from its neighbors, so the text parses back to the same double. Every run
checks this first (PRINT_CHECK: numbers whose last digit a rounding printer would lose, whole
numbers above 2^53, E-notation at both ends, subnormals) and stops if one does not come back to
the same bits.
A reporter with "usesRandom": true runs each case after `random-seed 42`.

NetLogo is found at NETLOGO_HOME (default C:\\Program Files\\NetLogo 7.0.4), Java at JAVA_HOME.
Run it again, and commit the golden file, after changing a case file or the library file.
"""
import json
import os
import pathlib
import shutil
import struct
import subprocess
import sys
import tempfile

root = pathlib.Path(__file__).resolve().parents[2]
eqdir = root / "equations"
SEED = 42

# (NetLogo expression, the same double computed in Python): only + - * / and ^ of 2, which IEEE
# arithmetic gives exactly alike on both sides.
PRINT_CHECK = [
    ("0.1 + 0.2", 0.1 + 0.2),  # 0.30000000000000004: 17 digits; a 15-digit printer gives 0.3
    ("1 / 3", 1 / 3),
    ("-2 / 3", -2 / 3),
    ("100 * 1.1", 100 * 1.1),  # 110.00000000000001
    ("123456789.123 * 1.000000001", 123456789.123 * 1.000000001),
    ("2 ^ 60", 2.0 ** 60),  # whole, above 2^53: printed as a long
    ("2 ^ 53 + 2", 2.0 ** 53 + 2),
    ("1e22 * 3", 1e22 * 3),  # whole, beyond a long: E-notation
    ("1.7976931348623157E308", 1.7976931348623157e308),  # the largest double
    ("2 ^ -1074", 2.0 ** -1074),  # the smallest subnormal
    ("1 / 3 * 1e-310", 1 / 3 * 1e-310),  # a subnormal with many digits
    ("2 ^ -1022 * (1 - 2 ^ -52)", 2.0 ** -1022 * (1 - 2.0 ** -52)),  # the largest subnormal
]

HEAD = '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="true">\n'


def model_text(code):
    return (
        HEAD + "  <code><![CDATA[" + code + "]]></code>\n  <widgets>\n"
        '    <view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="-5" height="280" '
        'showTickCounter="true" patchSize="25.0" fontSize="10" wrappingAllowedY="false" width="280" '
        'tickCounterLabel="ticks" maxPycor="5" updateMode="1" maxPxcor="5" minPxcor="-5"></view>\n'
        "  </widgets>\n  <info></info>\n  <turtleShapes></turtleShapes>\n  <linkShapes></linkShapes>\n"
        "  <experiments>\n"
        '    <experiment name="record" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="1">\n'
        "      <setup>run-check</setup>\n      <go>tick</go>\n"
        "      <metrics>\n        <metric>count patches</metric>\n      </metrics>\n"
        "    </experiment>\n  </experiments>\n</model>\n"
    )


def read_cases(eq_id):
    cases = []
    for line in (eqdir / "cases" / f"{eq_id}.txt").read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        cases.append([a.strip() for a in line.split("|")])
    return cases


def enclosed(expr):
    """expr is one bracketed or parenthesized whole: its first bracket closes at its last character."""
    if not expr or expr[0] not in "([":
        return False
    close = ")" if expr[0] == "(" else "]"
    depth, in_string = 0, False
    for i, c in enumerate(expr):
        if c == '"':
            in_string = not in_string
        elif in_string:
            continue
        elif c in "([":
            depth += 1
        elif c in ")]":
            depth -= 1
            if depth == 0:
                return i == len(expr) - 1 and c == close
    return False


def call_argument(expr):
    """The rule of equation.rs's call_argument: more than one token goes in parentheses."""
    expr = expr.strip()
    if not any(ch.isspace() for ch in expr) or enclosed(expr):
        return expr
    return f"({expr})"


def stub_code(entry, cases):
    lines = [
        f'__includes [ "{entry["libraryFile"]}" ]',
        "",
        "to run-check",
        "  clear-all",
        '  if file-exists? "golden-out.txt" [ file-delete "golden-out.txt" ]',
        '  file-open "golden-out.txt"',
    ]
    for expr, _ in PRINT_CHECK:
        lines.append(f'  file-print (word "ok " ({expr}))')
    for args in cases:
        if len(args) != len(entry["arguments"]):
            sys.exit(f"{entry['id']}: case {' | '.join(args)} has {len(args)} arguments, the reporter {len(entry['arguments'])}")
        # The same call text as the native test builds (call_argument).
        call = " ".join([entry["reporter"], *[call_argument(a) for a in args]])
        seed = f"random-seed {SEED} " if entry.get("usesRandom") else ""
        lines.append(
            f'  carefully [ {seed}file-print (word "ok " ({call})) ]'
            ' [ file-print (word "error: " (remove "\\n" error-message)) ]'
        )
    lines += ["  file-close", "  reset-ticks", "end", ""]
    return "\n".join(lines)


def bits(token):
    x = float(token)
    if x == 0.0:
        x = 0.0
    return "0x%016x" % struct.unpack("<Q", struct.pack("<d", x))[0]


def encode(text):
    text = text.strip()
    if text.startswith("error:"):
        return text
    assert text.startswith("ok "), text
    value = text[3:].strip()
    if value.startswith("["):
        return "[" + " ".join(bits(t) for t in value.strip("[]").split()) + "]"
    return bits(value)


def run_netlogo(model, work):
    base = os.environ.get("NETLOGO_HOME", r"C:\Program Files\NetLogo 7.0.4")
    java = os.path.join(
        os.environ.get("JAVA_HOME", r"C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot"),
        "bin",
        "java.exe" if os.name == "nt" else "java",
    )
    cmd = [
        java, "-XX:MaxRAMPercentage=50", "-Dfile.encoding=UTF-8",
        f"-Dnetlogo.docs.dir={base}", f"-Dnetlogo.models.dir={os.path.join(base, 'models')}",
        f"-Dnetlogo.extensions.dir={os.path.join(base, 'extensions')}",
        "--add-exports=java.base/java.lang=ALL-UNNAMED", "--add-exports=java.desktop/sun.awt=ALL-UNNAMED",
        "--add-exports=java.desktop/sun.java2d=ALL-UNNAMED",
        "-classpath", os.path.join(base, "app", "netlogo-7.0.4.jar"), "org.nlogo.headless.Main",
        "--model", str(model), "--experiment", "record", "--table", str(work / "table.csv"), "--threads", "1",
    ]
    done = subprocess.run(cmd, capture_output=True, text=True, timeout=900, cwd=work)
    if done.returncode != 0:
        sys.stderr.write(done.stderr[-3000:])
    return done.returncode


def golden(entry):
    cases = read_cases(entry["id"])
    with tempfile.TemporaryDirectory() as tmp:
        work = pathlib.Path(tmp)
        shutil.copyfile(eqdir / "nls" / entry["libraryFile"], work / entry["libraryFile"])
        model = work / "golden-stub.nlogox"
        model.write_text(model_text(stub_code(entry, cases)), encoding="utf-8")
        rc = run_netlogo(model, work)
        out = work / "golden-out.txt"
        if rc != 0 or not out.exists():
            return f"FAIL {entry['id']}: NetLogo 7.0.4 exit {rc} (does {entry['libraryFile']} compile there?)"
        results = out.read_text(encoding="utf-8").splitlines()
    printed, results = results[: len(PRINT_CHECK)], results[len(PRINT_CHECK):]
    for (expr, value), line in zip(PRINT_CHECK, printed):
        want = "0x%016x" % struct.unpack("<Q", struct.pack("<d", value))[0]
        if encode(line) != want:
            return f"FAIL {entry['id']}: NetLogo printed {expr} as {line[3:]!r}, which is not the same double ({want})"
    if len(results) != len(cases):
        return f"FAIL {entry['id']}: {len(results)} results for {len(cases)} cases"
    lines = [
        "# NetLogo 7.0.4 headless, tools/equations/golden.py. Do not edit: run the script again.",
        f"# id: {entry['id']}",
        f"# file: {entry['libraryFile']}",
        f"# reporter: {entry['reporter']}",
        f"# uses-random: {'true' if entry.get('usesRandom') else 'false'}",
        f"# printing check: {len(PRINT_CHECK)} numbers printed by NetLogo came back to the same bits",
    ]
    errors = 0
    for args, result in zip(cases, results):
        enc = encode(result)
        errors += enc.startswith("error")
        lines.append(f"{' | '.join(args)} => {enc}")
    (eqdir / "golden" / f"{entry['id']}.txt").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    return f"wrote {entry['id']}: {len(cases)} cases, {errors} errors"


def main():
    catalog = [
        json.loads(line)
        for line in (eqdir / "catalog.jsonl").read_text(encoding="utf-8").splitlines()
        if line.strip() and not line.strip().startswith("#")
    ]
    by_id = {e["id"]: e for e in catalog if e["kind"] == "reporter"}
    ids = list(by_id) if sys.argv[1:] == ["--all"] else sys.argv[1:]
    if not ids:
        sys.exit(__doc__)
    failed = False
    for eq_id in ids:
        if eq_id not in by_id:
            print(f"FAIL {eq_id}: no reporter entry in equations/catalog.jsonl")
            failed = True
            continue
        line = golden(by_id[eq_id])
        failed |= line.startswith("FAIL")
        print(line)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
