"""The bit check of the multiplex equations in equations/nls/eq-networks.nls against the full model.

    python tools/equations/mux_check.py

Runs, in NetLogo 7.0.4 headless, the Alaska multiplex showcase's own multiplex-plain.nls (the full
model: link breeds as layers, mux-interconnectedness and the rest) and the cut-down reporters
(layer-interconnectedness, relative-layer-interconnectedness, layer-participation,
node-layer-strength) on the same 300 random networks (3 to 12 nodes, 2 to 4 layers, one directed,
random weights), and compares every answer exactly (the same double). Prints one PASS or FAIL line.
"""
import pathlib
import shutil
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import golden  # noqa: E402

root = golden.root
CODE = r'''extensions [ array ]
__includes [ "multiplex-plain.nls" "eq-networks.nls" ]
undirected-link-breed [ las la ]
undirected-link-breed [ lbs lb ]
directed-link-breed [ lcs lc ]
undirected-link-breed [ lds ld ]
las-own [ weight ]
lbs-own [ weight ]
lcs-own [ weight ]
lds-own [ weight ]

to-report same? [ a b ] report (a = b) end

to add-links [ names ]
  foreach names [ name ->
    repeat random 9 [
      let a one-of turtles
      let b one-of turtles
      if a != b [
      if name = "las" [ ask a [ create-la-with b [ set weight random-float 1 ] ] ]
      if name = "lbs" [ ask a [ create-lb-with b [ set weight random-float 3 ] ] ]
      if name = "lcs" [ ask a [ create-lc-to b [ set weight random-float 0.1 ] ] ]
      if name = "lds" [ ask a [ create-ld-with b [ set weight random-float 1e6 ] ] ]
      ]
    ]
  ]
end

to run-check
  carefully [ run-check-body ] [ file-open "golden-out.txt" file-print (word "error: " error-message) file-close ]
end

to run-check-body
  clear-all
  random-seed 7
  if file-exists? "golden-out.txt" [ file-delete "golden-out.txt" ]
  file-open "golden-out.txt"
  let bad 0
  let why []
  let total 0
  repeat 300 [
    clear-turtles
    clear-links
    let n 3 + random 10
    create-turtles n
    let nl 2 + random 3
    let names sublist ["las" "lbs" "lcs" "lds"] 0 nl
    add-links names
    mux-set-context turtles names
    mux-set-weight "weight"
    let reference mux-edges
    add-links names
    let edges mux-edges
    let directed mux-directed-layers
    let weights map [ name -> map [ lk -> mux-link-weight lk ] mux-layer-links name ] names
    ; the whole-network measures
    set total total + 1
    if not same? mux-interconnectedness layer-interconnectedness n edges [ set bad bad + 1  set why lput "inter" why ]
    set total total + 1
    carefully [
      let a mux-relative-interconnectedness
      if not same? a relative-layer-interconnectedness n edges reference [ set bad bad + 1 ]
    ] [
      carefully [ let b relative-layer-interconnectedness n edges reference  set bad bad + 1 ] [ ]
    ]
    ; the node measures
    foreach sort turtles [ node ->
      let place [ who ] of node
      foreach ["in" "out" "any" "total"] [ d ->
        let dd ifelse-value d = "total" [ "any" ] [ d ]
        let degrees n-values nl [ l -> [ mux-layer-degree edges l (item l directed) dd ] of node ]
        set total total + 1
        if not same? ([ mux-participation d ] of node) layer-participation degrees [ set bad bad + 1  set why lput (list "part" d) why ]
        foreach range nl [ l ->
          set total total + 1
          let full [ mux-strength (item l names) d ] of node
          let cut node-layer-strength (item l edges) (item l weights) place (item l directed) d
          if not same? full cut [ set bad bad + 1  set why lput (list "str" d (item l directed) full cut) why ]
        ]
      ]
    ]
  ]
  file-print (word "checked " total " bad " bad)
  file-print (word "first " sublist why 0 (min (list 8 length why)))
  file-close
  reset-ticks
end
'''


def main():
    ex = root / "examples" / "alaska-mixed-economies" / "src" / "multiplex-plain.nls"
    with tempfile.TemporaryDirectory() as tmp:
        work = pathlib.Path(tmp)
        shutil.copyfile(ex, work / "multiplex-plain.nls")
        shutil.copyfile(golden.eqdir / "nls" / "eq-networks.nls", work / "eq-networks.nls")
        model = work / "check.nlogox"
        model.write_text(golden.model_text(CODE), encoding="utf-8")
        rc = golden.run_netlogo(model, work)
        out = work / "golden-out.txt"
        if rc != 0 or not out.exists():
            print(f"FAIL mux_check: NetLogo exit {rc}")
            sys.exit(1)
        line = out.read_text(encoding="utf-8").strip()
        print(line)
    ok = line.splitlines()[0].endswith("bad 0")
    print(("PASS " if ok else "FAIL ") + "mux_check: " + line)
    sys.exit(0 if ok else 1)


main()
