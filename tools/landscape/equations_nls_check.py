"""Run the plain-NetLogo equations (landscape/nls/terrain.nls, wind-erosion.nls, equations.nls) on a
small world in NetLogo 7.0.4 AND in Logos's native engine, and compare every number bit for bit.

    python tools/landscape/equations_nls_check.py [--only netlogo|logos] [--logos PATH]

It writes corpus/landscape/equations/equations-nls-check.nlogox (a model that includes the .nls,
builds the world by formula and writes one line per number), runs it headless in NetLogo 7.0.4
(NETLOGO_HOME, JAVA_HOME) and with `logos run --engine native` (LOGOS_EXE or --logos), saves each
engine's numbers as equations-nls-netlogo.csv and equations-nls-logos.csv, and compares them as
doubles by their bit patterns (float.hex). "Within X%" is never a result: the exit code is 1
unless every number is the same double on both engines. Run it again, and commit the files, after
changing a .nls or the world below.
"""
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

root = pathlib.Path(__file__).resolve().parents[2]
out = root / "corpus" / "landscape" / "equations"

CODE = r"""__includes [ "../../../landscape/nls/terrain.nls" "../../../landscape/nls/equations.nls" "update-procedures.nls" ]

; The check world of tools/landscape/equations_nls_check.py: 12 patches across and 9 down, 30 m
; each, with a land surface and a cost per meter by formula of the column gcol (from the west) and
; the row grow (from the north), one cell without data in each. The eight procedures of
; update-procedures.nls run on it, and every number goes to one line of equations-nls-numbers.txt
; as name=value,value,... in the order of the extension's patch numbers.

patches-own [ gcol grow elevation slope relief flow-accumulation cost-per-meter travel-cost
              wetness-index elevation-change walking-seconds ]

to emit [ name values ]
  file-print (word name "=" reduce [ [ a b ] -> (word a "," b) ] values)
end

to emit-patches [ name f ]
  emit name ls-get f
end

to run-check
  clear-all
  ask patches [
    set gcol pxcor - min-pxcor
    set grow max-pycor - pycor
    set elevation 200 + 25 * sin (gcol * 47 + grow * 13) + 0.37 * gcol * grow + 6 * cos (grow * 71)
    set cost-per-meter 1 + 0.5 * ((gcol * 7 + grow * 3) mod 5) + 0.1234 * sin (gcol * 29)
  ]
  ask patches with [ gcol = 3 and grow = 2 ] [ set elevation -9999 ]
  ask patches with [ gcol = 8 and grow = 5 ] [ set cost-per-meter -9999 ]
  let name "equations-nls-numbers.txt"
  if file-exists? name [ file-delete name ]
  file-open name
  ls-setup 30
  emit-patches "elevation" [ p -> [ elevation ] of p ]
  emit-patches "cost-per-meter" [ p -> [ cost-per-meter ] of p ]
  ; 1 slope, 2 hillshade, 3 flow accumulation, 4 cost distance, as a model gets them
  update-slope 30
  emit-patches "update-slope" [ p -> [ slope ] of p ]
  update-hillshade 30 315 45
  emit-patches "update-hillshade-315-45" [ p -> [ relief ] of p ]
  update-hillshade 30 100.5 23.7
  emit-patches "update-hillshade-100.5-23.7" [ p -> [ relief ] of p ]
  update-flow-accumulation 30
  emit-patches "update-flow-accumulation" [ p -> [ flow-accumulation ] of p ]
  update-cost-distance 30 (patch-set (patch 1 7) (patch 10 1))
  emit-patches "update-cost-distance-two-sources" [ p -> [ travel-cost ] of p ]
  update-cost-distance 30 (patch-set patch 6 4)
  emit-patches "update-cost-distance-one-source" [ p -> [ travel-cost ] of p ]
  ; 6 wetness index from the accumulation and slope just made
  update-wetness-index 30
  emit-patches "update-wetness-index" [ p -> [ wetness-index ] of p ]
  ; 7 hillslope diffusion
  update-hillslope-diffusion 30 200 1
  emit-patches "update-hillslope-diffusion-200-1" [ p -> [ elevation-change ] of p ]
  let changes filter [ v -> not ls-missing? v ] (ls-get [ p -> [ elevation-change ] of p ])
  emit "diffusion-sum-of-changes" (list sum changes)
  update-hillslope-diffusion 30 50 2.5
  emit-patches "update-hillslope-diffusion-50-2.5" [ p -> [ elevation-change ] of p ]
  let refused false
  carefully [ update-hillslope-diffusion 30 300 1 ] [ set refused true ]
  emit "diffusion-too-long-refused" (list refused)
  set refused false
  carefully [ update-hillslope-diffusion 30 -1 1 ] [ set refused true ]
  emit "diffusion-negative-refused" (list refused)
  set refused false
  carefully [ update-hillslope-diffusion 30 225 1 ] [ set refused true ]
  emit "diffusion-quarter-allowed" (list refused)
  ; 8 walking time
  update-walking-time 30 (patch-set (patch 1 7) (patch 10 1))
  emit-patches "update-walking-time-two-sources" [ p -> [ walking-seconds ] of p ]
  update-walking-time 30 (patch-set patch 6 4)
  emit-patches "update-walking-time-one-source" [ p -> [ walking-seconds ] of p ]
  ; the library's reporters by themselves, with and without edge estimates
  let z ls-get [ p -> [ elevation ] of p ]
  emit "ls-slope-no-edge" ls-slope z false
  emit "ls-hillshade-315-45-no-edge" ls-hillshade z false 315 45
  emit "ls-hillshade-225-10-no-edge" ls-hillshade z false 225 10
  emit "ls-hillshade-0-90-edge" ls-hillshade z true 0 90
  emit "ls-cost-distance-even" ls-cost-distance (n-values 108 [ 1 ]) (list 0)
  emit "ls-walking-time-level" ls-walking-time (n-values 108 [ 100 ]) (list 0)
  emit "ls-wetness-index-edges" ls-wetness-index [ 0 -3 5 1e300 -9999 7 7 7 ] [ 10 10 0 45 10 -9999 90 89.999999 ]
  file-close
  reset-ticks
end
"""

