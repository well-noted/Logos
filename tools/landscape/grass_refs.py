"""Runs GRASS GIS on the landscape test grids and records its outputs as references.

    grass --tmp-project XY --exec python tools/landscape/grass_refs.py corpus/landscape

(On Windows with OSGeo4W the launcher is grass85.bat, and HOME must be set.) Reads
`<folder>/jobs.json` and `<folder>/grids/`, both written by
`cargo run -p logos-landscape --example make_grids -- <folder>`, and writes
`<folder>/grass/<case>/<map>.asc` (r.out.ascii, 17 decimals, -9999 for null) and
`<folder>/grass/record.json` (the GRASS version, each command run and each output's SHA-256).
`crates/logos-landscape/tests/grass.rs` compares the crate's results with these files, so the
tests need no GRASS.

Optional further arguments name the cases or suites to run again (for example `flow` or `pit`);
the other outputs and their record entries are kept.

GRASS is run as a program. Nothing here or in the crate comes from its source code.
"""

import hashlib
import json
import os
import subprocess
import sys

import grass.script as gs

NULL = "-9999"


def to_grass_ascii(src, dst):
    """An ESRI ASCII grid as the text r.in.ascii reads. Gives (rows, cols, cell size)."""
    head = {}
    rows = []
    with open(src) as f:
        for line in f:
            words = line.split()
            if not words:
                continue
            if words[0][0].isalpha() and words[0].lower() not in ("nan", "inf"):
                head[words[0].lower()] = words[1]
            else:
                rows.append(line.strip())
    ncols, nrows, cell = int(head["ncols"]), int(head["nrows"]), float(head["cellsize"])
    with open(dst, "w", newline="\n") as f:
        f.write("north: %r\nsouth: 0\neast: %r\nwest: 0\nrows: %d\ncols: %d\nnull: %s\n"
                % (nrows * cell, ncols * cell, nrows, ncols, head.get("nodata_value", NULL)))
        f.write("\n".join(rows) + "\n")
    return nrows, ncols, cell


