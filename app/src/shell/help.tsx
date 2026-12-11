// Help: a short user guide for researchers who may be new to
// BehaviorSpace, Python and Jupyter, the keyboard shortcuts, and About.

import { signal } from "@preact/signals";
import { useEffect, useRef } from "preact/hooks";
import type { ComponentChildren } from "preact";
import { reachableCommands } from "../commands";
import { Icon, LogosMark } from "../icons";
import { shortcutGroups } from "../settings/shortcuts";
import { appInfo, engine, showToast } from "../state";
import { $t } from "../i18n";

export type HelpPage = "guide" | "shortcuts" | "about";
export const helpPage = signal<HelpPage | null>(null);

const PAGES: { id: HelpPage; label: string }[] = [
  { id: "guide", label: "User guide" },
  { id: "shortcuts", label: "Keyboard shortcuts" },
  { id: "about", label: "About Logos" },
];

export function HelpDialog() {
  const page = helpPage.value;
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => { ref.current?.querySelector<HTMLElement>(".help-body")?.focus(); }, [page]);
  if (!page) return null;
  const close = () => { helpPage.value = null; };
  return (
    <div class="overlay" onClick={close} onKeyDown={(e) => { if (e.key === "Escape") close(); }}>
      <div class="settings help" role="dialog" aria-modal="true" aria-labelledby="help-h" ref={ref} onClick={(e) => e.stopPropagation()}>
        <header>
          <h2 id="help-h">Help</h2>
          <button class="icon-btn" aria-label="Close help" title="Close (Esc)" onClick={close}><Icon name="close" /></button>
        </header>
        <div class="help-split">
          <nav class="help-nav" aria-label="Help pages">
            {PAGES.map((p) => (
              <button aria-current={page === p.id ? "page" : undefined} onClick={() => { helpPage.value = p.id; }}>{p.label}</button>
            ))}
          </nav>
          <div class="help-body" tabIndex={-1}>
            {page === "guide" && <Guide />}
            {page === "shortcuts" && <Shortcuts />}
            {page === "about" && <About />}
          </div>
        </div>
      </div>
    </div>
  );
}

function Section({ id, title, children }: { id: string; title: string; children: ComponentChildren }) {
  return <section id={id} aria-labelledby={`${id}-h`}><h3 id={`${id}-h`}>{title}</h3>{children}</section>;
}

const GUIDE: { id: string; title: string; key?: "help.files.title" }[] = [
  { id: "g-window", title: "The window" },
  { id: "g-run", title: "Run a model" },
  { id: "g-experiment", title: "Run an experiment" },
  { id: "g-notebook", title: "Open the results in a notebook" },
  { id: "g-analysis", title: "Read an analysis" },
  { id: "g-comfort", title: "Text size, panels and the model file" },
  { id: "g-tours", title: "Walkthroughs and roles" },
  { id: "g-files", title: "The model's files", key: "help.files.title" },
];

