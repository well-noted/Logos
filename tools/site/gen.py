# Generates the static Logos website.
#   python tools/site/gen.py [site_dir]      (default: site/, run from the repository root)
# Every page is plain HTML with relative paths, so the folder works at any URL depth.
# Images and icons are copied from docs/media; facts come from README.md and the docs it links.
import sys, pathlib, shutil

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "site"
MEDIA = ROOT / "docs" / "media"

GH = "https://github.com/well-noted/Logos"
ISSUES = GH + "/issues"
RELEASES = GH + "/releases"
V = "0.1.0"
DL_WIN = f"{GH}/releases/download/v{V}/Logos_{V}_x64-setup.exe"
DL_LIN = f"{GH}/releases/download/v{V}/logos-{V}-linux-x86_64.tar.gz"
DL_MAC = f"{GH}/releases/download/v{V}/Logos_{V}_aarch64.dmg"
SHA = "aa28d7b3d9d75f5dacb4575c3156d663d5851ad96b168d7a958778518aedfa34"
RELEASED = "2026-12-11"

def S(text):
    """A visible stand-in for a fact that is not settled. None are left in this version."""
    return f'<mark class="standin">[CONFIRM: {text}]</mark>'

def doc(path, text=None, folder=False):
    kind = "tree" if folder else "blob"
    return f'<a href="{GH}/{kind}/main/{path}">{text or path}</a>'

NAV = [
    ("index.html", "Home"),
    ("features.html", "Features"),
    ("equality.html", "Equality"),
    ("speed.html", "Speed"),
    ("get-started.html", "Get started"),
    ("platforms.html", "Platforms and limits"),
    ("faq.html", "FAQ"),
    ("documents.html", "Documents"),
]

# Images copied into assets/ (name in docs/media, optional subfolder in the source).
IMAGES = [
    "main-window.png", "run.gif", "notebook.png", "classroom-sweep.png", "classroom-preset.png",
    "classroom-assignment.png", "experiment-results.png", "flowchart.gif", "assistant-edit.png",
    "companion.png", "walkthrough-step.png", "welcome.png", "welcome-dark.png",
    "look-classic-light.png", "look-classic-dark.png", "look-modern-light.png", "look-modern-dark.png",
    "dustbowl-3d.gif", "conversation-3d.gif", "multiplex-3d.gif", "find-place.gif",
    "widget-colors.png", "style-picker.png", "compare-engines.png", "platform-proof.png",
]
LOGOS = ["logos-lockup-descriptor-on-dark.svg", "logos-lockup-descriptor-on-light.svg", "logos-mark-square.svg"]
ICONS = ["windows.svg", "linux.svg", "apple.svg"]

def copy_assets():
    a = OUT / "assets"
    (a / "icons").mkdir(parents=True, exist_ok=True)
    for n in IMAGES:
        shutil.copyfile(MEDIA / n, a / n)
    for n in LOGOS:
        shutil.copyfile(MEDIA / "logo" / n, a / n)
    for n in ICONS:
        shutil.copyfile(MEDIA / "icons" / n, a / "icons" / n)

def page(fname, title, body, desc):
    nav = "\n".join(
        '        <li><a href="%s"%s>%s</a></li>' % (h, ' aria-current="page"' if h == fname else "", t)
        for h, t in NAV)
    full_title = "Logos" if fname == "index.html" else f"{title} -- Logos"
    html = f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{full_title}</title>
  <meta name="description" content="{desc}">
  <meta name="color-scheme" content="light dark">
  <link rel="icon" href="assets/logos-mark-square.svg" type="image/svg+xml">
  <link rel="stylesheet" href="assets/site.css">
</head>
<body>
  <a class="skip" href="#main">Skip to content</a>
  <header class="site">
    <div class="wrap">
      <a class="brand" href="index.html">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="assets/logos-lockup-descriptor-on-dark.svg">
          <img src="assets/logos-lockup-descriptor-on-light.svg" width="164" height="40" alt="Logos for agent-based modeling, home">
        </picture>
      </a>
      <nav aria-label="Main">
        <ul>
{nav}
        </ul>
      </nav>
    </div>
  </header>
  <main id="main" tabindex="-1">
    <div class="wrap">
{body}
    </div>
  </main>
  <footer class="site">
    <div class="wrap cols">
      <section aria-labelledby="f-license">
        <h2 id="f-license">License</h2>
        <p>The Rust code, the protocol, the Python client and the documentation are MIT or Apache-2.0, at your option. The JVM bridge, which runs inside NetLogo's process, is GPL-3.0-or-later. The models in <code>corpus/</code> are CC BY-NC-SA 3.0. Details: <a href="documents.html#license">License</a>.</p>
      </section>
      <section aria-labelledby="f-problems">
        <h2 id="f-problems">Report a problem</h2>
        <p>Bug reports are welcome on the repository's <a href="{ISSUES}">issue tracker</a>. Say what you did, what you expected and what happened, and attach the model if you can share it. Don't attach files that contain keys or other secrets.</p>
      </section>
      <section aria-labelledby="f-about">
        <h2 id="f-about">About</h2>
        <p>Logos Preview v{V}, released {RELEASED}. <a href="{GH}">Source on GitHub</a>. NetLogo is copyright Uri Wilensky and is distributed under the GNU General Public License. Logos is not affiliated with the NetLogo project or Northwestern University.</p>
      </section>
    </div>
  </footer>
</body>
</html>
"""
    (OUT / fname).write_text(html, encoding="utf-8", newline="\n")

def fig(src, alt, cap, w, h):
    return (f'<figure><img src="assets/{src}" alt="{alt}" width="{w}" height="{h}" loading="lazy">'
            f'<figcaption>{cap}</figcaption></figure>')

def table(head, rows, caption=None, num=(), cls=""):
    cap = f"<caption>{caption}</caption>" if caption else ""
    th = "".join('<th scope="col"%s>%s</th>' % (' class="num"' if i in num else "", c) for i, c in enumerate(head))
    body = ""
    for r in rows:
        cells = ""
        for i, c in enumerate(r):
            if i == 0:
                cells += f'<th scope="row">{c}</th>'
            else:
                cells += '<td%s>%s</td>' % (' class="num"' if i in num else "", c)
        body += f"<tr>{cells}</tr>\n"
    return f'<div class="table-scroll"><table{cls}>{cap}<thead><tr>{th}</tr></thead><tbody>\n{body}</tbody></table></div>'

def pager(prev=None, nxt=None):
    p = f'<a href="{prev[0]}">&larr; {prev[1]}</a>' if prev else "<span></span>"
    n = f'<a href="{nxt[0]}">{nxt[1]} &rarr;</a>' if nxt else "<span></span>"
    return f'<nav class="pager" aria-label="Next and previous pages">{p}{n}</nav>'

def details(summary, inner, open_=False):
    return f'<details{" open" if open_ else ""}><summary>{summary}</summary>\n{inner}\n</details>'

RULE = ('<div class="rule" role="note" aria-label="The rule"><p><strong>The rule:</strong> the same seed gives the '
        'same numbers, the same pictures and the same error messages as NetLogo 7.0.4, bit for bit.</p></div>')

# ---------------------------------------------------------------- Home
def dl_item(href, icon, name, sub):
    return (f'<li><a class="dl" href="{href}"><img src="assets/icons/{icon}" alt="" width="28" height="28">'
            f'<span><strong>{name}</strong><small>{sub}</small></span></a></li>')

home = f"""
<h1>Open your NetLogo models. Explore, record, teach and share.</h1>
<p class="lede">Logos opens NetLogo 7.0.4 models and runs them on NetLogo itself or on its own engine, an independent reimplementation of NetLogo 7.0.4 in Rust that needs neither NetLogo nor Java.</p>

{RULE}

<ul class="facts" aria-label="At a glance">
  <li>Preview v{V}, released {RELEASED}</li>
  <li>NetLogo 7.0.4 compatible</li>
  <li><a href="equality.html">24 of 24 conformance models match</a></li>
  <li><a href="speed.html">Faster on 409 of 457 timed models</a></li>
</ul>

<section class="downloads" aria-labelledby="dl-h">
  <h2 id="dl-h">Download Logos {V}</h2>
  <ul class="dl-row">
    {dl_item(DL_WIN, "windows.svg", "Windows", "Installer, x86-64")}
    {dl_item(DL_LIN, "linux.svg", "Linux", "Ubuntu 26.04 and newer")}
    {dl_item(DL_MAC, "apple.svg", "macOS", "Apple silicon, experimental, unsigned")}
  </ul>
  <p class="small">Windows installer <code>Logos_{V}_x64-setup.exe</code>, SHA-256 <code class="hash">{SHA}</code>. More under <a href="platforms.html">Platforms and limits</a>, and all files on the <a href="{RELEASES}">releases page</a>.</p>
  <p class="small">Platform icons: Apple and Linux from <a href="https://simpleicons.org">Simple Icons</a> (CC0 1.0); Windows from <a href="https://fontawesome.com">Font Awesome</a> Free 6.7.2 (<a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>).</p>
</section>

<div class="actions">
  <a class="cta" href="get-started.html">Get started</a>
  <a class="cta alt" href="preview/">Try a model in your browser</a>
  <a class="cta alt" href="equality.html">How equality is measured</a>
</div>

{fig("main-window.png", "The Logos main window with a model's interface, view and plots", "The Logos main window.", 1600, 1000)}

<div class="note">
  <p><strong>Logos is a preview.</strong> Windows is supported. Linux has a prebuilt download for Ubuntu 26.04 and newer, checked by the same equality sweep. macOS has an experimental disk image. Expect bugs and changes between versions, and back up your models before you open them in Logos. What isn't done yet is on <a href="platforms.html#limits">Platforms and limits</a>.</p>