class Recorder:
    def __init__(self, folder, only):
        self.folder = folder
        self.out = os.path.join(folder, "grass")
        self.tmp = os.path.join(self.out, "_tmp")
        os.makedirs(self.tmp, exist_ok=True)
        self.only = only
        self.entries = []
        self.commands = []
        self.notes = []

    def run(self, module, flags="", **options):
        text = module + ("" if not flags else " -" + flags)
        for key in options:
            text += " %s=%s" % (key, options[key])
        self.commands.append(text)
        gs.run_command(module, flags=flags, overwrite=True, quiet=True, **options)

    def load(self, name, file):
        tmp = os.path.join(self.tmp, name + ".txt")
        shape = to_grass_ascii(os.path.join(self.folder, "grids", file), tmp)
        self.run("r.in.ascii", input=tmp, output=name, type="DCELL")
        self.commands[-1] = "r.in.ascii input=grids/%s output=%s type=DCELL" % (file, name)
        return shape

    def save(self, case, maps):
        """Writes each map of `maps` (GRASS name -> file name) and gives their hashes."""
        folder = os.path.join(self.out, case)
        os.makedirs(folder, exist_ok=True)
        hashes = {}
        for grass_name, file_name in maps.items():
            path = os.path.join(folder, file_name + ".asc")
            gs.run_command("r.out.ascii", input=grass_name, output=path, precision=17,
                           null_value=NULL, overwrite=True, quiet=True)
            with open(path, "rb") as f:
                data = f.read().replace(b"\r\n", b"\n")
            with open(path, "wb") as f:
                f.write(data)
            hashes[file_name + ".asc"] = hashlib.sha256(data).hexdigest()
        return hashes

    def job(self, job):
        case, suite = job["case"], job["suite"]
        if self.only and case not in self.only and suite not in self.only:
            return
        if suite == "landdyn" and not os.environ.get("LOGOS_LANDDYN_SCRIPT"):
            print("%s / %s: skipped, LOGOS_LANDDYN_SCRIPT is not set" % (case, suite))
            return
        self.commands = []
        self.notes = []
        rows, cols, cell = self.load("dem", job["input"])
        self.run("g.region", raster="dem")
        maps = getattr(self, "suite_" + suite)(job, rows, cols, cell)
        entry = {"case": case, "suite": suite, "input": job["input"],
                 "commands": self.commands, "outputs": self.save(case, maps)}
        if self.notes:
            entry["notes"] = self.notes
        self.entries.append(entry)
        print("%s / %s: %d maps" % (case, suite, len(maps)))

    # -- the suites: each gives {GRASS map: output file name} ------------------------------

    def suite_slope(self, job, rows, cols, cell):
        # -n: aspect clockwise from north, which is a NetLogo heading.
        self.run("r.slope.aspect", flags="n", elevation="dem", slope="slope", aspect="aspect",
                 pcurvature="pcurv", tcurvature="tcurv", precision="DCELL")
        return {"slope": "slope", "aspect": "aspect", "pcurv": "pcurv", "tcurv": "tcurv"}

    def suite_partials(self, job, rows, cols, cell):
        self.run("r.slope.aspect", elevation="dem", dx="dx", dy="dy", dxx="dxx", dyy="dyy",
                 dxy="dxy", precision="DCELL")
        return {m: m for m in ("dx", "dy", "dxx", "dyy", "dxy")}

    def suite_edges(self, job, rows, cols, cell):
        # -e: estimates at the edges of the region and beside null cells.
        self.run("r.slope.aspect", flags="ne", elevation="dem", slope="slope_e",
                 aspect="aspect_e", pcurvature="pcurv_e", tcurvature="tcurv_e",
                 precision="DCELL")
        return {m: m for m in ("slope_e", "aspect_e", "pcurv_e", "tcurv_e")}

    def suite_relief(self, job, rows, cols, cell):
        maps = {}
        for altitude, azimuth in job["suns"]:
            name = "relief_%d_%d" % (altitude, azimuth)
            self.run("r.relief", input="dem", output=name, altitude=altitude, azimuth=azimuth)
            maps[name] = name
        return maps

    def suite_fill(self, job, rows, cols, cell):
        maps = {}
        # r.fill.dir may need several passes: run it on its own output until nothing changes.
        source = "dem"
        for n in range(1, 21):
            self.run("r.fill.dir", input=source, output="fd_filled", direction="fd_dir")
            self.run("r.mapcalc", expression="fd_diff = abs(fd_filled - %s)" % source)
            change = float(gs.parse_command("r.univar", flags="g", map="fd_diff")["max"])
            self.run("r.mapcalc", expression="fd_pass = fd_filled")
            source = "fd_pass"
            if change == 0.0:
                self.notes.append("r.fill.dir: no change on pass %d" % n)
                break
        else:
            self.notes.append("r.fill.dir: still changing after 20 passes")
        maps["fd_pass"] = "fill_dir"
        # Its directions on the surface once nothing changes: steepest descent (D8).
        maps["fd_dir"] = "fill_dir_direction"
        try:
            self.run("r.terraflow", elevation="dem", filled="tf_filled", direction="tf_dir",
                     swatershed="tf_swater", accumulation="tf_acc", tci="tf_tci",
                     stats=os.path.join(self.tmp, "tf_stats.txt"))
            maps["tf_filled"] = "terraflow_filled"
        except Exception as e:  # not built on every platform
            self.commands.pop()
            self.notes.append("r.terraflow did not run: %s" % type(e).__name__)
        return maps

    def suite_flow(self, job, rows, cols, cell):
        # "dem" is this crate's filled surface, rounded to millimeters (r.watershed works in
        # whole millimeters). -s: single flow direction (D8). -a: positive accumulation also
        # where flow may come from outside the region.
        self.run("r.watershed", flags="sa", elevation="dem", accumulation="acc_sfd",
                 drainage="drain_sfd")
        self.run("r.watershed", flags="a", elevation="dem", accumulation="acc_mfd",
                 drainage="drain_mfd", tci="tci", convergence=5)
        maps = {"acc_sfd": "acc_sfd", "drain_sfd": "drain_sfd", "acc_mfd": "acc_mfd",
                "tci": "tci"}
        for n, (row, col) in enumerate(job["outlets"]):
            x, y = (col + 0.5) * cell, (rows - row - 0.5) * cell
            name = "basin_%d" % n
            self.run("r.water.outlet", input="drain_sfd", output=name,
                     coordinates="%r,%r" % (x, y))
            maps[name] = name
        # The surface as it was, with its depressions: a looser comparison.
        self.load("raw", job["raw"])
        self.run("r.watershed", flags="sa", elevation="raw", accumulation="acc_raw_sfd",
                 drainage="drain_raw_sfd")
        maps["acc_raw_sfd"] = "acc_raw_sfd"
        return maps


    def suite_cost(self, job, rows, cols, cell):
        # "dem" is a cost surface here. No -k: steps to the eight neighbors only.
        self.run("r.cost", input="dem", output="cost", start_coordinates=self.points(job["sources"], rows, cell))
        return {"cost": "cost"}

    def suite_walk(self, job, rows, cols, cell):
        # Walking time over the elevation alone: a friction of 0 everywhere.
        self.run("r.mapcalc", expression="zero = 0.0")
        self.run("r.walk", elevation="dem", friction="zero", output="walk",
                 start_coordinates=self.points(job["sources"], rows, cell))
        return {"walk": "walk"}

    def suite_view(self, job, rows, cols, cell):
        maps = {}
        for n, (row, col, eye, target, radius) in enumerate(job["views"]):
            name = "view_%d" % n
            options = {}
            if radius >= 0:
                options["max_distance"] = radius
            # -b: 1 where visible, 0 where not.
            self.run("r.viewshed", flags="b", input="dem", output=name,
                     coordinates=self.points([[row, col]], rows, cell),
                     observer_elevation=eye, target_elevation=target, **options)
            maps[name] = name
        return maps

    def suite_evol(self, job, rows, cols, cell):
        # A year of r.landscape.evol (a GRASS add-on by Ullah, Barton and Mitasova; it has to
        # be installed) with fixed reference settings, keeping its working maps
        # (-k), from which the flow accumulation, the transport capacity's two components and
        # the change in elevation are saved beside the new elevation and soil depth.
        self.load("evol_bedrock", job["bedrock"])
        self.load("evol_cover", job["cover"])
        prefix = "ev_%s_" % job["name"]
        self.run("r.landscape.evol", flags="k", elev="dem", initbdrk="evol_bedrock",
                 prefx=prefix, outdem="elevation", outsoil="soildepth", number=1, k=0.3,
                 c="evol_cover", p=1.0, sdensity=1218.4, transp_eq=job["equation"], rain=100,
                 storms=20, stormlength=24, stormi=0.05, r=720, manningn=0.03, convergence=5,
                 statsout=os.path.join(self.tmp, "evol_stats.txt"))
        kept = {"flowacc0001": "flowacc", "Qsx_0001": "qsx", "Qsy_0001": "qsy",
                "ED_rate0001": "change", "elevation0001": "elevation",
                "soildepth0001": "soildepth"}
        return {prefix + grass_name: "evol_%s_%s" % (job["name"], file_name)
                for grass_name, file_name in kept.items()}

    def suite_landdyn(self, job, rows, cols, cell):
        # A year of the LandDyn script (the MedLand project's GRASS 6 r.landscape.evol, in the
        # MedLand reconstruction's version for GRASS 8), with the settings of the
        # reconstruction's main case, keeping its working maps (-k). The script is not part of
        # GRASS: LOGOS_LANDDYN_SCRIPT names the file. It is run as a program; nothing here or
        # in the crate comes from its code.
        script = os.environ["LOGOS_LANDDYN_SCRIPT"]
        self.load("evol_bedrock", job["bedrock"])
        self.load("evol_cover", job["cover"])
        prefix = "ld_%s_" % job["name"]
        first, second, third = job["cutoffs"]
        args = ["-k", "elev=dem", "initbdrk=evol_bedrock", "c=evol_cover", "prefx=" + prefix,
                "outdem=elevation", "outsoil=soildepth", "k=0.42", "sdensity=1.25", "kappa=1",
                "kt=0.0001", "rain=20.61", "r=4.54", "storms=25", "stormlength=24", "speed=1.4",
                "cutoff1=%r" % first, "cutoff2=%r" % second, "cutoff3=%r" % third]
        self.commands.append("r.landscape.evol (LandDyn) " + " ".join(args))
        subprocess.run([sys.executable, script] + args + ["--overwrite", "--quiet"], check=True,
                       capture_output=True)
        kept = {"flowacc0001": "flowacc", "TEMPORARY_UNSMOOTHED_ED_rate0001": "unlimited",
                "ED_rate": "change", "elevation": "elevation"}
        return {prefix + grass_name: "landdyn_%s_%s" % (job["name"], file_name)
                for grass_name, file_name in kept.items()}

    def suite_water(self, job, rows, cols, cell):
        # Overland flow by random walkers, one thread and a fixed seed so a run repeats. The
        # x and y derivatives are left for r.sim.water to compute from the elevation.
        self.run("r.sim.water", elevation="dem", depth="water_depth",
                 discharge="water_discharge", rain_value=job["rain"], infil_value=0,
                 man_value=job["manning"], niterations=int(job["minutes"]),
                 output_step=int(job["minutes"]), random_seed=1, nprocs=1)
        return {"water_depth": "water_depth", "water_discharge": "water_discharge"}

    @staticmethod
    def points(cells, rows, cell):
        """Cell centers as x,y,x,y,... for (row, column) pairs."""
        return ",".join("%r,%r" % ((col + 0.5) * cell, (rows - row - 0.5) * cell)
                        for row, col in cells)


