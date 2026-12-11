"""Run one BehaviorSpace experiment of a model headless in NetLogo 7.0.4 (the same java command
line as netlogo-headless.bat, which does not start from its install path on some computers).

python tools/nlrun.py MODEL.nlogox EXPERIMENT TABLE.csv [SETUP-FILE.xml]

It runs on Windows and on Linux. Set NETLOGO_HOME to the NetLogo 7.0.4 folder and JAVA_HOME
to a Java 17 folder. NETLOGO_HOME may be a Windows-layout install (the jar under app) or a
Linux install (the jar under lib/app).
"""
import os
import subprocess
import sys

WINDOWS = os.name == "nt"
base = os.environ.get("NETLOGO_HOME")
java_home = os.environ.get("JAVA_HOME")
if not base or not java_home:
    sys.exit("Set NETLOGO_HOME (the NetLogo 7.0.4 folder) and JAVA_HOME (a Java 17 folder) first.")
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