</div>

<h2>Why Logos</h2>
<p><strong>Keep your NetLogo model. Add 3D views, recording, notebooks, teaching tools and export around it.</strong></p>
<ul>
  <li><strong>One rule for results.</strong> Same seed, same numbers as NetLogo 7.0.4, bit for bit. <a href="equality.html">The checks are published</a>, exceptions included.</li>
  <li><strong>Faster experiments.</strong> Of 457 library models timed on both engines, Logos finished sooner on 409 and within 5% of the time on 28. <a href="speed.html">The numbers</a>.</li>
  <li><strong>Machine code and threads.</strong> Procedures that run often compile to machine code; BehaviorSpace runs can spread across threads.</li>
  <li><strong>3D from a 2D model.</strong> Network floors, conversation points, hover cards, and a player that keeps and compares runs.</li>
  <li><strong>Record and share.</strong> A run to GIF or MP4, a model to one web page that runs offline, citations in and out.</li>
  <li><strong>Classroom tools.</strong> Sweeps, instructor presets, assignment packages and guided tours, inside the app.</li>
  <li><strong>Still a NetLogo model.</strong> Logos hints are comment lines NetLogo 7.0.4 ignores, so the file still opens and runs in NetLogo. Notebooks are standard <code>.ipynb</code> files.</li>
</ul>

<h2>Two engines, one label</h2>
<p>Logos runs a model on NetLogo through a bridge, or on its own engine. Each model gets a label in the status bar: <strong>Verified</strong>, <strong>Supported</strong> or <strong>NetLogo only</strong>. If a run reaches something the native engine lacks, Logos says so and offers to reopen the model on NetLogo 7.0.4. NetLogo 7.0.4 is needed only for the NetLogo engine and for models the native engine can't run.</p>

{table(["What you do", "In NetLogo 7.0.4", "In Logos"], [
  ["Open your <code>.nlogox</code> models", "Native format", "Opens them, with Interface, Info and Code tabs"],
  ["Same results at the same seed", "The reference", "The project's rule: bit for bit. Measured: <a href=\"equality.html\">24 of 24 conformance models</a>"],
  ["Run without Java", "--", "Native engine in Rust"],
  ["3D view of a 2D model", "--", "Network floors, conversation points, player bar, compare two runs"],
  ["Run recorder", "--", "The app's Record button, or <code>logos record</code>, to GIF or MP4"],
  ["Web page export", "--", "One offline HTML page for supported models"],
  ["Notebooks beside the model", "--", "Jupyter notebooks (<code>.ipynb</code>) in a Notebooks tab, with math in Markdown cells"],
  ["Open in NetLogo again", "Same", "Hints are comment lines NetLogo ignores; <code>logos export</code> writes a <code>.nlogox</code>"],
], caption="What NetLogo 7.0.4 does, and what Logos adds. A dash means the row describes only Logos.")}

<div class="grid">
  {fig("run.gif", "Wolf Sheep Predation running in Logos: sheep, wolves and grass in the view", "Wolf Sheep Predation running.", 680, 385)}
  {fig("notebook.png", "A Jupyter notebook open in its own tab beside a model", "A notebook beside the model.", 1100, 764)}
  {fig("classroom-sweep.png", "A classroom one-factor sweep with a summary table and a chart of each run", "A one-factor classroom sweep.", 1313, 753)}
  {fig("experiment-results.png", "A finished BehaviorSpace experiment with its chart and table", "Experiment results.", 1100, 847)}
</div>
"""
page("index.html", "Home", home,
     "Logos opens NetLogo 7.0.4 models and runs them on NetLogo or on its own Rust engine: same seed, same numbers, bit for bit.")

# ---------------------------------------------------------------- Features
features = f"""
<h1>Features</h1>
<p class="lede">Your NetLogo model stays a NetLogo model. These tools work around it.</p>

<nav class="toc" aria-labelledby="toc-h">
<h2 id="toc-h">On this page</h2>
<ol>
  <li><a href="#recorder">The run recorder</a></li>
  <li><a href="#machine-code">Machine code and parallel runs</a></li>
  <li><a href="#view3d">3D view, hover cards and run comparison</a></li>
  <li><a href="#landscapes">Landscapes, networks and place models</a></li>
  <li><a href="#citations">Data dictionaries and citations</a></li>
  <li><a href="#export">Export to NetLogo and to one web page</a></li>
  <li><a href="#notebooks">Notebooks and the Files pane</a></li>
  <li><a href="#teaching">Teaching and guided tours</a></li>
  <li><a href="#llm">Language-model calls, recorded and replayed</a></li>
  <li><a href="#looks">Looks and widget colors</a></li>
  <li><a href="#gpu">GPU diffusion</a></li>
  <li><a href="#also">Also in the box</a></li>
  <li><a href="#languages">Languages</a></li>
  <li><a href="#cli">The command line</a></li>
</ol>
</nav>

<h2 id="recorder">The run recorder</h2>
<p><strong>One command turns a run into a GIF or an MP4.</strong></p>
<ul>
  <li><code>logos record MODEL OUT.gif</code> writes a GIF; a path ending in <code>.mp4</code> writes an MP4 at 25 frames a second.</li>
  <li>It records on the native engine by default, or on NetLogo 7.0.4 with <code>--engine netlogo</code>.</li>
  <li>Stop after <code>--steps N</code> or <code>--until REPORTER</code>; fix <code>--seed S</code>; set sliders with <code>--set VAR=VALUE</code>.</li>
  <li>Capture on every display or every N ticks with <code>--every display|ticks=N</code>.</li>
  <li>Cap size with <code>--max-frames N</code> (600 by default) and <code>--max-bytes N</code> (64 MiB by default).</li>
  <li>In the app, the run strip has a Record button and the Run menu has <strong>Record the run&hellip;</strong> (<kbd>F7</kbd>). Both use the same recorder, on either engine.</li>
  <li>Recording only reads the world and draws no random number, so a run gives the same numbers with and without it. All 522 library models that take a step kept identical worlds with the recorder on.</li>
</ul>
{details("All <code>logos record</code> options", '''<pre><code>logos record MODEL OUT.gif|OUT.mp4 [--steps N] [--until REPORTER] [--seed S]
  [--set VAR=VALUE]... [--setup CMD] [--go CMD] [--every display|ticks=N]
  [--scale S] [--fps F] [--max-frames N] [--max-bytes N] [--report REPORTER]...
  [--engine native|netlogo]</code></pre>
<ul>
  <li>MP4 uses Windows' own H.264 encoder (Media Foundation).</li>
  <li>On NetLogo, each frame is NetLogo's own drawing, and view overlays are left out.</li>
  <li>Full guide: ''' + doc("docs/record-run.md") + '''.</li>
</ul>''')}

<h2 id="machine-code">Machine code and parallel runs</h2>
<p><strong>Your NetLogo code, compiled to machine code while it runs.</strong></p>
<ul>
  <li>Procedures that run often are compiled to machine code on a thread of their own, once a body has run 32 times.</li>
  <li>Machine code changes speed, not results: with it on, all 575 library models gave exactly the tree-walking engine's world (<a href="equality.html#library">Equality</a>).</li>
  <li><strong>Parallel runs:</strong> native BehaviorSpace runs can spread across threads. In <code>exact</code> mode, all 24 conformance models gave the same world on 1 and on 8 threads; <code>fast</code> mode is checked by a statistical test against the recorded runs instead of bit for bit.</li>
</ul>
{table(["Setting", "Where", "Values"], [
  ["Machine code", "Settings &gt; Running models, or <code>[engine]</code>", "<code>jit = false</code> to turn off"],
  ["Machine code", "Command line / environment", "<code>--no-jit</code>, <code>LOGOS_JIT=0</code>"],
  ["Parallel runs", "Settings &gt; Running models, or <code>[engine]</code>", "<code>parallel = off</code>, <code>exact</code>, <code>fast</code>"],
])}
<p>Machine code is on by default on x86-64 Windows and Linux, and off everywhere else, macOS included. Turning it off costs speed, not correctness.</p>

<h2 id="view3d">3D view, hover cards and run comparison</h2>
<p><strong>Explore a 2D NetLogo model in 3D, configured by comment lines NetLogo ignores.</strong></p>
{table(["Hint line", "What it gives you"], [
  ["<code>; @view3d-network</code>, <code>; @view3d-floor</code>", "<strong>Network floors:</strong> one translucent floor per layer, nodes in the same place on each, links as arcs, up to 96 floors"],
  ["<code>; @view3d-points</code>, <code>; @view3d-marker</code>, <code>; @view3d-measure</code>", "<strong>Meaning space:</strong> a bubble for each turn, meaning over time, speaker colors"],
  ["<code>; @view-hover</code>", "<strong>Hover and tap cards</strong> on turtles and links in the 2D view and the Landscape tab; rows may not call the model's own procedures"],
  ["<code>; @widget-wrap \"&lt;monitor name&gt;\"</code>", "<strong>Wrapping monitors</strong> for long values"],
  ["<code>; @view3d off</code>", "No 3D for this model, with \"Show the patches anyway\""],
])}
<div class="grid three">
  {fig("dustbowl-3d.gif", "A landscape in 3D", "A landscape.", 480, 360)}
  {fig("conversation-3d.gif", "Meaning space in 3D", "Meaning space.", 480, 360)}
  {fig("multiplex-3d.gif", "Network floors in 3D", "Network floors.", 480, 360)}
</div>
<ul>
  <li><strong>The player bar:</strong> Compare two runs side by side, Keep this run, and Kept runs ({doc("docs/3d-player.md")}).</li>
  <li><strong>Info tab extras:</strong> an image titled <code>video:&lt;path&gt;</code> plays a video, and a contents block becomes a margin table of contents.</li>
