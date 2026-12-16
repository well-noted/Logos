"""Writes the layer breeds of the Alaska model:
one directed link breed per layer, and the procedures that name them.

    python examples/alaska-mixed-economies/tools/make_alaska_layers.py          # write the file
    python examples/alaska-mixed-economies/tools/make_alaska_layers.py --check  # fail if stale

Reads  corpus/multiplex/alaska/{Wainwright,Kaktovik,Venetie}.layers, the layer keys (ours: names
       and attributes taken from the article and its supporting information, nothing of the
       networks themselves).
Writes src/alaska-layers.nls, for a model that says `extensions [ ... ]` with or without
       multiplex: the breeds, the keys as reporters, and the two procedures a plain-NetLogo
       importer needs because NetLogo can't make a link of a breed from a name it reads at run
       time (`mux-layer-link`, `mux-make-layer-link`).

The communities' keys name their layers differently (one says "sharing" where another says
"cooperative" and "helper-share"), so a model's breeds are the union by name, and a community
uses the ones its key names. Nothing is read from the edge files here: the files are GNU GPL v3
data, read by the model at run time, and no value of them goes into code.
Standard library only.
"""
import pathlib
import re
import sys

root = pathlib.Path(__file__).resolve().parent.parent
repo = root.parent.parent
KEYS = repo / "corpus" / "multiplex" / "alaska"
LAYERS = root / "src" / "alaska-layers.nls"

# (community, key file, edge file in the data repository). Kaktovik's file is spelled there
# without its last letter.
COMMUNITIES = [
    ("Wainwright", "Wainwright.layers", "Wainwright.edges"),
    ("Kaktovik", "Kaktovik.layers", "Kaktovi.edges"),
    ("Venetie", "Venetie.layers", "Venetie.edges"),
]

NAME = re.compile(r"[a-z][a-z0-9-]*")
# Names a layer can't have: the model's own words and NetLogo's.
TAKEN = {
    "turtles", "turtle", "links", "link", "patches", "patch", "breed", "globals", "to", "end",
    "true", "false", "nobody", "self", "myself", "other", "who", "color", "label", "shape", "size",
    "weight", "productivity",
}


def read_key(path):
    """The key's layers as (number, name, [(attribute, value) ...]), in the file's order."""
    layers = []
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        number, name, direction, *pairs = line.split()
        if direction != "directed":
            raise SystemExit(f"{path.name}: layer {name} is {direction}; the Alaska layers are directed")
        if not NAME.fullmatch(name) or name in TAKEN:
            raise SystemExit(f"{path.name}: \"{name}\" can't be a breed name")
        attributes = []
        for pair in pairs:
            attribute, _, value = pair.partition("=")
            if not attribute or not value:
                raise SystemExit(f"{path.name}: layer {name} has the attribute {pair!r}, not name=value")
            attributes.append((attribute, value))
        layers.append((int(number), name, attributes))
    numbers = [n for n, _, _ in layers]
    if numbers != list(range(1, len(layers) + 1)):
        raise SystemExit(f"{path.name}: the layers are numbered 1 to {len(layers)} in order")
    return layers


def quoted(text):
    if '"' in text or "\\" in text:
        raise SystemExit(f"{text!r} can't be written in a NetLogo string")
    return f'"{text}"'


def nl_list(items):
    return "[" + " ".join(items) + "]"