function Guide() {
  const go = (id: string) => document.getElementById(id)?.scrollIntoView({ block: "start" });
  return (
    <div class="guide">
      <p class="lead">
        Logos opens NetLogo models, runs them, runs experiments over many settings, and helps you read the results.
        This guide takes you from opening a model to reading an analysis of its experiment.
      </p>
      <ol class="guide-toc">
        {GUIDE.map((s) => <li><button class="link-btn" onClick={() => go(s.id)}>{s.key ? $t(s.key) : s.title}</button></li>)}
      </ol>

      <p>New to Logos? <b>Help &gt; Walkthroughs &gt; Run your first model</b> shows you around the real window, one step at a time.</p>

      <Section id="g-window" title="The window">
        <ul>
          <li><b>The model</b> fills the middle, with four tabs: <b>Interface</b> (buttons, sliders, the view and plots), <b>Info</b> (the model's
            description), <b>Code</b> and <b>Flowchart</b>, and a <b>Notebooks</b> tab when the model has notebooks in its folder.</li>
          <li><b>The bar on the far left</b> opens a side panel: the model's outline, its files, search, <b>Experiments</b> and <b>Results</b>.
            Click the same icon again to close the panel.</li>
          <li><b>The bottom panel</b> holds the Command Center, where you type NetLogo commands, and the Problems, Output and Log tabs.
            Ctrl+J shows or hides it.</li>
          <li>Other things you open, such as an experiment, a run or a notebook, open as tabs beside the model.</li>
          <li>Every action is in the menus and in <b>All commands</b> (Ctrl+Shift+P), where you can type part of its name.</li>
        </ul>
      </Section>

      <Section id="g-run" title="Run a model">
        <p>Logos has two interfaces, chosen in setup or in <b>Settings › Appearance</b>, and Ctrl+Alt+L switches between them at any
          time. <b>Classic</b>: panels side by side, everything in view. <b>Modern</b>: one mode at a time, with floating tools: Explore
          (Alt+1), Build (Alt+2), Experiment (Alt+3) and Analyze (Alt+4), in a small row you can drag anywhere.</p>
        <p>With AI features on, Ctrl+K asks the assistant: in Modern (and in Classic when Settings › AI features says so) it opens a
          box over the window that glows while it answers and says what it is doing; an edit it wants to make shows there to approve
          (Ctrl+Enter) or reject. Ctrl+Alt+M switches the assistant's model; hold Ctrl+Alt and press M again to move through the list,
          then let go to choose. The box and its Ask button stay wherever you drag them.</p>
        <ol>
          <li>Open a model with <b>File &gt; Open model</b> (Ctrl+O), or pick one under Recent models when Logos starts or in <b>File &gt; Open Recent</b>. Ctrl+W closes the tab in front;
            <b>File &gt; Close model</b> (Ctrl+Shift+W) closes the model. Older .nlogo files are
            converted to a .nlogox copy; the original stays as it was.</li>
          <li>On the <b>Interface</b> tab, set the sliders, switches and choosers, then press the model's <b>setup</b> button, then <b>go</b>.
            A <b>go</b> button that keeps running is pressed again to stop it. F10 steps one tick and F6 pauses.</li>
          <li>The <b>Speed</b> slider slows the run down so you can watch it; it doesn't change the results.</li>
          <li>After you edit the code, choose <b>Model &gt; Apply code changes</b> (Ctrl+Shift+Enter) to use it. Until then, "Changes not applied"
            shows above the tabs. Errors are listed under Problems in the bottom panel.</li>
          <li><b>File &gt; Save</b> (Ctrl+S) writes the model. Logos also keeps a copy of unsaved work, and offers it back if Logos closes before
            you save.</li>
        </ol>
      </Section>

      <Section id="g-experiment" title="Run an experiment">
        <p>
          An <b>experiment</b> (NetLogo calls this tool <b>BehaviorSpace</b>) runs the model many times on its own: once for each combination of
          the settings you choose, and as many times as you ask for each combination, since a model with chance in it gives different results
          each time. At the end of every run, or at every tick, it records the numbers you ask for (its <b>metrics</b>).
        </p>
        <ol>
          <li>Open the <b>Experiments</b> panel from the bar on the left. It lists the experiments saved in the model; click one to open it.</li>
          <li>On the experiment's page, check the <b>variables</b> (the settings it varies and the values each takes), the number of
            <b> repetitions</b>, the <b>metrics</b> it records, and when a run stops (the time limit, or a stop condition). The Experiments panel
            shows beside each experiment how many runs that makes.</li>
          <li>Press <b>Run</b>. Unsaved changes to the model are saved first. A page for the run opens and shows its progress; several runs go at
            once, one per worker.</li>
          <li>When it's done, the run page's <b>Results</b> tab shows a quick chart. Every run's numbers are kept in a results folder next to the
            model, and the <b>Results</b> panel on the left lists past results, so you can come back to them later.</li>
        </ol>
      </Section>

      <Section id="g-notebook" title="Open the results in a notebook">
        <p>
          A <b>notebook</b> (a Jupyter notebook, an .ipynb file) is a page of small pieces of Python code, called <b>cells</b>, each with its
          result shown underneath: a table, a chart or a number. You don't need to write Python to use one that Logos makes.
        </p>
        <ol>
          <li>On the run page, press <b>Open in new notebook</b>. Logos saves it beside the model, named after the experiment, with cells that read the
            results and draw the analyses listed in the experiment's Analysis section, then opens the notebook.</li>
          <li>Press <b>Run all</b>. The first time, Python takes up to a minute to start. A cell that is running shows <b>[*]</b> beside it; when
            it finishes, the star becomes a number and its result appears below it.</li>
          <li>The first cell loads the results and can look long; you can leave it as it is.</li>
          <li>Press <b>Analysis</b> in the notebook's toolbar to add another analysis below the selected cell. Shift+Enter runs a single cell.</li>
          <li>The notebook is an ordinary file: you can open it later in Logos, or in Jupyter, and share it with the results folder.</li>
        </ol>
      </Section>

      <Section id="g-analysis" title="Read an analysis">
        <p>Each analysis says at the top what it is for. When you add one, the picker suggests analyses that suit the model, asks which metric
          and which setting to use, and shows the code it will add.</p>
        <ul>
          <li><b>Look at the axes first.</b> The bottom axis is usually time (ticks) or the setting the experiment varied; the side axis is the
            metric. Check the units and where the side axis starts.</li>
          <li><b>Lines and bands.</b> A line is often the average over the repetitions, and the shaded band around it shows how much the runs
            differ ("mean ± 1 sd" is the average plus or minus one standard deviation).</li>
          <li><b>Chance or a real difference?</b> When two settings' bands overlap a lot, the difference between them may be chance. More
            repetitions make the picture clearer.</li>
          <li><b>Check what went in.</b> Unless you choose otherwise, an analysis uses every run the experiment recorded. If a setting has only one value in the experiment,
            the analysis can't show its effect; the picker warns you when that happens.</li>
          <li>To change an analysis, press <b>Change</b> on its cell, pick other settings and run the cell again. The results themselves are not
            changed.</li>
        </ul>
      </Section>

      <Section id="g-comfort" title="Text size, panels and the model file">
        <ul>
          <li><b>Text size:</b> Ctrl and + makes everything larger, Ctrl and − smaller, and Ctrl and 0 goes back to 100%. The theme and the
            fonts are under <b>View &gt; Theme and text size</b>.</li>
          <li><b>Panels:</b> Logos remembers which panels you closed for each kind of document. Close the bottom panel while a notebook is in
            front and notebooks open without it; the model keeps its own.</li>
          <li><b>When the model file changes:</b> if another program (git, an editor, an assistant) changes the model file while it is open, a
            bar above the model says so. Nothing changes until you choose to reload it or keep the version you have.</li>
          <li><b>File &gt; Revert to saved</b> goes back to the model file as last saved, dropping changes you haven't saved.</li>
        </ul>
      </Section>

      <Section id="g-tours" title="Walkthroughs and roles">
        <ul>
          <li><b>Help &gt; Walkthroughs</b> lists guided tours. A tour opens the tabs and panels it talks about and points at the controls;
            you can do each step for real. <b>Leave</b> ends it at any step; Esc pauses it, and <b>Go on</b> resumes. F8 moves the keyboard to the walkthrough card, and Tab then reaches its buttons.</li>
          <li>Anyone can write a walkthrough: a short text file (*.lgw). <b>Help &gt; Walkthroughs &gt; Open a walkthrough file</b> adds one, and an
            assignment can carry one for its students, offered when they first open it.</li>
          <li>The first-launch setup asks whether you are a <b>student</b>, an <b>instructor</b> or a <b>researcher</b>, as many as apply, and Logos
            shows what those roles use. Tools for other roles are in <b>Tools &gt; More tools</b> and in All commands (Ctrl+Shift+P). This tidies the
            menus and locks nothing away. Settings &gt; Roles and walkthroughs changes it.</li>
        </ul>
      </Section>

      <Section id="g-files" title={$t("help.files.title")}>
        <ul>
          <li>{$t("help.files.widgets")}</li>
          <li>{$t("help.files.flow")}</li>
          <li>{$t("help.files.text")}</li>
        </ul>
      </Section>
    </div>
  );
}