</ul>
<p>Guides: {doc("docs/view3d-network.md", "network floors")}, {doc("docs/view3d-points.md", "meaning space")}, {doc("docs/view-hover.md", "hover cards")}, {doc("docs/widget-wrap.md", "wrapping monitors")}, {doc("docs/3d-player.md", "the 3D player")}, {doc("docs/feature-labels.md", "names on the map")} and {doc("docs/view-overlays.md", "view overlays")}.</p>

<h2 id="landscapes">Landscapes, networks and place models</h2>
<p><strong>Shape terrain and water, work with multilayer networks, and build place models that also run in NetLogo 7.0.4.</strong></p>
<ul>
  <li><strong><code>landscape</code> primitives</strong> on the native engine, specified as data in {doc("landscape/primitives.toml", folder=False)}: 55 primitive tables, 29 of them Rust functions in the landscape crate and 26 the native engine's own code for the settings and the world a model's folder holds. A test fails if the file and the crate's table disagree.</li>
  <li><strong><code>multiplex</code> primitives</strong> on the native engine, specified in {doc("multiplex/primitives.toml")} (39 primitive tables). {doc("docs/multilayer-networks.md", "Working with multilayer networks")} builds a small layered network, reads it, breaks it, and says where the extension stops.</li>
  <li><strong><code>logos landscape export</code></strong> writes a landscape model's world as ASCII grids, GeoJSON (with <code>.prj</code>) and <code>world.json</code>, for QGIS and other tools.</li>
  <li><strong>Place models:</strong> a new place model starts with a group of agents. A data page adds elevation and rain, with a rain monitor and plot; as the model runs, rain follows the series' years.</li>
  <li><strong>Plain NetLogo underneath:</strong> place models read elevation and rain with plain NetLogo, so they run in NetLogo 7.0.4 and on the native engine.</li>
  <li><strong>Find places by name</strong> from a bundled Natural Earth list that works offline, with city dots, names, and wheel zoom anchored under the pointer.</li>
</ul>
{fig("find-place.gif", "Typing Lisbon into the place search; the map jumps from North America to Lisbon and draws a box around it, over a street map with the coast and the Tagus", "Finding a place by name. The place list is bundled with the app, so nothing typed leaves the computer; the street map behind it is the one the app installs on first use.", 480, 635)}
<pre><code>logos landscape export MODEL OUT_DIR --steps 100 --vars a,b,c --seed 42</code></pre>

<h2 id="citations">Data dictionaries and citations</h2>
<p><strong>Document where your model's data came from, and make the model easy to cite.</strong></p>
<ul>
  <li>Each data file a model ships has a <code>.dictionary.toml</code> beside it recording source, columns, units and SHA-256.</li>
  <li>Naming and acknowledgement rules for models that use sensitive data are kept in the project's own records.</li>
  <li>Import references from BibTeX, RIS and CSL-JSON into the Info tab's References block.</li>
  <li>Cite comments in the code become reference buttons, with warnings for missing and uncited keys.</li>
  <li>Export the model's own citation from the Info tab's "How to cite" line ({doc("docs/citations.md", "guide")}).</li>
</ul>
{table(["Format", "Import", "Export"], [
  ["BibTeX", "yes", "yes"], ["RIS", "yes", "yes"], ["CSL-JSON", "yes", "--"], ["CITATION.cff", "--", "yes"],
])}

<h2 id="export">Export to NetLogo and to one web page</h2>
<p><strong>Hand someone a <code>.nlogox</code>, or a single HTML file that runs your model in their browser.</strong></p>
<ul>
  <li><code>logos export MODEL OUT.nlogox</code> writes a <code>.nlogox</code> for NetLogo 7.0.4. It reports what it translated, carried or disabled before it writes anything; add <code>--dry-run</code> to see the report and write nothing. <code>logos import</code> restores the Logos features from an exported file.</li>
  <li><kbd>File</kbd> &gt; <kbd>Export as web page&hellip;</kbd> writes one page that runs offline: interface, Info, code, plots, output and walkthroughs. The page carries the model's data files.</li>
  <li><kbd>File</kbd> &gt; <kbd>Export series as web page&hellip;</kbd> puts several models in one page.</li>
  <li>Runs in Safari 16.4, Chrome 80, Firefox 113 or later.</li>
</ul>
<p><a href="preview/">Try an exported model in your browser</a>: Wolf Sheep Predation as one exported page, running live.</p>
<pre><code>logos export-page "Wolf Sheep Predation.nlogox" --out wolf-sheep.html --title "Wolf Sheep Predation"</code></pre>
<p><strong>What can't run in an exported page:</strong> HubNet, BehaviorSpace, file primitives, <code>user-*</code> primitives, very deep recursion, and the extensions <code>gis</code>, <code>fetch</code>, <code>arduino</code>, <code>gogo</code>, <code>py</code>, <code>sr</code>, <code>vid</code>, <code>sound</code>, <code>llm</code> and <code>ls</code>. When a model's data files are not carried, the export warns and the page shows a banner. Guide: {doc("docs/web-page-export.md")}.</p>

<h2 id="notebooks">Notebooks and the Files pane</h2>
<p><strong>Analysis next to the model, in the same window.</strong></p>
<ul>
  <li>A model's notebooks are standard <strong>Jupyter notebooks</strong> (<code>.ipynb</code> files) kept with the model, so any Jupyter tool can open them too.</li>
  <li>A <strong>Notebooks</strong> tab sits beside Interface, Info, Code, Flowchart and 3D whenever the model's folder (or a folder two levels down, <code>analysis/</code> being the usual place) holds at least one <code>.ipynb</code> file. It lists each notebook with its name, first line, folder, size and last change.</li>
  <li>Open a notebook in its own tab to edit it and run it with a Python kernel. The kernel is the Python on your computer, with <code>jupyter_client</code> and <code>ipykernel</code> installed.</li>
  <li><kbd>File</kbd> &gt; <kbd>New notebook</kbd> makes an empty Python notebook beside the open model, in <code>analysis/</code> when the model has that folder.</li>
  <li>Write inline and display math in Markdown cells; it is typeset as in the Info tab.</li>
  <li>The <strong>Files</strong> pane shows the model's folder as a read-only tree, with text, image and video views, even for a folder that isn't a project.</li>
</ul>
{fig("notebook.png", "A notebook in Logos, dark scheme: a first-level heading, two smaller ones, a code cell, a plot of 40 running means closing in on 42, and printed results", "A notebook in Logos, run in place. The data are made up: every number comes from a seeded random generator, and the notebook says so. Guide: " + doc("docs/notebooks-tab.md") + ".", 1100, 764)}

<h2 id="teaching">Teaching and guided tours</h2>
<p class="tag"><span class="badge">Experimental</span></p>
<p><strong>Students spend their time on the model, not on copying numbers.</strong></p>
<ul>
  <li><strong>One-factor sweeps:</strong> vary one slider with repetitions; get a summary table (mean, standard deviation, minimum, maximum) and a chart of each run with the mean.</li>
  <li><strong>Instructor presets:</strong> mark the settings students shouldn't change. A student can unlock a setting after a warning, and the results say so at the top.</li>
  <li><strong>Assignment packages:</strong> an instructor makes a <code>.lga</code>, a student returns a <code>.lgs</code>. A worked example on Wolf Sheep Predation is in {doc("examples/classroom", "examples/classroom", folder=True)}.</li>
  <li><strong>Guided tours</strong> walk through the real app step by step. Eight come with Logos, from "Run your first model" to "Decision rules and tournaments" (<a href="get-started.html#tours">the list</a>).</li>
  <li><strong>Learn ABM</strong> is a course for students: seven units, each a built-in walkthrough whose last chapter is its assignment. They are working previews and still in development ({doc("docs/learn-abm.md")}).</li>
</ul>
<div class="grid">
  {fig("classroom-sweep.png", "A one-factor sweep: summary table and a chart of each run with the mean", "A one-factor sweep.", 1313, 753)}
  {fig("classroom-preset.png", "An instructor preset with locked settings", "A preset.", 1100, 384)}
  {fig("classroom-assignment.png", "A classroom assignment package open in Logos", "An assignment.", 900, 583)}
  {fig("walkthrough-step.png", "A guided tour step pointing at part of the app", "A guided tour step.", 1100, 688)}
</div>
{details("How locked settings work", "<p>In an experiment made from a preset, a locked setting is grayed out with the reason. Clicking it asks first (\"Locked by the assignment\"); <strong>Enable anyway</strong> unlocks it and records when. From then on, the report, a notebook exported from the results and the results folder's <code>assignment.json</code> each list every unlocked setting and every value that differs from the assignment, beside the assignment's value. A setting changed outside the app without being unlocked stops <strong>Run</strong>, which names it, so a change can't go unrecorded. Locks that block outright are not available. Guide: " + doc("docs/classroom.md") + ".</p>")}

<h2 id="llm">Language-model calls, recorded and replayed</h2>
<p><strong>For generative agent-based modeling (GABM): record each language-model reply once, then replay the run with no network and no key.</strong></p>
<p>In GABM, agents decide by asking a language model, so a run is slow, costs money, and won't repeat by itself. Logos records the calls, replays them, and packs them for sharing and reproducibility, so a study built on language-model agents can be checked and repeated by other researchers.</p>
<ul>
  <li><code>logos run EXPERIMENT --record-llm</code> records the calls an experiment makes.</li>
  <li><code>--llm-cache</code> answers repeated requests; <code>--budget-tokens N</code> caps token use.</li>
  <li><code>logos run --replay DIR</code> reruns from the recording.</li>
  <li><code>logos replies export</code> and <code>logos replies import</code> move a study as one <code>logos-replies</code> file (a zip with a manifest, JSON lines and RO-Crate).</li>
  <li>Agents can ask for a reply or for embeddings (which texts are nearest in meaning), through NetLogo's <code>llm:</code> extension on the native engine or a Python bridge that also runs in NetLogo 7.0.4 ({doc("docs/llm-embeddings.md", "embeddings")}).</li>