HEAD = '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="true">\n'


def model_text(code):
    return (
        HEAD + "  <code><![CDATA[" + code + "]]></code>\n  <widgets>\n"
        '    <view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="0" height="280" '
        'showTickCounter="true" patchSize="30.0" fontSize="10" wrappingAllowedY="false" width="370" '
        'tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="11" minPxcor="0"></view>\n'
        '    <button x="10" y="10" height="40" disableUntilTicks="false" forever="false" kind="Observer" '
        'width="120">run-check</button>\n'
        "  </widgets>\n"
        "  <info><![CDATA[The check world of tools/landscape/equations_nls_check.py: the plain-NetLogo "
        "equations of landscape/nls on a world built by formula, run on both engines.]]></info>\n"
        "  <turtleShapes>\n"
        '    <shape name="default" rotatable="true" editableColorIndex="0">\n'
        '      <polygon color="-1920102913" filled="true" marked="true">\n'
        '        <point x="150" y="5"></point><point x="40" y="250"></point><point x="150" y="205"></point><point x="260" y="250"></point>\n'
        "      </polygon>\n    </shape>\n  </turtleShapes>\n  <linkShapes>\n"
        '    <shape name="default" curviness="0.0">\n      <lines>\n        <line x="0.0" visible="true">\n'
        '          <dash value="1.0"></dash>\n          <dash value="0.0"></dash>\n        </line>\n      </lines>\n'
        "      <indicator>\n"
        '        <shape name="link direction" rotatable="true" editableColorIndex="0">\n'
        '          <line endX="90" startY="150" marked="true" color="-1920102913" endY="180" startX="150"></line>\n'
        "        </shape>\n      </indicator>\n    </shape>\n  </linkShapes>\n"
        "  <experiments>\n"
        '    <experiment name="record" repetitions="1" sequentialRunOrder="true" runMetricsEveryStep="false" timeLimit="1">\n'
        "      <setup>run-check</setup>\n      <go>tick</go>\n"
        "      <metrics>\n        <metric>count patches</metric>\n      </metrics>\n"
        "    </experiment>\n  </experiments>\n</model>\n"
    )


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
    sys.stderr.write(done.stderr[-3000:])
    return done.returncode


def run_logos(model, work, exe, extra=()):
    folder = model.parent
    cmd = [str(exe), "run", "record", str(folder), "--engine", "native", "--workers", "1", "--out", str(work / "results"), *extra]
    done = subprocess.run(cmd, capture_output=True, text=True, timeout=1800, cwd=work)
    sys.stdout.write(done.stdout[-1500:])
    sys.stderr.write(done.stderr[-3000:])
    return done.returncode


def parse(text):
    rows = {}
    for line in text.replace("\r\n", "\n").split("\n"):
        if not line.strip():
            continue
        key, _, rest = line.partition("=")
        rows[key] = rest
    return rows


