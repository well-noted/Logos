"""Run one BehaviorSpace experiment of a model headless in NetLogo 7.0.4 (the same java command
line as netlogo-headless.bat, which does not start from its install path on some computers).

python tools/nlrun.py MODEL.nlogox EXPERIMENT TABLE.csv [SETUP-FILE.xml]

It runs on Windows and on Linux. Where NetLogo and Java are is read from NETLOGO_HOME and
JAVA_HOME, else from where they usually are (Windows) or on Linux (where
~/opt/netlogo-7.0.4-windows-layout has NetLogo's folders under the names the Windows install
gives them, and ~/opt/jdk17 is Java). NETLOGO_HOME may also be a Linux install, whose jar is
under lib/app.
"""
import os
import subprocess
import sys

WINDOWS = os.name == "nt"
PROGRAM_FILES = os.environ.get("ProgramFiles", "Program Files")  # the standard Windows install folder
base = os.environ.get(
    "NETLOGO_HOME",
    os.path.join(PROGRAM_FILES, "NetLogo 7.0.4") if WINDOWS else os.path.expanduser("~/opt/netlogo-7.0.4-windows-layout"),
)
java_home = os.environ.get(
    "JAVA_HOME",
    os.path.join(PROGRAM_FILES, "Eclipse Adoptium", "jdk-17.0.20.101-hotspot") if WINDOWS else os.path.expanduser("~/opt/jdk17"),
)
java = os.path.join(java_home, "bin", "java.exe" if WINDOWS else "java")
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
    return subprocess.run(command(model, experiment, table, setup_file), capture_output=True, text=True, timeout=timeout, env=env)


if __name__ == "__main__":
    r = run(*sys.argv[1:4], *(sys.argv[4:5]))
    sys.stdout.write(r.stdout[-3000:])
    sys.stderr.write(r.stderr[-3000:])
    sys.exit(r.returncode)
