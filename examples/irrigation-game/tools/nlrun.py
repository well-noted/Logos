"""Run one BehaviorSpace experiment of a model headless in NetLogo 7.0.4 (the same java command
line as netlogo-headless.bat, run directly so it does not depend on the install path).

python tools/nlrun.py MODEL.nlogox EXPERIMENT TABLE.csv [SETUP-FILE.xml]

It runs on Windows and on Linux. NETLOGO_HOME is NetLogo's folder: on Windows it defaults to
the folder NetLogo's installer uses (NetLogo 7.0.4 under Program Files); elsewhere it must be set. Its jar
is under app (the Windows layout) or lib/app (a Linux install). Java is JAVA_HOME's, else the
one NetLogo ships (runtime), else `java` on the PATH.
"""
import csv
import os
import shutil
import subprocess
import sys

WINDOWS = os.name == "nt"
base = os.environ.get("NETLOGO_HOME", r"C:\Program Files\NetLogo 7.0.4" if WINDOWS else "")
JAVA_EXE = "java.exe" if WINDOWS else "java"


def find_java():
    """JAVA_HOME's java, else the runtime NetLogo ships, else `java` on the PATH."""
    if os.environ.get("JAVA_HOME"):
        return os.path.join(os.environ["JAVA_HOME"], "bin", JAVA_EXE)
    bundled = os.path.join(base, "runtime", "bin", JAVA_EXE) if base else ""
    if bundled and os.path.isfile(bundled):
        return bundled
    return shutil.which("java") or JAVA_EXE


java = find_java()
JAR = "netlogo-7.0.4.jar"


def jar():
    """NetLogo's jar: under app in the Windows layout, under lib/app in a Linux install."""
    for folder in (("app",), ("lib", "app")):
        path = os.path.join(base, *folder, JAR)
        if os.path.isfile(path):
            return path
    return os.path.join(base, "app", JAR)


def command(model, experiment, table, setup_file=None):
    cmd = [
        java, "-XX:MaxRAMPercentage=50", "-Dfile.encoding=UTF-8",
        f"-Dnetlogo.docs.dir={base}",
        f"-Dnetlogo.models.dir={os.path.join(base, 'models')}",
        f"-Dnetlogo.extensions.dir={os.path.join(base, 'extensions')}",
        "--add-exports=java.base/java.lang=ALL-UNNAMED", "--add-exports=java.desktop/sun.awt=ALL-UNNAMED",
        "--add-exports=java.desktop/sun.java2d=ALL-UNNAMED",
        "-classpath", jar(), "org.nlogo.headless.Main",
        "--model", model, "--experiment", experiment, "--table", table, "--threads", "1",
    ]
    if setup_file:
        cmd += ["--setup-file", setup_file]
    return cmd


def run(model, experiment, table, setup_file=None, timeout=3600, env=None):
    if not base:
        raise SystemExit("Set NETLOGO_HOME to NetLogo 7.0.4's folder.")
    return subprocess.run(command(model, experiment, table, setup_file), capture_output=True, text=True, timeout=timeout, env=env)



# NetLogo 7.0.4 headless hides a runtime error in a BehaviorSpace run: the exit code is 0, nothing is
# printed, and a last row is still written, holding the state at the error (an error in setup even
# leaves a row for every step). So an experiment's setup and go are wrapped with wrap_setup and
# wrap_go, which print an ERROR_MARK line before re-raising the error, and failure() refuses the table
# when that line is in the output, the exit code is not 0, a run has too few rows, or ticks has fallen
# behind the step (add "ticks" to the experiment's metrics; it assumes go ticks once per step).
ERROR_MARK = "NETLOGO ERROR"


def wrap_setup(commands):
    """The setup commands of an experiment, wrapped so that an error in them is printed."""
    return f'carefully [ {commands} ] [ print (word "{ERROR_MARK} in setup: " error-message) error error-message ]'


def wrap_go(commands):
    """The go commands of an experiment, wrapped so that an error in them is printed."""
    return f'carefully [ {commands} ] [ print (word "{ERROR_MARK} in go: " error-message) error error-message ]'


def read_table(path):
    """The rows of a BehaviorSpace table as dicts, or None when the file holds no table."""
    with open(path, encoding="utf-8", newline="") as f:
        lines = list(csv.reader(f))
    head = next((i for i, line in enumerate(lines) if line and line[0] == "[run number]"), None)
    if head is None:
        return None
    return [dict(zip(lines[head], line)) for line in lines[head + 1:] if line]


def failure(result, table, steps=None, early_stop=False, check_ticks=True):
    """Why a headless run did not finish cleanly, or None. result is run()'s, table the path of the
    table it wrote. steps is the number of go steps of an experiment that records every step
    (runMetricsEveryStep="true"): each run must then have steps + 1 rows, or fewer when early_stop
    says the model may end a run itself (a stop in go, an exitCondition). With check_ticks the table
    needs a "ticks" metric, which must equal [step] on every row."""
    out = (result.stdout or "") + "\n" + (result.stderr or "")
    errors = [line.strip() for line in out.splitlines() if ERROR_MARK in line]
    if errors:
        return errors[0]
    if result.returncode != 0:
        return f"NetLogo exited with {result.returncode}"
    if not os.path.isfile(table):
        return "NetLogo wrote no table"
    rows = read_table(table)
    if not rows:
        return "NetLogo wrote an empty table"
    runs = {}
    for row in rows:
        runs.setdefault(row.get("[run number]"), []).append(row)
    if steps is not None:
        for run, mine in runs.items():
            if len(mine) != steps + 1 and not (early_stop and len(mine) < steps + 1):
                return f"run {run} has {len(mine)} rows for {steps} steps"
    if check_ticks:
        if "ticks" not in rows[0]:
            return 'the table has no "ticks" metric to check the steps against'
        for row in rows:
            if row["ticks"] != row["[step]"] and float(row["ticks"]) != float(row["[step]"]):
                return f"run {row.get('[run number]')}: ticks is {row['ticks']} at step {row['[step]']}: a step stopped partway"
    return None


if __name__ == "__main__":
    r = run(*sys.argv[1:4], *(sys.argv[4:5]))
    sys.stdout.write(r.stdout[-3000:])
    sys.stderr.write(r.stderr[-3000:])
    sys.exit(r.returncode)
