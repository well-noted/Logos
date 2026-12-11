"""Record what the plain-NetLogo erosion year (landscape/nls/erosion.nls) gives on the corpus grids,
for crates/logos-landscape/tests/erosion_nls.rs to hold against the crate's erosion step.

    python tools/landscape/erosion_nls_check.py

It writes corpus/landscape/erosion/erosion-nls-check.nlogox (a model that includes the .nls, reads
the grids of corpus/landscape/grids/, builds bedrock and cover by formula and runs the year) and
runs it headless in NetLogo 7.0.4, which writes corpus/landscape/erosion/erosion-nls-recorded.csv:
for each case and year, the change in every cell. Run it again, and commit both files, after
changing the .nls or the cases below; the Rust test builds the same inputs by the same formulas.

NetLogo is found at NETLOGO_HOME (default C:\\Program Files\\NetLogo 7.0.4) and Java at JAVA_HOME.
"""
import os
import pathlib
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parents[2]
out = root / "corpus" / "landscape" / "erosion"

# (name, grid file, bedrock, years). Bedrock is "even" (1.5 m of soil), "thin" (no soil on a
# quarter of the cells, a centimeter on another quarter) or "layers" (0, 5 cm, 50 cm or 1.5 m by
# column and row). The cover of year y is 0.1 on every third cell (shifted each year), else 0.005.
# The settings are the MedLand recording's: K 0.3, P 1, density 1218.4, Manning 0.03, 100 mm in
# 20 storms of 86400 s, a twentieth of a storm at peak flow.
CASES = [
    ("evol30", "evol30.asc", "even", 5),
    ("evol30-thin", "evol30.asc", "thin", 1),
    ("terrain100", "terrain100.asc", "even", 3),
    ("valley", "valley.asc", "layers", 1),
    ("hill", "hill.asc", "layers", 1),
    ("rough", "rough.asc", "layers", 1),
    ("holes", "holes.asc", "layers", 1),
    ("pit", "pit.asc", "layers", 1),
    ("cone", "cone.asc", "layers", 1),
    ("waves", "waves.asc", "layers", 1),
]

CODE = r"""__includes [ "../../../landscape/nls/erosion.nls" ]

; The check of tools/landscape/erosion_nls_check.py: the grids of corpus/landscape/grids/, one
; case after another, the year's change in every cell written for the crate's test to compare.
; crates/logos-landscape/tests/erosion_nls.rs builds the same inputs.

globals [ ncols cell ]

; The grid of a file, the world made its size; -9999 where it has no data.
to-report load-grid [ file ]
  file-open file
  let head n-values 6 [ file-read-line ]
  let value [ line -> read-from-string (substring line (position " " line + 1) length line) ]
  set ncols (runresult value item 0 head)
  let nrows (runresult value item 1 head)
  set cell (runresult value item 4 head)
  let nodata (runresult value item 5 head)
  resize-world 0 (ncols - 1) 0 (nrows - 1)
  let out []
  repeat ncols * nrows [
    let v file-read
    set out lput (ifelse-value (v = nodata) [ -9999 ] [ v ]) out
  ]
  file-close
  report out
end

to-report bedrock-of [ kind z i ]
  if z = -9999 [ report -9999 ]
  let r floor (i / ncols)
  let c i mod ncols
  if kind = "even" [ report z - 1.5 ]
  if kind = "thin" [
    let m (r + c) mod 4
    report ifelse-value (m = 0) [ z ] [ ifelse-value (m = 1) [ z - 0.01 ] [ z - 1.5 ] ]
  ]
  report z - item ((c + 2 * r) mod 4) [ 0 0.05 0.5 1.5 ]
end

to run-case [ name file kind years ]
  let z load-grid file
  let n length z
  let bedrock (map [ [ v i ] -> bedrock-of kind v i ] z (range n))
  foreach range years [ y ->
    let year y + 1
    let cover n-values n [ k -> ifelse-value ((k + year) mod 3 = 0) [ 0.1 ] [ 0.005 ] ]
    reset-timer
    let result landscape-erosion-year z bedrock 0.3 cover 1 1218.4 0.03 100 20 86400 0.05 cell
    let took timer
    set z item 0 result
    file-open "erosion-nls-recorded.csv"
    file-type (word "case," name "," year ",")
    foreach item 1 result [ v -> file-type (word v ",") ]
    file-print ""
    file-close
    file-open "erosion-nls-seconds.csv"
    file-print (word name "," year "," took)
    file-close
  ]
end

to run-check
  clear-all
  foreach [ "erosion-nls-recorded.csv" "erosion-nls-seconds.csv" ] [ f -> if file-exists? f [ file-delete f ] ]
  file-open "erosion-nls-recorded.csv"
  file-print "what,case,year,the change in each cell (m), row by row from the top-left"
  file-close
  CASE-CALLS
  reset-ticks
end
"""

