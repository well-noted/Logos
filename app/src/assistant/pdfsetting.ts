// How PDFs are sent to the assistant's provider: the app-wide
// setting, the per-endpoint switch, and what the chip on an attached PDF shows. The rules match
// `crates/logos-app/src/assistant.rs` (`AssistantProvider::takes`, `load_attachments`); kept apart
// from the components so the tests can run them.

/** Native where the provider takes PDFs, always as text, or the chip on each PDF chooses. */
export type PdfMode = "native" | "text" | "ask";

export const PDF_MODES: { value: PdfMode; label: string }[] = [
  { value: "native", label: "Native where possible" },
  { value: "text", label: "Always as text" },
  { value: "ask", label: "Ask per PDF" },
];

/** The key in the app settings. */
export const PDF_SETTING_KEY = "assistantPdfs";

/** PDFs at most this large and this long go as themselves (`PDF_NATIVE_BYTES`, `PDF_NATIVE_PAGES`). */
export const PDF_NATIVE_BYTES = 20 * 1024 * 1024;
export const PDF_NATIVE_PAGES = 100;

/** What to tell the user about the choice: text is cheaper but can lose what a PDF shows. */
export const PDF_COST_NOTE =
  "A PDF sent as itself is read page by page, figures and layout included, and usually costs more: providers typically count each page as text and as a picture. As extracted text it costs less and makes a smaller request, but figures, images, tables laid out in columns and the layout are lost, and they may carry information the model then won't see.";

/** The setting as saved; anything missing or unknown is the default. */
export function pdfMode(v: unknown): PdfMode {
  return v === "text" || v === "ask" ? v : "native";
}

/** The parts of a provider entry in Settings the PDF rules read. */
export interface PdfProvider { kind?: string; endpoint?: string | null; takesPdfs?: boolean | null }

/** Whether an endpoint is OpenAI's own (an empty one is, as the provider's default). */
export function isOpenAiOwn(endpoint: string | null | undefined): boolean {
  const e = (endpoint ?? "").trim().replace(/\/+$/, "").replace(/\/v1$/i, "").toLowerCase();
  return e === "" || e === "https://api.openai.com";
}

/** Whether the provider takes PDFs as themselves: Anthropic does, OpenAI's own endpoint does, another
 * OpenAI-compatible endpoint only when its switch is on, Ollama never. */
export function takesPdfs(kind: string, p?: PdfProvider | null): boolean {
  if (kind === "anthropic") return true;
  if (kind === "openai") return isOpenAiOwn(p?.endpoint) || p?.takesPdfs === true;
  return false;
}

/** Whether the "This endpoint takes PDFs" switch applies: an OpenAI-compatible endpoint that is not
 * OpenAI's own. */
export function needsPdfSwitch(kind: string, endpoint: string | null | undefined): boolean {
  return kind === "openai" && !isOpenAiOwn(endpoint);
}

export interface PdfFile { bytes: number; pages?: number | null }

/** Why a PDF is over the limits for sending it as itself, or null. */
export function overNativeLimit(a: PdfFile): string | null {
  if (a.bytes > PDF_NATIVE_BYTES) return `it is over ${PDF_NATIVE_BYTES / 1024 / 1024} MB`;
  if ((a.pages ?? 0) > PDF_NATIVE_PAGES) return `it has over ${PDF_NATIVE_PAGES} pages`;
  return null;
}

/** What happens to a PDF in a message: `native`, `text` (with why), or `choose`, where the chip lets the
 * user pick native or text, native first. */
export type PdfRoute = { route: "native" } | { route: "choose" } | { route: "text"; why: string };

export function pdfRoute(mode: PdfMode, kind: string, p: PdfProvider | null | undefined, a: PdfFile): PdfRoute {
  if (!takesPdfs(kind, p)) {
    return {
      route: "text",
      why: kind === "ollama" ? "Ollama takes PDFs as text" : "this endpoint is not set to take PDFs (Settings, Providers and keys)",
    };
  }
  if (mode === "text") return { route: "text", why: "the PDF setting is Always as text" };
  const over = overNativeLimit(a);
  if (over) return { route: "text", why: over };
  return mode === "ask" ? { route: "choose" } : { route: "native" };
}

/** The ids to send as `pdfText`: the PDFs whose chip is set to text, where the chip lets the user choose. */
export function pdfTextIds(
  mode: PdfMode, kind: string, p: PdfProvider | null | undefined,
  files: (PdfFile & { id: string; kind: string })[], chosenText: ReadonlySet<string>,
): string[] {
  return files
    .filter((a) => a.kind === "pdf" && chosenText.has(a.id) && pdfRoute(mode, kind, p, a).route === "choose")
    .map((a) => a.id);
}
