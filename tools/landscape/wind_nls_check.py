"""Record what the plain-NetLogo wind step (landscape/nls/wind-erosion.nls) gives on a small
world, for crates/logos-landscape/tests/wind_nls.rs to hold against the crate's wind module.

    python tools/landscape/wind_nls_check.py

It writes corpus/landscape/wind/wind-nls-check.nlogox (a model that includes the .nls, builds
the world by formula and runs the step) and runs it headless in NetLogo 7.0.4, which writes
corpus/landscape/wind/wind-nls-recorded.csv. Run it again, and commit both files, after changing
the .nls or the world below; the Rust test builds the same world by the same formulas.

NetLogo is found at NETLOGO_HOME (default C:\\Program Files\\NetLogo 7.0.4) and Java at JAVA_HOME, else the Java NetLogo ships, else the one on the PATH.
"""
import os
import pathlib
import shutil
import subprocess
import sys

root = pathlib.Path(__file__).resolve().parents[2]
out = root / "corpus" / "landscape" / "wind"

CODE = r"""__includes [ "../../../landscape/nls/wind-erosion.nls" ]

; The check world of tools/landscape/wind_nls_check.py: 12 patches across and 9 down, 60 m
; each, with soil, cover and shelter by formula of the column c (from the west) and the row r
; (from the north). crates/logos-landscape/tests/wind_nls.rs builds the same.

patches-own [ c r sand silt clay om cover shelter crr fine avail inside? qmax s loss deposit dust ]

to run-check
  clear-all
  let rose [ 0.2 0 0.3 0.1 0 0 0.4 0 ]
  let bins landscape-wind-bins 6 2
  let days 10
  let wetness landscape-wind-soil-wetness 0.00162 6 2 12 (18 * days) days
  ask patches [
    set c pxcor - min-pxcor
    set r max-pycor - pycor
    set sand 30 + 5 * (c mod 7) + 2 * (r mod 3)
    set silt 20 + (r mod 5)
    set clay 3 + ((c + r) mod 9)
    set om 0.5 + 0.25 * (c mod 4)
    set cover 0.06 * ((c * 3 + r * 5) mod 10)
    set shelter 0.05 * (r mod 4)
    set crr 0.5 * (c mod 2)
    set fine 0.1 + 0.05 * (r mod 3)
    set avail ifelse-value (c + r) mod 5 = 0 [ 1e300 ] [ 0.02 * (1 + c) ]
    set inside? not (c = 5 and r = 4)
  ]
  let account n-values 6 [ 0 ]
  foreach range 8 [ k ->
    let share item k rose
    if share > 0 [
      let from-heading k * 45
      ; Ridges 4 cm high and 40 cm apart run north to south: each wind takes its own angle.
      let apart from-heading mod 180
      let between ifelse-value apart > 90 [ 180 - apart ] [ apart ]
      ask patches [
        ifelse inside? [
          let x landscape-wind-product (9 * (1 - shelter)) bins 0.002 5 days 1.225 wetness 0 (landscape-wind-erodible-fraction sand silt clay om 0) (landscape-wind-crust-factor clay om) (landscape-wind-roughness-factor 4 40 (90 - between) crr) (landscape-wind-crop-factor 0 0 cover)
          set qmax landscape-wind-qmax x
          set s landscape-wind-s x
        ] [
          set qmax -1
          set s -1
        ]
      ]
      let part landscape-wind-sweep from-heading share 60 150 [ -> qmax ] [ -> s ] [ -> fine ] [ -> avail ] [ [ taken blown ] -> set loss loss + taken set dust dust + blown set avail avail - taken ] [ [ laid ] -> set deposit deposit + laid set avail avail + laid ]
      set account (map + account part)
    ]
  ]
  let name "wind-nls-recorded.csv"
  if file-exists? name [ file-delete name ]
  file-open name
  file-print "what,number,loss,deposit,dust"
  foreach sort-on [ landscape-wind-patch-number ] patches [ p ->
    ask p [ file-print (word "patch," landscape-wind-patch-number "," loss "," deposit "," dust) ]
  ]
  file-print "what,entered,eroded,suspended,deposited,left,capped"
  file-print (word "account," item 0 account "," item 1 account "," item 2 account "," item 3 account "," item 4 account "," item 5 account)
  ; The helpers by themselves.
  file-print "what,values"
  file-print (word "bins," reduce [ [ a b ] -> (word a "," b) ] bins)
  file-print (word "rose," reduce [ [ a b ] -> (word a "," b) ] landscape-wind-rose-from [ 10 200 200 355 90.5 ])
  file-print (word "gamma," landscape-wind-gamma 2.5 "," landscape-wind-gamma 0.5)
  file-print (word "barrier," landscape-wind-barrier-wind 50 10 "," landscape-wind-shelter-cut 5 0.5 20 "," landscape-wind-climatic-factor 6 40)
  file-close
  reset-ticks
end
"""