</ul>
{table(["Step", "Command"], [
  ["Record", "<code>logos run EXPERIMENT --record-llm --budget-tokens N</code>"],
  ["Replay", "<code>logos run --replay DIR</code>"],
  ["Share", "<code>logos replies export</code>"],
  ["Bring in", "<code>logos replies import</code>"],
])}
<p>Tested end to end against a real hosted provider: games recorded with <code>logos run --record-llm</code> and packed with <code>logos replies export</code> were replayed with <code>logos replies import --unpack --replay</code>, with the network pointed at a dead port and no key, and gave the recorded results. Format: {doc("docs/replies-format.md")}.</p>
{details("Limitations", "<ul><li><strong>Native engine only.</strong> NetLogo's own <code>llm:</code> extension was not part of the end-to-end test.</li><li><strong>Repeatability:</strong> if a later build changes the order in which agents are visited, the recording no longer matches. Replay then stops with an error (\"Logos replay stopped: &hellip;\") instead of giving inconsistent results.</li></ul>")}

<h2 id="looks">Looks and widget colors</h2>
<p><strong>Classic or Modern, light or dark, or colors of your own.</strong></p>
<ul>
  <li><strong>Two looks</strong>, Classic and Modern, each with any theme.</li>
  <li><strong>Five built-in themes:</strong> Light, Dark, Classic blue, High contrast light and High contrast dark. Or follow Windows' light or dark mode.</li>
  <li><strong>Your own themes:</strong> start from a built-in theme and change any color. The editor says whether every text and control color meets the WCAG 2.2 AA contrast guideline; you can save either way. A theme exports as a file someone else can import.</li>
  <li><strong>Widget colors:</strong> sliders, switches, choosers and input boxes can each be given a color of their own, so every wolf setting can be violet and every sheep setting orange. Logos stores each color as a comment line that NetLogo ignores ({doc("docs/widget-colors.md")}).</li>
  <li><strong>Interface background:</strong> a model can keep its own background color, chosen on its Interface tab.</li>
</ul>
<div class="grid">
  {fig("look-classic-dark.png", "Logos in the Classic look, dark", "Classic, dark.", 1000, 672)}
  {fig("look-classic-light.png", "Logos in the Classic look, light", "Classic, light.", 1000, 672)}
  {fig("look-modern-dark.png", "Logos in the Modern look, dark", "Modern, dark.", 1000, 672)}
  {fig("look-modern-light.png", "Logos in the Modern look, light", "Modern, light.", 1000, 672)}
</div>
<div class="grid">
  {fig("style-picker.png", "The style picker", "The style picker, in Settings &gt; Appearance.", 633, 189)}
  {fig("widget-colors.png", "The Dust Bowl model's Interface in a dark scheme, with its sliders, switches, choosers and input boxes in blue, brown, orange, teal and lime groups", "Widget colors in the Dust Bowl model: each group of settings has its own color.", 1296, 1069)}
</div>

<h2 id="gpu">GPU diffusion</h2>
<p class="tag"><span class="badge">Experimental</span> Off by default.</p>
<ul>
  <li><code>diffuse</code> and <code>diffuse4</code> can run on your graphics card when the setting <strong>Diffuse on the graphics card</strong> is on.</li>
  <li>It is meant for worlds above about 10,000 patches. The Microsoft software renderer is refused.</li>
  <li>Checked against the CPU on 12 graphics cards: on every one, the graphics card gave the CPU's exact numbers.</li>
  <li>GPU speed has not been measured on this build.</li>
</ul>
{details("The 12 graphics cards tested", table(["Card", "Where"], [
  ["A100-SXM4-80GB", "Research cluster"], ["A30", "Research cluster"], ["H100 80GB", "Research cluster"],
  ["L40S", "Research cluster"], ["GTX 1080 Ti", "Research cluster"], ["RTX 2080 Ti", "Research cluster"],
  ["V100 16GB", "Research cluster"], ["A100-PCIE-40GB", "Research cluster"], ["A40", "Research cluster"],
  ["RTX A6000", "Research cluster"], ["Intel Iris Xe", "PC"], ["RTX 3050 Ti", "PC"],
]) + "<p>The ten cluster cards are NVIDIA; the cluster cards were also checked on five models' conformance snapshots (" + doc("docs/gpu-diffusion.md", "details") + ").</p><p><strong>OpenGL on Linux was not tested.</strong> The OpenGL adapter could not be opened on the cluster nodes, so the Linux results are from Vulkan.</p>")}

<h2 id="also">Also in the box</h2>
<p><strong>Run experiments, turn code into a flowchart and back, review assistant edits, drive Logos from your own scripts, or follow a run from your phone.</strong></p>
<ul>
  <li><strong>Experiments:</strong> BehaviorSpace experiments with their results.</li>
  <li><strong>Flowchart:</strong> generate a flowchart from a model's code, or turn a flowchart into code with <strong>Build code</strong>: breeds, variables, procedures, decisions, <code>setup</code> and <code>go</code>, with anything the chart doesn't say marked "TODO (fill in)". It is one edit, so Undo takes it back. The chart is redrawn from the code each time it opens, so the two stay tied.</li>
  <li><strong>Local API, Python client and MCP server:</strong> drive Logos from your own scripts, notebooks and AI tools, through a local API, a Python client and a Model Context Protocol (MCP) server.</li>
  <li><strong>Assistant:</strong> it proposes edits to the model, and you approve or reject each one.</li>
  <li><strong>Mobile companion:</strong> follow a run from a phone.</li>
</ul>
<div class="grid">
  {fig("flowchart.gif", "The Flowchart of Wolf Sheep Predation while the model runs", "The Flowchart.", 940, 560)}
  {fig("assistant-edit.png", "An assistant's proposed code change, with Approve and Reject buttons", "An assistant edit.", 380, 842)}
  {fig("companion.png", "The mobile companion following a run on a phone", "The mobile companion.", 409, 735)}
</div>
{details("Language models, publishing and ODD", "<p>The Windows installer and a build from source have the same features; there is no checkbox for these. (The installer's components page offers only the <code>logos</code> command, ticked, and adding it to the <code>PATH</code>, unticked.) Nothing is sent to a language-model server until a model calls <code>llm:</code> and you approve that server.</p><ul><li>Publishing a model for CoMSES (<code>logos publish</code>), and pushing that package to a new private GitHub repository with your own <code>gh</code> login.</li><li>NetLogo's <code>llm:</code> extension on the native engine; without it, such a model runs on NetLogo only.</li><li>ODD (Overview, Design concepts, and Details) model documentation as structured data in the app.</li></ul><p>Recording language-model calls from the native engine, and the call log in the app, are in every build. Map backgrounds are opt-in downloads, checked against fixed SHA-256 values. More: " + doc("docs/installer.md") + ".</p>")}

<h2 id="languages">Languages</h2>
<p>The app is also available in Spanish, Simplified Chinese, Arabic, Hindi, Brazilian Portuguese, Russian, German, Swahili and Korean, and so are the Learn ABM units. These are machine drafts that no native speaker has reviewed yet, and the language picker says so. If you read one of these languages, <a href="faq.html#translations">corrections are very welcome</a>.</p>