def main():
    folder = sys.argv[1] if len(sys.argv) > 1 else "corpus/landscape"
    only = set(sys.argv[2:])
    with open(os.path.join(folder, "jobs.json")) as f:
        jobs = json.load(f)["jobs"]
    rec = Recorder(folder, only)
    for job in jobs:
        rec.job(job)
    record_path = os.path.join(rec.out, "record.json")
    entries = rec.entries
    if os.path.isfile(record_path):
        # Runs that were not made again keep their entries. A run is told from the others of
        # its case and suite by the first of its outputs.
        def key(entry):
            return (entry["case"], entry["suite"], sorted(entry["outputs"])[0])

        with open(record_path) as f:
            kept = {key(e): e for e in json.load(f)["runs"]}
        made = {key(e): e for e in entries}
        if not only:
            for k in [k for k in kept if (k[0], k[1]) in {(m[0], m[1]) for m in made}]:
                del kept[k]
        kept.update(made)
        order = {(j["case"], j["suite"]): n for n, j in enumerate(jobs)}
        entries = sorted(kept.values(),
                         key=lambda e: (order.get((e["case"], e["suite"]), len(order)), key(e)[2]))
    version = gs.parse_command("g.version", flags="g")
    record = {"grass": {k: version[k] for k in sorted(version)},
              "how": "grass --tmp-project XY --exec python tools/landscape/grass_refs.py",
              "runs": entries}
    with open(record_path, "w", newline="\n") as f:
        json.dump(record, f, indent=1)
        f.write("\n")
    for name in os.listdir(rec.tmp):
        os.remove(os.path.join(rec.tmp, name))
    os.rmdir(rec.tmp)
    print("recorded %d runs in %s" % (len(entries), record_path))


if __name__ == "__main__":
    main()