function Shortcuts() {
  return (
    <div class="guide">
      <p class="lead">Ctrl+Shift+P lists every command, with its shortcut, and finds one as you type its name.</p>
      {shortcutGroups(reachableCommands()).map((g) => (
        <section aria-label={g.title}>
          <h3>{g.title}</h3>
          <table class="shortcut-table">
            <tbody>
              {g.rows.map((r) => (
                <tr><td>{r.action}</td><td>{r.keys.map((k, i) => <>{i > 0 && <span class="muted"> or </span>}<kbd>{k}</kbd></>)}</td></tr>
              ))}
            </tbody>
          </table>
        </section>
      ))}
    </div>
  );
}

function About() {
  const a = appInfo.value;
  const h = engine.value.hello;
  const rows: [string, string][] = [
    ["Logos", a?.version ?? "unknown"],
    ["NetLogo it works with", a?.netlogoVersion ?? "7.0.4"],
    ["Engine", h ? (h.netlogoVersion ? `NetLogo ${h.netlogoVersion}` : "Logos native engine") : engine.value.state],
    ...(h?.javaVersion ? [["Java", `${h.javaVersion} (${h.javaVendor})`] as [string, string]] : []),
    ...(h ? [["Bridge", h.bridgeVersion] as [string, string]] : []),
    ["Platform", a?.platform ?? ""],
    ["Settings folder", a?.dataDir ?? ""],
  ];
  const copy = () => {
    navigator.clipboard.writeText(rows.map(([k, v]) => `${k}: ${v}`).join("\n"))
      .then(() => showToast("Copied"), () => showToast("Can't copy"));
  };
  return (
    <div class="guide">
      <p class="lead with-mark"><LogosMark size={44} /><span>Logos: NetLogo models, from teaching exercises to research studies.</span></p>
      <dl class="kv">{rows.map(([k, v]) => <><dt>{k}</dt><dd class={k === "Settings folder" ? "mono" : undefined}>{v}</dd></>)}</dl>
      <div class="actions" style="margin-top: 12px">
        <button class="btn" onClick={copy}>Copy these details</button>
      </div>
      <p class="muted">When you report a problem, these details help.</p>
    </div>
  );
}