VIEW = (
    '<view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="0" height="280" '
    'showTickCounter="true" patchSize="30.0" fontSize="10" wrappingAllowedY="false" width="370" '
    'tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="11" minPxcor="0"></view>\n'
)


def model():
    calls = "\n  ".join(
        f'run-case "{name}" "../grids/{grid}" "{kind}" {years}' for name, grid, kind, years in CASES
    )
    code = CODE.replace("CASE-CALLS", calls)
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="true">\n'
        "  <code><![CDATA[" + code + "]]></code>\n  <widgets>\n    " + VIEW +
        '    <button x="10" y="10" height="40" disableUntilTicks="false" forever="false" kind="Observer" '
        'width="120">run-check</button>\n'
        "  </widgets>\n"
        "  <info><![CDATA[The check of tools/landscape/erosion_nls_check.py: the plain-NetLogo erosion "
        "year (landscape/nls/erosion.nls) on the corpus grids, recorded for the crate's test.]]></info>\n"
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


def main():
    out.mkdir(parents=True, exist_ok=True)
    path = out / "erosion-nls-check.nlogox"
    path.write_text(model(), encoding="utf-8", newline="\n")
    base = os.environ.get("NETLOGO_HOME", r"C:\Program Files\NetLogo 7.0.4")
    java = os.path.join(
        os.environ.get("JAVA_HOME", r"C:\Program Files\Eclipse Adoptium\jdk-17.0.20.101-hotspot"),
        "bin",
        "java.exe" if os.name == "nt" else "java",
    )
    table = out / "erosion-nls-table.csv"
    cmd = [
        java, "-XX:MaxRAMPercentage=50", "-Dfile.encoding=UTF-8",
        f"-Dnetlogo.docs.dir={base}", f"-Dnetlogo.models.dir={os.path.join(base, 'models')}",
        f"-Dnetlogo.extensions.dir={os.path.join(base, 'extensions')}",
        "--add-exports=java.base/java.lang=ALL-UNNAMED", "--add-exports=java.desktop/sun.awt=ALL-UNNAMED",
        "--add-exports=java.desktop/sun.java2d=ALL-UNNAMED",
        "-classpath", os.path.join(base, "app", "netlogo-7.0.4.jar"), "org.nlogo.headless.Main",
        "--model", str(path), "--experiment", "record", "--table", str(table), "--threads", "1",
    ]
    done = subprocess.run(cmd, capture_output=True, text=True, timeout=1800)
    sys.stdout.write(done.stdout[-2000:])
    sys.stderr.write(done.stderr[-4000:])
    if table.exists():
        table.unlink()
    recorded = out / "erosion-nls-recorded.csv"
    if done.returncode != 0 or not recorded.exists():
        sys.exit("NetLogo did not write " + str(recorded))
    text = recorded.read_text(encoding="utf-8").replace("\r\n", "\n")
    recorded.write_text(text, encoding="utf-8", newline="\n")
    print("wrote", recorded, len(text.splitlines()), "lines")
    seconds = out / "erosion-nls-seconds.csv"
    if seconds.exists():
        print("seconds a year in NetLogo:")
        print(seconds.read_text(encoding="utf-8"))
        seconds.unlink()


if __name__ == "__main__":
    main()
