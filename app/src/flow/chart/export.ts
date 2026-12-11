import { useRef, useState } from "preact/hooks";
import { errorText } from "../../ipc";
import { settings, showToast } from "../../state";
import { diagramSvg, exportDiagram, exportPdf } from "../export";
import { showChart } from "../charts";
import { type S10 } from "./context";

/** Exporting the chart as SVG, PNG or PDF. */
export function useFlowExport(c: Pick<S10,
  "view" | "setMenu" | "selected" | "selEdge" | "select" | "host" | "svgRef" | "contentRef" | "legendRef" | "hasConcepts" |
  "switchedChart" | "m">) {
  const { view, setMenu, selected, selEdge, select, host, svgRef, contentRef, legendRef, hasConcepts, switchedChart, m } = c;
  // What an export includes, remembered.
  const exportOpts = { setup: true, legend: true, notes: true, ...(settings.value.flowchartExport as Partial<Record<"setup" | "legend" | "notes", boolean>> | undefined) };
  /** The chart shown as SVG text, with what the export includes. */
  const chartSvg = (): string | null => {
    const svg = svgRef.current, content = contentRef.current;
    if (!svg || !content) return null;
    const background = getComputedStyle(host.current ?? document.body).backgroundColor || "white";
    return diagramSvg(svg, content, background, exportOpts.legend ? legendRef.current : null, {
      drop: [...(exportOpts.notes ? [] : [".fc-ck-note"]), ...(exportOpts.setup ? [] : [".fc-setupbox", ".fc-chartsetup"])],
      keep: exportOpts.setup ? [".fc-chartsetup"] : [],
    });
  };
  const frames = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  const doExport = async (kind: "svg" | "png") => {
    setMenu(null);
    if (!m) return;
    // A concept chart is exported without the selection, as it would be printed.
    if (hasConcepts && (selected || selEdge)) { select(null); await frames(); }
    try {
      const text = chartSvg();
      if (!text) return;
      // A model with several charts names the chart in the file's name.
      const base = m.name.replace(/\.nlogox?$/i, "") + (view && view.charts.length > 1 ? ` ${view.chart.name}` : "");
      if (await exportDiagram(kind, text, base)) showToast(`Saved the flowchart as ${kind.toUpperCase()}.`);
    } catch (e) {
      showToast(`Can't export the flowchart: ${errorText(e)}`);
    }
  };
  // The charts a PDF has, a page each: the one shown unless others are ticked in Export.
  const [pdfCharts, setPdfCharts] = useState<string[] | null>(null);
  const viewNow = useRef(view);
  viewNow.current = view;
  const doPdf = async () => {
    setMenu(null);
    if (!m || !view) return;
    const all = view.charts.map((c) => c.name);
    const names = all.filter((n) => (pdfCharts ?? [view.chart.name]).includes(n));
    if (!names.length) return;
    const start = view.chart.name;
    const texts: string[] = [];
    try {
      if (selected || selEdge) { select(null); await frames(); }
      // Each chart is drawn in turn to take it as the export takes the chart shown, then the
      // one that was shown comes back.
      for (const name of names) {
        if (viewNow.current?.chart.name !== name) {
          showChart(m.id, m.path, name);
          switchedChart();
          for (let i = 0; i < 200 && viewNow.current?.chart.name !== name; i++) await new Promise((r) => setTimeout(r, 25));
          await frames();
        }
        const t = chartSvg();
        if (t) texts.push(t);
      }
    } finally {
      if (viewNow.current?.chart.name !== start) { showChart(m.id, m.path, start); switchedChart(); }
    }
    const model = m.name.replace(/\.nlogox?$/i, "");
    const base = names.length > 1 ? `${model} flowcharts` : `${model}${all.length > 1 ? ` ${names[0]}` : ""} flowchart`;
    try {
      if (await exportPdf(texts, base, names.length > 1 ? `${model} flowcharts` : `${model} flowchart`)) {
        showToast(`Saved ${texts.length === 1 ? "the flowchart" : `${texts.length} flowcharts`} as PDF.`);
      }
    } catch (e) {
      showToast(`Can't export the flowchart: ${errorText(e)}`);
    }
  };
  return { exportOpts, doExport, pdfCharts, setPdfCharts, doPdf };
}