MODEL = (
    '<?xml version="1.0" encoding="utf-8"?>\n<model version="NetLogo 7.0.4" snapToGrid="true">\n'
    "  <code><![CDATA[" + CODE + "]]></code>\n  <widgets>\n"
    '    <view x="210" wrappingAllowedX="false" y="10" frameRate="30.0" minPycor="0" height="280" '
    'showTickCounter="true" patchSize="30.0" fontSize="10" wrappingAllowedY="false" width="370" '
    'tickCounterLabel="ticks" maxPycor="8" updateMode="1" maxPxcor="11" minPxcor="0"></view>\n'
    '    <button x="10" y="10" height="40" disableUntilTicks="false" forever="false" kind="Observer" '
    'width="120">run-check</button>\n'
    "  </widgets>\n"
    "  <info><![CDATA[The check world of tools/landscape/wind_nls_check.py: the plain-NetLogo wind step "
    "(landscape/nls/wind-erosion.nls) on a world built by formula, recorded for the crate's test.]]></info>\n"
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
    model = out / "wind-nls-check.nlogox"
    model.write_text(MODEL, encoding="utf-8", newline="\n")
    base = os.environ.get("NETLOGO_HOME", r"C:\Program Files\NetLogo 7.0.4")
    exe = "java.exe" if os.name == "nt" else "java"
    if os.environ.get("JAVA_HOME"):
        java = os.path.join(os.environ["JAVA_HOME"], "bin", exe)
    else:
        # The Java NetLogo ships, else the one on the PATH.
        bundled = os.path.join(base, "runtime", "bin", exe)
        java = bundled if os.path.isfile(bundled) else (shutil.which("java") or exe)
    table = out / "wind-nls-table.csv"
    cmd = [
        java, "-XX:MaxRAMPercentage=50", "-Dfile.encoding=UTF-8",
        f"-Dnetlogo.docs.dir={base}", f"-Dnetlogo.models.dir={os.path.join(base, 'models')}",
        f"-Dnetlogo.extensions.dir={os.path.join(base, 'extensions')}",
        "--add-exports=java.base/java.lang=ALL-UNNAMED", "--add-exports=java.desktop/sun.awt=ALL-UNNAMED",
        "--add-exports=java.desktop/sun.java2d=ALL-UNNAMED",
        "-classpath", os.path.join(base, "app", "netlogo-7.0.4.jar"), "org.nlogo.headless.Main",
        "--model", str(model), "--experiment", "record", "--table", str(table), "--threads", "1",
    ]
    done = subprocess.run(cmd, capture_output=True, text=True, timeout=600)
    sys.stdout.write(done.stdout[-2000:])
    sys.stderr.write(done.stderr[-4000:])
    if table.exists():
        table.unlink()
    recorded = out / "wind-nls-recorded.csv"
    if done.returncode != 0 or not recorded.exists():
        sys.exit("NetLogo did not write " + str(recorded))
    text = recorded.read_text(encoding="utf-8").replace("\r\n", "\n")
    recorded.write_text(text, encoding="utf-8", newline="\n")
    print("wrote", recorded, len(text.splitlines()), "lines")


if __name__ == "__main__":
    main()
