// Side-effect imports of stylesheets, bundled by esbuild.
declare module "*.css";
// The logo's SVG files, as data URLs (build.mjs).
declare module "*.svg" { const url: string; export default url; }
// A built-in walkthrough's pictures (src/tours/media), as data URLs too.
declare module "*.png" { const url: string; export default url; }
declare module "*.jpg" { const url: string; export default url; }
// The built-in walkthroughs (src/tours/*.lgw), as their text (build.mjs).
declare module "*.lgw" { const text: string; export default text; }
declare module "*.txt" { const text: string; export default text; }

// A model bundled as text (a Learn ABM starter), by build.mjs.
declare module "*.nlogox" { const text: string; export default text; }
