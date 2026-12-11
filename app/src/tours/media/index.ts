// The pictures the built-in walkthroughs show (their `image:` lines), bundled into the app as data
// URLs (build.mjs), so a card shows them with no file access. A walkthrough in src/tours names one
// as `image: media/<file> | <alt text>`; add each file here under that same path. The tests check
// that every built-in `image:` is here, every file here is used, and each is under the size cap.
// Pictures only: .svg, .png or .jpg, each at most MAX_BUILT_IN_MEDIA_BYTES.
//
//   import runs from "./runs.svg";
//   export const TOUR_MEDIA: Record<string, string> = { "media/runs.svg": runs };

/** The largest picture a built-in walkthrough may carry: it is in the app's bundle. */
export const MAX_BUILT_IN_MEDIA_BYTES = 200 * 1024;

import aiApproval from "./ai-approval.png";
import aiMcpChange from "./ai-mcp-change.png";
import aiMcpConnect from "./ai-mcp-connect.png";

export const TOUR_MEDIA: Record<string, string> = {
  "media/ai-approval.png": aiApproval,
  "media/ai-mcp-change.png": aiMcpChange,
  "media/ai-mcp-connect.png": aiMcpConnect,
};