<h2 id="cli">The command line</h2>
<p><strong>Run experiments, record runs, compare engines and export models from the command line.</strong></p>
{table(["Command", "What it does", "Example"], [
  ["<code>logos run</code>", "Runs an experiment; records or replays language-model calls", "<code>logos run EXPERIMENT --record-llm</code>"],
  ["<code>logos check</code>", "Checks a model; prints the engine label", "<code>logos check MODEL</code>"],
  ["<code>logos record</code>", "Records a run to GIF or MP4", "<code>logos record MODEL out.mp4 --seed 42</code>"],
  ["<code>logos export</code>", "Exports to a NetLogo <code>.nlogox</code>", "<code>logos export MODEL OUT.nlogox</code>"],
  ["<code>logos import</code>", "Restores the Logos features of a model exported to NetLogo", "<code>logos import MODEL.nlogox</code>"],
  ["<code>logos export-page</code>", "One offline web page", "<code>logos export-page MODEL --out PAGE.html --series</code>"],
  ["<code>logos compare-engines</code>", "Same seeds on both engines, Kolmogorov-Smirnov test at 1%", "<code>logos compare-engines MODEL EXPERIMENT</code>"],
  ["<code>logos convert</code>", "Converts a NetLogo 6 <code>.nlogo</code> model to <code>.nlogox</code>", "<code>logos convert FILE.nlogo</code>"],
  ["<code>logos landscape</code>", "Exports a landscape world", "<code>logos landscape export MODEL OUT_DIR --steps 100</code>"],
  ["<code>logos replies</code>", "Exports or imports recorded replies", "<code>logos replies export</code>"],
  ["<code>logos project init</code>", "Proposes <code>logos.toml</code> for a model's folder and writes it after you confirm", "<code>logos project init</code>"],
  ["<code>logos serve</code>", "Serves the local API", "<code>logos serve</code>"],
  ["<code>logos mcp</code>", "Runs the MCP server", "<code>logos mcp</code>"],
  ["<code>logos lsp</code>", "Runs the language server for editors on standard input and output", "<code>logos lsp</code>"],
  ["<code>logos secrets</code>", "Keeps API keys and other values outside project files, in the operating system's credential store", "<code>logos secrets</code>"],
])}
{pager(("index.html", "Home"), ("equality.html", "Equality"))}
"""
page("features.html", "Features", features,
     "What Logos adds around a NetLogo model: recording, machine code, 3D, export, notebooks, teaching and more.")

# ---------------------------------------------------------------- Equality
equality = f"""
<h1>Equality, measured</h1>
{RULE}
<p class="lede">Same seed, same numbers and the same error messages as NetLogo 7.0.4, bit for bit. Pictures are compared pixel by pixel and match, apart from a known drawing quirk of only a few pixels in 15 models.</p>
<p>Each check is all or nothing: a model counts as identical only when every compared value matches. The sweep compares the whole world (turtles, patches, links, globals, ticks, plots, output, drawing and the random number generator's state) after setup and after every step.</p>

{fig("platform-proof.png", "Side by side: the Fire model finished in the Logos interface and in NetLogo 7.0.4, with identical burned-tree patterns and 15.9 percent burned.", "Fire from the NetLogo Models Library, seed 42: the same run in Logos and NetLogo 7.0.4 ends at tick 210 with the same 5,682 burned trees and identical patches. At tick 80 the views differ in 1,756 of 252,004 pixels (0.7%) -- Logos draws the embers at the burning front darker, the known drawing quirk.", 1366, 776)}

<h2 id="library">The checks</h2>
{table(["Check", "Compared with", "Models", "Identical", "Not repeatable", "Different"], [
  ["Conformance suite", "Recorded NetLogo 7.0.4 snapshots", "24", "<strong>24</strong>", "--", "<strong>0</strong>"],
  ["Library: whole world and drawing, up to 100 steps", "NetLogo 7.0.4 itself", "575", "<strong>485</strong> (500 with identical numbers; 15 with a known drawing quirk of only a few pixels)", "1", "<strong>2</strong> (plot rows of two hardware-extension models); 72 cannot be compared"],
  ["Library: closures", "Logos tree-walking engine", "575", "<strong>575</strong>", "0", "<strong>0</strong>"],
  ["Library: machine code", "Logos tree-walking engine", "575", "<strong>575</strong>", "0", "<strong>0</strong>"],
  ["Library: machine code compiled at once", "Logos tree-walking engine", "575", "<strong>575</strong>", "0", "<strong>0</strong>"],
  ["Library: shipped configuration", "Logos tree-walking engine", "575", "<strong>575</strong>", "0", "<strong>0</strong>"],
  ["Library, recorder on (models that take a step)", "Same run, recorder off", "522", "<strong>522</strong>", "--", "<strong>0</strong>"],
], num=(2, 3, 4, 5))}
<p class="small">Library rows measured 2026-12-01, on a research computing cluster running Linux, with NetLogo 7.0.4 jars identical to the build machine's. NetLogo row: setup and up to 100 steps at <code>random-seed 42</code> ({doc("docs/equality-sweep.md")}). Logos rows: the whole world after setup and after every step. With the recorder on, 14,374 frames were captured across the 522 models. Conformance: {doc("docs/conformance-report.md")}, 2026-10-26.</p>

<h2 id="three-questions">Three different questions</h2>
<ol>
  <li><strong>Conformance:</strong> does the native engine match snapshots recorded from NetLogo 7.0.4 itself? (24 models)</li>
  <li><strong>Side by side:</strong> run NetLogo 7.0.4 and Logos at the same seed, with the drawing compared pixel by pixel. Does every number and pixel match?</li>
  <li><strong>Fast paths:</strong> does every fast path in Logos (closures, machine code, the shipped configuration, recording) give exactly the world of Logos's own tree-walking engine?</li>
</ol>

<h2 id="exceptions">Known exceptions</h2>
<ul>
  <li><strong>Cannot be compared (72 models):</strong> HubNet models that wait for clients (about 38), models that run on the clock (about 14), models NetLogo fails to run or that ask the user (about 8), and 12 the native engine could not run on the cluster (the <code>sr</code> and <code>py</code> models, which need R and Python, and the Arduino example). They count neither as identical nor as different.</li>
  <li><strong>Not repeatable (1 model):</strong> Matrix Example doesn't end the same way twice on NetLogo itself.</li>
  <li><strong>The drawing quirk (15 models):</strong> identical numbers, drawings a few pixels apart. At most 0.56% of a drawing's pixels differ (Ticket Sales), and 0.1% or less in 12 of the 15. The other 485 compared models match every pixel at every step. Per model: {doc("docs/equality-sweep.md")}.</li>
  <li><strong>Checked by the maintainer before each release:</strong> tree, closures and machine code are compared on every 10th library model, and the whole library is compared as well. These runs are not on public CI, so their logs are not public.</li>
  <li><strong>Web page engine:</strong> the WebAssembly engine is checked for the same numbers on a sample, by the maintainer before each release.</li>
  <li><strong>Recording:</strong> a check confirms that recording changes no world.</li>
  <li><strong>Error texts and orders</strong> match NetLogo for agents asked to run code that isn't theirs, <code>of</code> with the wrong agent kind, <code>die</code> run by a patch and <code>in-radius</code> order on wrapping worlds.</li>
  <li><strong>Drawing:</strong> pen lines, stamps, blends, <code>gis:draw</code> and turtle-shape strokes are drawn as NetLogo 7.0.4 draws them with Java2D, tested against NetLogo-recorded data.</li>
</ul>

<h2 id="seeds">Random seeds</h2>
<p><strong>Each run can be replicated.</strong></p>
<p>Logos sets a new seed each time a <code>setup</code> button is pressed, so any run can be replicated: the seed is shown on <strong>Keep this run</strong> and in the run library as the start number. To fix one yourself:</p>
<ul>
  <li>put <code>random-seed 42</code> (any number) in <code>setup</code>; it runs after Logos's own seed, so it wins;</li>
  <li>or type <code>random-seed 42 setup</code> in the Command Center;</li>
  <li>or, on the command line, add <code>--seed 42</code>, as in <code>logos record MODEL OUT.gif --seed 42</code>.</li>
</ul>
<p>Classroom sweeps already give each run its own seed (1, 2, 3, &hellip;), and experiment designs and calibrations have a <strong>Random seed</strong> field.</p>
<p><span class="badge planned">Planned</span> A control in the run strip that lets you set a seed for each model before <code>setup</code>. It isn't in this release.</p>

<h2 id="your-model">Test equality on your own model</h2>
<p><strong>Compare engines runs your model on both engines and tells you whether they agree.</strong></p>
<ul>
  <li>It runs both engines at the same seeds: 5 by default in the app, 20 with <code>logos compare-engines</code>, and at least 5.</li>
  <li>It compares each reporter's distribution across the seeds with a two-sample <a href="https://en.wikipedia.org/wiki/Kolmogorov%E2%80%93Smirnov_test">Kolmogorov-Smirnov test</a> at 1% significance.</li>
</ul>
<pre><code>logos compare-engines MODEL EXPERIMENT</code></pre>
{fig("compare-engines.png", "The Compare engines screen on the Dust Bowl model: five seeds on each engine, the message that the engines agree, and a table with every reporter's result", "Compare engines on the Dust Bowl model, 5 seeds: every reporter had the same value in every run on both engines. When the runs are identical bit for bit, the Kolmogorov-Smirnov columns show a dash because no test was needed.", 1500, 926)}
{pager(("features.html", "Features"), ("speed.html", "Speed"))}
"""
page("equality.html", "Equality", equality,
     "How Logos is checked against NetLogo 7.0.4: conformance, side-by-side library runs, fast-path checks, seeds and a test for your own model.")

# ---------------------------------------------------------------- Speed
SPEED = [
    ("Geometron Top-Down", "51.23", "1.59", "0.03", "-49.64", "long"),
    ("Pendulum", "0.13", "0.02", "0.13", "-0.12", "short"),
    ("DLA Alternate Linear", "0.27", "0.06", "0.23", "-0.20", "short"),
    ("Reactor Top Down", "6.40", "2.01", "0.31", "-4.39", "long"),
    ("Model Interactions Example", "5.48", "2.01", "0.37", "-3.47", "long"),
    ("Habitat Preference Behavior", "0.95", "0.39", "0.41", "-0.56", "medium"),
    ("Bug Hunt Environmental Changes", "1.29", "0.58", "0.45", "-0.71", "medium"),
    ("DLA Simple Extension 3", "0.33", "0.16", "0.48", "-0.17", "short"),
    ("Urban Suite - Positive Feedback", "1.66", "0.86", "0.51", "-0.81", "medium"),
    ("Volume Temperature", "1.37", "0.72", "0.53", "-0.65", "medium"),
    ("Urban Suite - Tijuana Bordertowns", "3.57", "2.00", "0.56", "-1.58", "long"),
    ("Random Basic", "0.45", "0.26", "0.58", "-0.19", "short"),
    ("Red Queen", "2.28", "1.40", "0.61", "-0.88", "long"),
    ("El Farol Extension 1", "3.13", "2.02", "0.64", "-1.11", "long"),
    ("Molecular Dynamics Lennard-Jones", "2.98", "2.00", "0.67", "-0.98", "long"),
    ("State Machine Example", "1.19", "0.83", "0.69", "-0.36", "medium"),
    ("Ants Simple", "2.72", "2.00", "0.74", "-0.72", "long"),
    ("Slime Mold Network", "2.54", "2.00", "0.79", "-0.53", "long"),
    ("Connected Chemistry Reversible Reaction", "2.26", "2.00", "0.88", "-0.27", "long"),
    ("Intersecting Lines Example", "0.30", "0.51", "1.71", "+0.21", "short"),
]
def speed_row(r):
    name, nl, lg, ratio, diff, run = r
    over = float(ratio) > 1.25
    badge = '<span class="over">over 1.25</span>' if over else '<span class="ok">1.25 or less</span>'
    return [name, nl, lg, f"<strong>{ratio}</strong> {badge}", diff, run]

speed = f"""
<h1>Your Experiments, Faster</h1>
<p class="lede">457 library models timed on both engines: Logos finished sooner on 409 and within 5% of the time on 28. Machine code was on for these runs.</p>

<ul class="facts" aria-label="Speed at a glance">
  <li>409 faster</li>
  <li>28 within 5%</li>
  <li>20 slower</li>
  <li>Median ratio 0.57</li>
</ul>

<p>The ratio is Logos run time divided by NetLogo 7.0.4 run time, for the same steps of the same model on the same node. <strong>Below 1.00 means Logos finished sooner.</strong> The median ratio is 0.57.</p>
<p>The 20 models below are evenly spaced through the ranking by ratio, fastest and slowest included, among the 285 models whose numbers matched NetLogo's in the <a href="equality.html#library">equality sweep</a>, that ran at least 0.1 seconds on NetLogo, and whose two run times differ by at least 0.1 seconds. Models whose times differ by less are left out: a difference that small isn't something anyone would feel, so it doesn't say how fast Logos is.</p>

<h2 id="models">20 representative models</h2>
{table(["Model", "NetLogo (s)", "Logos (s)", "Ratio", "Logos - NetLogo (s)", "Run"], [speed_row(r) for r in SPEED], num=(1, 2, 3, 4), cls=' class="speed"')}
<p class="small">Measured 2026-12-09 and 2026-12-10, with machine code on, on exclusive research-cluster nodes (AMD EPYC 7713), one model at a time on each engine. Each model's go button was pressed as many times as Logos managed in 2 seconds (at most 10,000), the same number on both engines; each time is the median of 3 timed runs after an untimed one. Run length by NetLogo time: short under 0.5 s, medium under 2 s, long from 2 s. The library's other 118 models are not compared: 22 HubNet activities that wait for clients, 40 with no go button, 15 that stopped on an error or the time limit, and 41 that NetLogo did not time.</p>

<h2 id="target">The target</h2>
<p><strong>The target is a ratio of 1.25 or less for every model.</strong> In this run, 7 of the 457 were over it. In 4 of them, the whole timed run -- up to 10,000 steps -- ends within 0.1 second of NetLogo's, and in under 0.16 seconds on either engine: too small to notice, since 0.1 second is about the limit below which a response feels instant (<a href="https://www.nngroup.com/articles/response-times-3-important-limits/">Nielsen 1993</a>). The other 3 take 0.21 to 0.49 seconds longer on Logos.</p>

<h2 id="notes">What affects speed</h2>
<ul>
  <li>Procedures that run often compile to machine code once a body has run 32 times; short runs spend relatively more of their time before that happens.</li>
  <li>Native BehaviorSpace runs can spread across threads (<code>parallel = exact</code> or <code>fast</code>).</li>
  <li>GPU diffusion is experimental and its speed has not been measured, so no speed is claimed for it.</li>
  <li>Speed work never changes results: every fast path is checked against the tree-walking engine (<a href="equality.html#library">Equality</a>).</li>
</ul>
{pager(("equality.html", "Equality"), ("get-started.html", "Get started"))}
"""
page("speed.html", "Speed", speed,
     "Logos against NetLogo 7.0.4 on 457 library models: faster on 409, within 5% on 28, slower on 20; median ratio 0.57.")

# ---------------------------------------------------------------- Get started
TOURS = [
    ("first-model", "Run your first model"), ("first-sweep", "Your first sweep"),
    ("experiments-in-depth", "Experiments in depth"), ("native-engine", "The native engine and NetLogo"),
    ("teach-assignment", "Teach with an assignment"), ("ai-in-logos", "AI in Logos"),
    ("assignment-tolerances", "Building an assignment, with tolerances"), ("paradigms-tournament", "Decision rules and tournaments"),
]
gs = f"""
<h1>Get started in 5 minutes</h1>
<p class="lede">Install, open, run, record.</p>

<h2 id="install">1. Install</h2>
<p><strong>Windows:</strong> run <a href="{DL_WIN}"><code>Logos_{V}_x64-setup.exe</code></a>. Its SHA-256 is <code class="hash">{SHA}</code>. The installer is not signed, so Windows SmartScreen warns the first time: choose <strong>More info</strong>, then <strong>Run anyway</strong>.</p>
<p><strong>Linux (Ubuntu 26.04 and newer) and macOS (Apple silicon, experimental):</strong> see <a href="platforms.html#platforms">Platforms and limits</a>. All files are on the <a href="{RELEASES}">releases page</a>.</p>

<h2 id="open">2. Open a model</h2>
<p>Start Logos and choose <strong>Browse the Models Library&hellip;</strong> on the Welcome page, or open your own <code>.nlogox</code> with <strong>File &gt; Open model&hellip;</strong> (<kbd>Ctrl</kbd>+<kbd>O</kbd>). The status bar shows the model's engine label: <strong>Verified</strong>, <strong>Supported</strong> or <strong>NetLogo only</strong> (<a href="platforms.html#coverage">what the labels mean</a>).</p>
<div class="note"><p><strong>No NetLogo?</strong> Models the native engine runs don't need it. To add NetLogo 7.0.4, the <strong>Get NetLogo 7.0.4</strong> button (shown only while NetLogo isn't found) downloads NetLogo's own installer over https after a click, checks its pinned length and SHA-256, and leaves running it to a second click. Nothing downloads at startup, and NetLogo is not bundled.</p></div>
<p>Have a NetLogo 6 <code>.nlogo</code> model? <code>logos convert FILE.nlogo</code> converts it to <code>.nlogox</code>.</p>