def layers_text(keys):
    names = sorted({name for layers in keys.values() for _, name, _ in layers})
    for name in names:
        if f"{name}-link" in names:
            raise SystemExit(f"\"{name}\" and \"{name}-link\" can't both be layers")
    out = [
        "; The layers of the Alaska communities: one directed link breed per layer, the union by name of",
        "; the three communities' keys, and the keys as reporters. WRITTEN BY",
        "; tools/make_alaska_layers.py FROM corpus/multiplex/alaska/*.layers. Don't edit it: change the",
        "; keys, then run the tool again. The edge files' numbers are not here: the model reads them.",
        "",
    ]
    for name in names:
        out.append(f"directed-link-breed [ {name} {name}-link ]")
    out += [
        "",
        "; The communities, in the order of the keys.",
        "to-report alaska-communities",
        "  report " + nl_list(quoted(c) for c, _, _ in COMMUNITIES),
        "end",
        "",
        "; A community's edge file, by its name in the data repository.",
        "to-report alaska-edge-file [ which ]",
    ]
    for community, _, edges in COMMUNITIES:
        out.append(f"  if which = {quoted(community)} [ report {quoted(edges)} ]")
    out += [
        '  error (word "there is no community \\"" which "\\"")',
        "end",
        "",
        "; A community's layer numbers and names, [[number name] ...], in the key's order.",
        "to-report alaska-layer-map [ which ]",
    ]
    for community, _, _ in COMMUNITIES:
        pairs = (f"[{n} {quoted(name)}]" for n, name, _ in keys[community])
        out.append(f"  if which = {quoted(community)} [ report (list " + " ".join(pairs) + ") ]")
    out += [
        '  error (word "there is no community \\"" which "\\"")',
        "end",
        "",
        "; A community's layer names, in the key's order.",
        "to-report alaska-layer-names [ which ]",
        "  report map [ entry -> item 1 entry ] alaska-layer-map which",
        "end",
        "",
        "; A community's layers' attributes, [[name [[attribute value] ...]] ...], in the key's order.",
        "to-report alaska-layer-attributes [ which ]",
    ]
    for community, _, _ in COMMUNITIES:
        entries = []
        for _, name, attributes in keys[community]:
            pairs = " ".join(f"[{quoted(a)} {quoted(v)}]" for a, v in attributes)
            entries.append(f"(list {quoted(name)} (list {pairs}))")
        out.append(f"  if which = {quoted(community)} [ report (list")
        out += [f"    {entry}" for entry in entries]
        out.append("  ) ]")
    out += [
        '  error (word "there is no community \\"" which "\\"")',
        "end",
        "",
        "; The link of a layer from one household to another, or nobody. (The importer in",
        "; src/multiplex-import-plain.nls needs this and the next one from the model: a breed can't",
        "; be named at run time.)",
        "to-report mux-layer-link [ layer from-node to-node ]",
    ]
    for name in names:
        out.append(f"  if layer = {quoted(name)} [ report [ out-{name}-link-to to-node ] of from-node ]")
    out += [
        '  error (word "there is no layer \\"" layer "\\"")',
        "end",
        "",
        "; All the links of a layer, as the agentset of its breed.",
        "to-report layer-links [ layer ]",
    ]
    for name in names:
        out.append(f"  if layer = {quoted(name)} [ report {name} ]")
    out += [
        '  error (word "there is no layer \\"" layer "\\"")',
        "end",
        "",
        "; Makes the link of a layer from one household to another. It makes no other.",
        "to mux-make-layer-link [ layer from-node to-node ]",
    ]
    for name in names:
        out.append(f"  if layer = {quoted(name)} [ ask from-node [ create-{name}-link-to to-node ] stop ]")
    out += [
        '  error (word "there is no layer \\"" layer "\\"")',
        "end",
    ]
    return "\n".join(out) + "\n"


def main():
    keys = {community: read_key(KEYS / key) for community, key, _ in COMMUNITIES}
    text = layers_text(keys)
    if "--check" in sys.argv:
        if not LAYERS.is_file() or LAYERS.read_text(encoding="utf-8") != text:
            raise SystemExit("stale, run tools/make_alaska_layers.py: src/alaska-layers.nls")
        print("alaska-layers.nls is what the keys give")
        return
    LAYERS.parent.mkdir(parents=True, exist_ok=True)
    with open(LAYERS, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("wrote", LAYERS.relative_to(repo))


if __name__ == "__main__":
    main()
