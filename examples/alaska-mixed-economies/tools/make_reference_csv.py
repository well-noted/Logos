"""Writes data/baggio-fig3.csv, the published curves the model draws beside its own (the two-line
plot: the live run and "Baggio et al. 2016"), from corpus/multiplex/alaska/fig3.txt.

    python examples/alaska-mixed-economies/tools/make_reference_csv.py          # write the file
    python examples/alaska-mixed-economies/tools/make_reference_csv.py --check  # fail if stale

fig3.txt holds the vertices of the 27 curves of Fig. 3 of Baggio et al. (2016), PNAS 113(48):
13708-13713, read from the figure's own vector drawing to four decimals (corpus/multiplex/alaska/
README.md says how). This tool only reshapes them into one table, one row per vertex:

    community,unit,targeting,fraction,value,note

`unit` is households, relations, resources (the figure's word for species), or a category of
species (terrestrial, marine, riverine); `targeting` is targeted or random (a random curve is the
figure's mean of 100 realizations); `fraction` is the fraction removed and `value` the relative
interconnectedness. `note` is empty, or says where the project's replication does not reproduce
the curve. The figure shows no band around the
random curves that was read, so none is in the file. Standard library only.
"""
import pathlib
import sys

root = pathlib.Path(__file__).resolve().parent.parent
repo = root.parent.parent
FIG3 = repo / "corpus" / "multiplex" / "alaska" / "fig3.txt"
OUT = root / "data" / "baggio-fig3.csv"

# Where the replication does not reproduce the published curve (replication note, section 6):
# (community, unit, targeting) -> note. No comma in a note: the file is read by NetLogo's csv.
NOTES = {
    ("Wainwright", "marine", "targeted"): "the files do not give this curve: the figure's first two steps are those of removing a beluga layer with the bowhead (replication note section 6 item 5)",
    ("Wainwright", "riverine", "targeted"): "the files do not give this curve: the figure is level at what removing one beluga layer leaves (replication note section 6 item 4)",
    ("Kaktovik", "riverine", "targeted"): "the files do not give this curve: the figure is level at what removing one beluga layer leaves (replication note section 6 item 4)",
    ("Kaktovik", "relations", "targeted"): "the last steps differ from the files by under half a percent (replication note section 6 item 6)",
    ("Venetie", "relations", "targeted"): "the last steps differ from the files by under half a percent (replication note section 6 item 6)",
}


def curves():
    """(community, unit, targeting, [(fraction, value) ...]) for each curve of fig3.txt."""
    out = []
    for line in FIG3.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("curve "):
            _, community, unit, targeting = line.split()
            out.append((community, unit, targeting, []))
        else:
            fraction, value = line.split()
            float(fraction), float(value)
            out[-1][3].append((fraction, value))
    return out


def csv_text():
    lines = ["community,unit,targeting,fraction,value,note"]
    for community, unit, targeting, points in curves():
        note = NOTES.get((community, unit, targeting), "")
        if "," in note:
            raise SystemExit("a note has a comma in it")
        for fraction, value in points:
            lines.append(f"{community},{unit},{targeting},{fraction},{value},{note}")
    return "\n".join(lines) + "\n"


def main():
    text = csv_text()
    if "--check" in sys.argv:
        if not OUT.is_file() or OUT.read_text(encoding="utf-8") != text:
            raise SystemExit("stale, run tools/make_reference_csv.py: data/baggio-fig3.csv")
        print("baggio-fig3.csv is what fig3.txt gives")
        return
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("wrote", OUT.relative_to(repo), len(text.splitlines()) - 1, "rows")


if __name__ == "__main__":
    main()