<h2 id="run">3. Run it</h2>
<p>Press <code>setup</code>, then <code>go</code>, as in NetLogo.</p>
{fig("run.gif", "Wolf Sheep Predation running: sheep, wolves and grass in the view", "Wolf Sheep Predation running.", 680, 385)}

<h2 id="record">4. Record it</h2>
<p>In the app, press the run strip's Record button, or choose <strong>Record the run&hellip;</strong> (<kbd>F7</kbd>) from the Run menu. From the command line:</p>
<pre><code>logos record "Wolf Sheep Predation.nlogox" wolf-sheep.gif --steps 200 --seed 42
logos record "Wolf Sheep Predation.nlogox" wolf-sheep.mp4 --steps 200 --seed 42</code></pre>
<p>Then try one of the eight guided tours on the Welcome page.</p>
<div class="grid">
  {fig("welcome-dark.png", "The Welcome page in the dark look, with recent models and guided tours", "The Welcome page, dark.", 1100, 688)}
  {fig("welcome.png", "The Welcome page in the light look", "The Welcome page, light.", 1100, 688)}
</div>

<h2 id="first-steps">First steps: from an example to a model of your own</h2>
<ol>
  <li><strong>Open an example.</strong> <strong>File &gt; Models Library&hellip;</strong>, or <strong>Browse the Models Library&hellip;</strong> on the Welcome page.</li>
  <li><strong>Run it.</strong> Press <code>setup</code>, then <code>go</code>.</li>
  <li><strong>Make your own copy.</strong> <strong>File &gt; Save Model As&hellip;</strong> (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd>) into a folder of yours. A model opened from NetLogo's own library stays where NetLogo installed it, and Logos says to save a copy before you edit.</li>
  <li><strong>Save and reopen.</strong> <strong>File &gt; Save</strong> (<kbd>Ctrl</kbd>+<kbd>S</kbd>); next time, <strong>File &gt; Open Recent</strong>.</li>
  <li><strong>Keep going.</strong> The guided tours on the Welcome page walk through the app on the real interface. Students get the {doc("docs/learn-abm.md", "Learn ABM")} units (Student role: on the Welcome page, or <strong>Help &gt; Learn ABM</strong>).</li>
</ol>
<p>This site describes the tool. It does not teach modeling; the tours and Learn ABM do that.</p>

<h2 id="tours">The eight guided tours</h2>
<p>A tour opens the real tabs and panels, lights up the control each step is about, and lets you do the step for real; it works with AI off. Start one from the Welcome page or <strong>Help &gt; Walkthroughs</strong>. A tour you leave waits where you left it, and the last card can save a completion record for an instructor. Guide: {doc("docs/walkthroughs.md")}.</p>
{table(["Tour file", "Topic"], [[f"<code>{f}</code>", t] for f, t in TOURS])}