def same_double(a, b):
    try:
        return float(a).hex() == float(b).hex()
    except ValueError:
        return a == b


def compare(a, b):
    ra, rb = parse(a), parse(b)
    bad = []
    for key in sorted(set(ra) | set(rb)):
        if key not in ra or key not in rb:
            bad.append((key, ra.get(key), rb.get(key)))
            continue
        xs, ys = ra[key].split(","), rb[key].split(",")
        if len(xs) != len(ys) or not all(same_double(x, y) for x, y in zip(xs, ys)):
            bad.append((key, ra[key][:200], rb[key][:200]))
    return len(ra), bad


def compare_csv(a, b):
    """The wind check's file: every field of every line the same double (or the same text)."""
    la, lb = a.splitlines(), b.splitlines()
    bad = []
    if len(la) != len(lb):
        bad.append(("lines", len(la), len(lb)))
    for n, (x, y) in enumerate(zip(la, lb), 1):
        fx, fy = x.split(","), y.split(",")
        if len(fx) != len(fy) or not all(same_double(u, v) for u, v in zip(fx, fy)):
            bad.append((n, x[:200], y[:200]))
    return len(la), bad


def wind_check(exe, extra):
    """The wind step's check model (tools/landscape/wind_nls_check.py writes it) on both engines."""
    model = root / "corpus" / "landscape" / "wind" / "wind-nls-check.nlogox"
    recorded = model.parent / "wind-nls-recorded.csv"
    keep = recorded.read_text(encoding="utf-8")
    texts = {}
    try:
        for engine in ("netlogo", "logos"):
            if recorded.exists():
                recorded.unlink()
            work = pathlib.Path(tempfile.mkdtemp(prefix="eq-wind-" + engine + "-"))
            rc = run_netlogo(model, work) if engine == "netlogo" else run_logos(model, work, exe, extra)
            if rc != 0 or not recorded.exists():
                sys.exit(f"wind {engine}: exit {rc}, no file")
            texts[engine] = recorded.read_text(encoding="utf-8")
            shutil.rmtree(work, ignore_errors=True)
    finally:
        recorded.write_text(keep, encoding="utf-8", newline=chr(10))
    n, bad = compare_csv(texts["netlogo"], texts["logos"])
    n2, bad2 = compare_csv(keep, texts["netlogo"])
    for key, x, y in (bad + bad2)[:20]:
        print("WIND DIFFERENT", key, "|", x, "|", y)
    print(f"wind step: {n} lines, NetLogo against Logos {len(bad)} different; NetLogo against the recorded file {len(bad2)} different")
    return len(bad) + len(bad2)


def main():
    only = None
    extra = ()
    exe = os.environ.get("LOGOS_EXE", "")
    args = sys.argv[1:]
    while args:
        a = args.pop(0)
        if a == "--only":
            only = args.pop(0)
        elif a == "--logos":
            exe = args.pop(0)
        elif a == "--no-jit":
            extra = ("--no-jit",)
    out.mkdir(parents=True, exist_ok=True)
    model = out / "equations-nls-check.nlogox"
    model.write_text(model_text(CODE), encoding="utf-8", newline="\n")
    results = {}
    for engine in ("netlogo", "logos"):
        if only and only != engine:
            continue
        work = pathlib.Path(tempfile.mkdtemp(prefix="eq-" + engine + "-"))
        scratch = out / "equations-nls-numbers.txt"  # both engines write beside the model
        if scratch.exists():
            scratch.unlink()
        rc = run_netlogo(model, work) if engine == "netlogo" else run_logos(model, work, exe, extra)
        found = [scratch] if scratch.exists() else []
        if rc != 0 or not found:
            sys.exit(f"{engine}: exit {rc}, no numbers file under {work}")
        text = found[0].read_text(encoding="utf-8").replace("\r\n", "\n")
        (out / f"equations-nls-{engine}.txt").write_text(text, encoding="utf-8", newline="\n")
        results[engine] = text
        print(engine, "wrote", len(text.splitlines()), "lines")
        scratch.unlink()
        shutil.rmtree(work, ignore_errors=True)
    if len(results) == 2:
        n, bad = compare(results["netlogo"], results["logos"])
        for key, x, y in bad[:40]:
            print("DIFFERENT", key, "\n  netlogo:", x, "\n  logos:  ", y)
        print(f"{n} lines compared as doubles, {len(bad)} different")
        wind = wind_check(exe, extra)
        sys.exit(1 if bad or wind else 0)


if __name__ == "__main__":
    main()
