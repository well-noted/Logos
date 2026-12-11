"""Opens the model in NetLogo 7.0.4's real application off-screen and drives it through NetLogo's own
controlling API (org.nlogo.app.App), with no mouse and no desktop window touched: a small Java
program, AppOpen (not part of this repository), starts the app, moves its frame off the
screen with Swing, prints the text of any dialog, the Code tab's compile result and the widgets
loaded, and runs commands and reporters you give it.

    python tools/app_open.py [--no-python] "setup" "?round-no" ...

A command runs as is; an argument starting with ? is a reporter. --no-python removes every PATH
directory that holds a Python and every PYTHON* variable from the app's environment.
Needs the folder that holds AppOpen.class in the APPOPEN environment variable; there is no default.
"""
import os
import subprocess
import sys

NL = r"C:\Program Files\NetLogo 7.0.4"
APPOPEN = os.environ.get("APPOPEN")
HERE = os.path.dirname(os.path.abspath(__file__))
MODEL = os.path.abspath(os.path.join(HERE, "..", "irrigation-game.nlogox"))


def main():
    if not APPOPEN:
        sys.exit("Set APPOPEN to the folder that holds AppOpen.class (compiled with javac against NetLogo's jars).")
    args = sys.argv[1:]
    env = dict(os.environ)
    if args and args[0] == "--no-python":
        args = args[1:]
        keep = [d for d in env["PATH"].split(os.pathsep)
                if not any(os.path.exists(os.path.join(d, n)) for n in ("python.exe", "python3.exe", "py.exe"))]
        env["PATH"] = os.pathsep.join(keep)
        for k in [k for k in env if k.upper().startswith("PYTHON")]:
            del env[k]
    cmd = [os.path.join(NL, "runtime", "bin", "java.exe"), "-Dfile.encoding=UTF-8", "-Dorg.nlogo.release=true",
           "--add-exports=java.base/java.lang=ALL-UNNAMED", "--add-exports=java.desktop/sun.awt=ALL-UNNAMED",
           "--add-exports=java.desktop/sun.java2d=ALL-UNNAMED", f"-Dnetlogo.extensions.dir={NL}\\extensions",
           f"-Dnetlogo.models.dir={NL}\\models", f"-Dnetlogo.docs.dir={NL}", f"-Djava.library.path={NL}\\natives\\windows-amd64",
           "-cp", f"{APPOPEN};{NL}\\app\\*", "AppOpen", MODEL] + args
    r = subprocess.run(cmd, capture_output=True, text=True, env=env, cwd=os.path.dirname(MODEL), timeout=600)
    sys.stdout.write(r.stdout)
    sys.stderr.write(r.stderr[-1500:])
    return r.returncode


if __name__ == "__main__":
    sys.exit(main())