<h2 id="library-models">The Models Library</h2>
<p><strong>File &gt; Models Library&hellip;</strong>, or <strong>Browse the Models Library&hellip;</strong> on the Welcome page, opens a dialog with the library as a tree, a search box, and the chosen model's picture and description. It has two top folders.</p>
<h3>Logos models</h3>
<p>The models that come with Logos, always there. Opening one opens your own copy of its folder under Documents, so the shipped model stays as it is.</p>
{table(["Category", "Model", "What it is"], [
  ["Archaeology", doc("examples/corded-ware", "Corded Ware households and patrilines", True), "Three ways a patriline can narrow, run against the same archaeological record"],
  ["Environment and climate", doc("examples/dustbowl-real-place", "Dust Bowl on a real place: Morton County, Kansas", True), "Farm families, drought and wind erosion on twelve miles of real Kansas land, with the county's soils, elevation, weather and census"],
  ["Environment and climate", doc("examples/heatwave-fires", "Heatwave fires, 1941 and 2021", True), "Fire spread on real ground under two summers' weather"],
  ["Socioecological systems", doc("examples/irrigation-game", "Irrigation Game", True), "A replication of Janssen and Baggio (2017)"],
  ["Computer science", doc("examples/cap-theorem", "The CAP theorem", True), "What a network cut costs"],
  ["Computer science", doc("examples/paxos", "Paxos", True), "How a majority agrees"],
  ["Computer science", doc("examples/raft", "Raft", True), "How a leader is elected"],
  ["Teaching", doc("examples/learn-abm", "Learn ABM", True), "A course's first unit"],
  ["Teaching", doc("examples/classroom", "Wolf Sheep Predation (classroom)", True), "A worked classroom assignment"],
])}
<p>The folder also has categories for Memetics, Economics, Ecology and Networks. Each model's folder has the model, a license, an Info tab with its sources, and, beside every data file, a dictionary that says where the file came from and under what terms.</p>
<p>Licenses differ by model, and each folder's <code>LICENSE.md</code> says which; {doc("THIRD-PARTY-NOTICES.md")} lists them. Some models use data about land and people. Their Info tabs say where the data came from and how to credit it, and each data file's dictionary records its source.</p>
<h3>NetLogo Models Library</h3>
<p>Read from your NetLogo 7.0.4 install, with nothing copied. Without NetLogo, a note in its place says how to install it or point Logos at an install.</p>

<h2 id="source">Build from source</h2>
<p>Needs Rust (stable, 1.97 or later), Node.js 22 or later and, for the NetLogo engine, a JDK 17 or later. On Windows, Rust also needs Visual Studio Build Tools 2022 with the "Desktop development with C++" workload. To use NetLogo, build the bridge first (<code>cd bridge</code>, then <code>.\\gradlew.bat jar</code>, with NetLogo 7.0.4 installed); the native engine alone does not need it.</p>
<p>Linux and macOS builds, tests, and how to contribute: {doc("CONTRIBUTING.md")}. Where things are: {doc("docs/repo-layout.md")}.</p>
<pre><code>git clone {GH}.git
cd Logos

cd app
npm ci
npm run build
cd ..

cargo run -p logos-app --release
cargo build -p logos-cli --release</code></pre>
{pager(("speed.html", "Speed"), ("platforms.html", "Platforms and limits"))}
"""
page("get-started.html", "Get started", gs, "Install Logos, open a NetLogo model, run it and record it.")

# ---------------------------------------------------------------- Platforms and limits
plat = f"""
<h1>Platforms and known limits</h1>
<p class="lede">Windows is supported. Linux has a prebuilt download for Ubuntu 26.04 and newer. macOS has an experimental, unsigned disk image.</p>

<h2 id="platforms">Platforms</h2>
{table(["Platform", "Status", "How to get it"], [
  ["Windows (x86-64)", "<strong>Supported</strong>", f"The installer from the <a href=\"{RELEASES}\">releases page</a>; built and tested by <code>ci.yml</code> on <code>windows-latest</code> on every push and pull request."],
  ["Linux (x86-64)", "Prebuilt download", f"<code>logos-{V}-linux-x86_64.tar.gz</code> from the <a href=\"{RELEASES}\">releases page</a>, for <strong>Ubuntu 26.04 and newer</strong> (it is built against that system's C library). It needs <code>libwebkit2gtk-4.1-0</code> and <code>libgtk-3-0</code>. Unpack it and run <code>./install.sh</code> (no administrator rights; <code>./install.sh --uninstall</code> removes it). Checked on Ubuntu 26.04: install, the <code>logos</code> command, a model run, launch under a virtual display, uninstall. The library equality sweep runs on Linux. <strong>Other distributions: build from source</strong> ({doc('CONTRIBUTING.md')})."],
  ["macOS (Apple silicon)", "Experimental", f"<code>Logos_{V}_aarch64.dmg</code> from the <a href=\"{RELEASES}\">releases page</a>. It is <strong>unsigned and not notarized</strong>, so macOS blocks it the first time: open System Settings, Privacy &amp; Security, and click \"Open Anyway\" (or run <code>xattr -dr com.apple.quarantine /Applications/Logos.app</code>). Built and checked by an automated Apple-silicon runner only; nobody has tried it on a Mac yet. Intel Macs: {doc('CONTRIBUTING.md#macos', 'build it yourself')}."],
  ["Browser", "Exported web pages", "Safari 16.4, Chrome 80, Firefox 113 or later"],
])}
{details("What has and has not been checked on macOS", '''<ul>
  <li><strong>Checked (by a GitHub-hosted Apple-silicon runner):</strong> the app and the <code>logos</code> command build; the disk image mounts and holds the bridge jar, the models and the licenses; the ad-hoc signature verifies; the app's libraries are all system ones; <code>logos --version</code> runs from the image.</li>
  <li><strong>Not checked:</strong> that a person has opened the app on a Mac, double-clicked a <code>.lga</code> file, or seen a model drawn.</li>
  <li><strong>Not checked:</strong> no comparison with NetLogo has been run on a Mac.</li>
  <li><strong>Not checked:</strong> machine code on Apple silicon. The code generator is in the source, and it is off by default on macOS until it has been checked on a Mac.</li>
  <li><strong>Not measured:</strong> speed on a Mac.</li>
  <li><strong>Not built:</strong> Intel Macs.</li>
</ul>''')}

<h2 id="coverage">Native-engine coverage and fallback</h2>
<p><strong>Logos labels each model by whether its native engine can run it. Anything that engine can't run falls back to NetLogo 7.0.4.</strong></p>
<ul>
  <li><strong>Verified:</strong> a conformance model, unchanged since its run was recorded from NetLogo 7.0.4.</li>
  <li><strong>Supported:</strong> the native engine has every primitive and extension the model uses.</li>
  <li><strong>NetLogo only:</strong> the model needs something the native engine lacks, so it runs on NetLogo 7.0.4.</li>
  <li>The label shows in the status bar, on the Project page, and from <code>logos check</code>.</li>
  <li>If a run reaches something the native engine lacks, Logos says so and offers to reopen the model on NetLogo 7.0.4.</li>
  <li>Test your own model with Compare engines in the app or <code>logos compare-engines</code> before you publish (<a href="equality.html#your-model">how</a>).</li>
</ul>
{table(["Models Library, native engine", "2026-10-30 (PC)", "2026-12-01 (cluster)"], [
  ["Models in NetLogo 7.0.4's Models Library", "575", "575"],
  ["Run", "515", "516"],
  ["Run setup only (no go button)", "44", "40"],
  ["Error", "10", "14 (11 are the cluster's missing R and numpy)"],
  ["Time limit", "5", "5"],
  ["Unsupported", "1", "0"],
], num=(1, 2))}
<p class="small">Coverage means a model ran without an error within 60 seconds (setup plus up to 100 steps at seed 42). It does not say the numbers equal NetLogo's; <a href="equality.html">Equality</a> covers that. Labels: Verified 23, Supported 552, NetLogo only 0. Per model: {doc("docs/native-coverage.md")}.</p>

<h2 id="limits">Known limits</h2>
<div class="note"><p><strong>This preview makes no stability promise:</strong> features, file formats and protocols may change between versions.</p></div>
<ul>
  <li><strong>Platforms:</strong> Windows is the supported release. Linux has a download for Ubuntu 26.04 and newer and otherwise builds from source; the Mac disk image is experimental and unsigned.</li>
  <li><strong>NetLogo 7.0.4</strong> is needed for the NetLogo engine and for any model the native engine can't run. Logos finds it, or downloads its installer on a click.</li>
  <li><strong>The installers are not signed</strong>, so SmartScreen warns on first run on Windows, and macOS blocks the disk image until you click "Open Anyway".</li>
  <li><strong>Speed:</strong> 20 of the 457 library models timed took more than 5% longer than on NetLogo (<a href="speed.html">speed</a>).</li>
  <li><strong>Library coverage:</strong> 14 models error (11 of them only because the test cluster had no R or numpy), 5 hit the time limit, and none is unsupported on the native engine.</li>
  <li><strong><code>py</code> and <code>sr</code> need Python 3.12 and R installed.</strong> They run your own Python and R; Logos bundles neither. The notebook kernel also uses your Python and needs <code>jupyter_client</code> and <code>ipykernel</code> (without them a notebook still runs, in a simpler loop).</li>
  <li><strong>Equality:</strong> in the library run, 485 of 575 models are identical in every number and every drawing pixel, 15 more have identical numbers and a known drawing quirk of only a few pixels, 72 cannot be compared, 2 differ in plot rows (two hardware-extension models), and 1 is not repeatable on NetLogo itself (<a href="equality.html">Equality</a>).</li>
  <li><strong>GPU diffusion</strong> is experimental and off by default; its speed is not measured, and OpenGL on Linux was not tested (<a href="features.html#gpu">GPU diffusion</a>).</li>
  <li><strong>Recording to MP4</strong> uses Windows' own encoder, so it needs Windows. Recordings made on NetLogo leave out view overlays.</li>
  <li><strong>Web pages</strong> can't run HubNet, BehaviorSpace, file primitives, <code>user-*</code> or several extensions (<a href="features.html#export">the list</a>).</li>
  <li><strong>Language-model recordings</strong> replay the recorded answers, on the native engine, on the build that made them (<a href="features.html#llm">details</a>).</li>
  <li><strong>Keyboard:</strong> <kbd>Tab</kbd> walks every region in page order (menu bar, sidebar, tabs, toolbar, Interface widgets, bottom panel). There are no keys yet to jump from region to region.</li>
  <li><strong>No seed control on the run strip</strong> yet; fix a seed with <code>random-seed</code> (<a href="equality.html#seeds">how</a>).</li>
</ul>
{pager(("get-started.html", "Get started"), ("faq.html", "FAQ"))}
"""
page("platforms.html", "Platforms and limits", plat, "Supported platforms, native-engine coverage and known limits of Logos Preview v0.1.0.")

# ---------------------------------------------------------------- FAQ
def qa(q, a, id_):
    return f'<h2 id="{id_}">{q}</h2>\n<p>{a}</p>'
faq = f"""
<h1>FAQ</h1>
{qa("Will my model still open in NetLogo?", "Yes. Logos hints are comment lines NetLogo 7.0.4 ignores, and <code>logos export</code> writes a <code>.nlogox</code> for NetLogo.", "netlogo")}
{qa("Do I need NetLogo or Java?", "Not for models the native engine runs. For the rest, Logos runs NetLogo 7.0.4 through its bridge, and the Get NetLogo 7.0.4 button fetches its installer on a click.", "java")}
{qa("How do I know whether the native engine runs my model?", "Look at the engine label in the status bar, on the Project page or from <code>logos check</code>: Verified, Supported or NetLogo only. Before you publish results, run Compare engines in the app or <code>logos compare-engines</code>.", "label")}
{qa("Does machine code or recording change my results?", "No difference was found. In the 2026-12-01 sweep, 575 of 575 library models matched Logos's tree-walking engine in every tested mode, and 522 of 522 models that take a step matched with recording on. See <a href=\"equality.html#library\">Equality</a>.", "results")}
{qa("Is Logos faster than NetLogo?", "Usually. In the 2026-12-10 run, Logos finished sooner on 409 of 457 library models, within 5% of the time on 28, and later on 20; the median ratio was 0.57. See <a href=\"speed.html\">Speed</a>.", "faster")}
{qa("Can I set the random seed?", "Yes. Put <code>random-seed 42</code> in <code>setup</code>, type <code>random-seed 42 setup</code> in the Command Center, or add <code>--seed 42</code> on the command line. A control in the run strip is planned. See <a href=\"equality.html#seeds\">Random seeds</a>.", "seed")}
{qa("Why does Windows warn when I run the installer?", "The installer is not signed, so SmartScreen warns the first time you run it. Choose <strong>More info</strong>, then <strong>Run anyway</strong>.", "smartscreen")}
{qa("Does it run on Linux or macOS?", "Linux has a prebuilt download for Ubuntu 26.04 and newer; other distributions build from source. macOS has an experimental, unsigned disk image for Apple silicon that nobody has tried on a Mac yet. Windows is the supported platform. See <a href=\"platforms.html\">Platforms and limits</a>.", "platforms")}
{qa("Can I use Logos commercially?", "Leave out the models in <code>corpus/</code>: their license (CC BY-NC-SA 3.0) forbids commercial use, and nothing in Logos's programs reads them (only the conformance tests do). If the GPL doesn't suit your use, also leave out <code>bridge/</code> and use the native engine, which doesn't need it. See <a href=\"documents.html#license\">License</a>.", "commercial")}
{qa("Is Logos part of NetLogo?", "No. Logos is not affiliated with the NetLogo project or Northwestern University. The native engine is an independent reimplementation written for behavioral parity with NetLogo 7.0.4; its rules follow NetLogo's documentation and the behavior NetLogo 7.0.4 shows.", "affiliation")}
{qa("Where do I report a problem?", f"On the repository's <a href=\"{ISSUES}\">issue tracker</a>. Say what you did, what you expected and what happened, and attach the model if you can share it. Don't attach files that contain keys or other secrets.", "report")}
{qa("Can I help with translations?", f"Yes. The app's other languages (Spanish, Simplified Chinese, Arabic, Hindi, Brazilian Portuguese, Russian, German, Swahili and Korean) and the Learn ABM units in them are machine drafts that no native speaker has reviewed yet. If you read one of these languages, open a <a href=\"{GH}/pulls\">pull request</a> with the fixed text (how the catalogs work is in {doc('docs/i18n.md')} and {doc('CONTRIBUTING.md')}), or, if you would rather not edit files, list the wrong strings in an <a href=\"{ISSUES}\">issue</a>.", "translations")}
{pager(("platforms.html", "Platforms and limits"), ("documents.html", "Documents"))}
"""
page("faq.html", "FAQ", faq, "Common questions about Logos.")

# ---------------------------------------------------------------- Documents
docs_rows = [
    ("Every document, by topic", "docs/README.md"), ("Getting started", "docs/getting-started.md"),
    ("Tours", "docs/walkthroughs.md"), ("Classroom", "docs/classroom.md"),
    ("Recording a run", "docs/record-run.md"), ("Web page export", "docs/web-page-export.md"),
    ("Citations", "docs/citations.md"), ("Notebooks tab", "docs/notebooks-tab.md"),
    ("Hover cards", "docs/view-hover.md"), ("Network floors", "docs/view3d-network.md"),
    ("Meaning space", "docs/view3d-points.md"), ("3D player", "docs/3d-player.md"),
    ("Wrapping monitors", "docs/widget-wrap.md"), ("Names on the map", "docs/feature-labels.md"),
    ("View overlays", "docs/view-overlays.md"), ("Widget colors", "docs/widget-colors.md"),
    ("The .nlogox widgets", "docs/nlogox-widgets.md"), ("The Flowchart file (.flow.json)", "docs/flow-file.md"),
    ("Writing a flowchart as text", "docs/flowchart-text.md"), ("Working with multilayer networks", "docs/multilayer-networks.md"),
    ("Equality sweep", "docs/equality-sweep.md"), ("Conformance", "docs/conformance-report.md"),
    ("Native coverage", "docs/native-coverage.md"), ("GPU diffusion", "docs/gpu-diffusion.md"),
    ("Reply file format", "docs/replies-format.md"), ("Embeddings", "docs/llm-embeddings.md"),
    ("The Windows installer", "docs/installer.md"), ("Translations", "docs/i18n.md"),
    ("Learn ABM (working previews; still in development)", "docs/learn-abm.md"),
    ("Where things are in the repository", "docs/repo-layout.md"),
    ("Building and contributing", "CONTRIBUTING.md"), ("Third-party notices", "THIRD-PARTY-NOTICES.md"),
]
readme_rows = [
    ("Why Logos", "why-logos"), ("Get started in 5 minutes", "get-started-in-5-minutes"),
    ("NetLogo and Logos side by side", "netlogo-and-logos-side-by-side"),
    ("Equality, measured", "equality-measured"), ("Random seeds", "random-seeds"),
    ("Test equality on your own model", "test-equality-on-your-own-model"),
    ("Your Experiments, Faster", "your-experiments-faster"),
    ("Native-engine coverage and fallback", "native-engine-coverage-and-fallback"),
    ("The run recorder", "the-run-recorder"), ("The command line", "the-command-line"),
    ("Platforms", "platforms"), ("Known limits", "known-limits"),
    ("Build from source", "build-from-source"), ("FAQ", "faq"), ("Reporting problems", "reporting-problems"),
    ("License", "license"),
]
documents = f"""
<h1>Documents</h1>
<p class="lede">The README and the guides in the repository's <code>docs/</code> folder, all on <a href="{GH}">GitHub</a>.</p>

<h2 id="readme">README sections</h2>
{table(["Section", "Link"], [[f'<a href="{GH}#{a}">{t}</a>', f"<code>README.md#{a}</code>"] for t, a in readme_rows])}

<h2 id="guides">Guides and references</h2>
{table(["Topic", "Document"], [[doc(p, t), f"<code>{p}</code>"] for t, p in docs_rows])}

<h2 id="license">License</h2>
{table(["Part", "License"], [
  ["The Rust code (the native engine, the app, the command line and the other crates), the protocol, the Python client and the documentation", "MIT or Apache-2.0, at your option: " + doc("LICENSE-MIT") + ", " + doc("LICENSE-APACHE")],
  ["The JVM bridge in <code>bridge/</code>, which runs inside NetLogo's process", "GPL-3.0-or-later (" + doc("bridge/LICENSE") + ")"],
  ["The models in <code>corpus/</code> (Uri Wilensky's Models Library files and AA4-Combined)", "CC BY-NC-SA 3.0, in each model's folder (" + doc("corpus/README.md") + ")"],
  ["Dependencies", "Their own licenses: " + doc("THIRD-PARTY-NOTICES.md")],
  ["The platform icons in <code>docs/media/icons/</code>", "Apple and Linux: Simple Icons, CC0 1.0. Windows: Font Awesome Free 6.7.2, <a href=\"https://creativecommons.org/licenses/by/4.0/\">CC BY 4.0</a> (" + doc("THIRD-PARTY-NOTICES.md#platform-icons", "notice") + ")"],
])}
<p><strong>If you use Logos commercially</strong>, leave out the models in <code>corpus/</code>: their license forbids commercial use, and nothing in Logos's programs reads them (only the conformance tests do). If the GPL doesn't suit your use, also leave out <code>bridge/</code> and use the native engine, which doesn't need it. The native engine is an independent reimplementation written for behavioral parity with NetLogo 7.0.4; its rules follow NetLogo's documentation and the behavior NetLogo 7.0.4 shows.</p>
<p>NetLogo is copyright Uri Wilensky and is distributed under the GNU General Public License. Logos is not affiliated with the NetLogo project or Northwestern University.</p>
{pager(("faq.html", "FAQ"), None)}
"""
page("documents.html", "Documents", documents, "Links to the Logos README sections, guides and license.")

if __name__ == "__main__":
    pass

copy_assets()
print("wrote", len(NAV), "pages and", len(IMAGES) + len(LOGOS) + len(ICONS), "assets to", OUT)
