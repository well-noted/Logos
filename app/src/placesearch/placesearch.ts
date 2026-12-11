// Finding a place by name for the map step of New model from a place. The list is bundled (places.txt, Natural Earth
// populated places, public domain), so nothing typed ever leaves the computer. Matching ignores case, accents and
// punctuation, treats "St." and "Saint" alike, and puts the larger place first among equals.

import PLACES_TEXT from "./places.txt";
import { MAX_LAT, MIN_LAT, MAX_SPAN_DEG, type PlaceArea } from "../newplace/placelogic";

export interface Place { name: string; region: string; country: string; lat: number; lon: number; pop: number; key: string; words: string[]; all: string[] }

/** Lower case, no accents, punctuation as spaces; "st" and "ste" read as "saint" and "sainte". */
export function normalize(s: string): string {
  const t = s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/ß/g, "ss").replace(/æ/g, "ae").replace(/ø/g, "o").replace(/đ/g, "d").replace(/ł/g, "l");
  return t.replace(/[^a-z0-9]+/g, " ").trim().split(" ").filter(Boolean).map((w) => (w === "st" ? "saint" : w === "ste" ? "sainte" : w)).join(" ");
}

/** Reads the bundled text: three sections (#countries, #regions, #places), places as name|region|country|lat|lon|population. */
export function parsePlaces(text: string): Place[] {
  const countries: string[] = [], regions: string[] = [], out: Place[] = [];
  let at = "";
  const lines = text.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  for (const line of lines) {
    if (line[0] === "#") { at = line; continue; }
    if (at === "#countries") countries.push(line);
    else if (at === "#regions") regions.push(line);
    else {
      const f = line.split("|");
      const [name, r, c, lat, lon, pop] = [f[0]!, +f[1]!, +f[2]!, +f[3]!, +f[4]!, +f[5]!];
      const region = regions[r] ?? "", country = countries[c] ?? "";
      const key = normalize(name);
      out.push({ name, region, country, lat, lon, pop, key, words: key.split(" "), all: [...key.split(" "), ...normalize(region).split(" "), ...normalize(country).split(" ")] });
    }
  }
  return out;
}

let cache: Place[] | null = null;
/** The bundled list, parsed on first use. */
export function allPlaces(): Place[] { return (cache ??= parsePlaces(PLACES_TEXT)); }

/** The places that match what was typed, best first: exact name, then names that start with it, then names with each
 *  typed word at the start of one of their words, then places whose region or country completes it ("paris texas").
 *  Within a group the larger place comes first. */
export function searchPlaces(query: string, limit = 8, places: Place[] = allPlaces()): Place[] {
  const q = normalize(query);
  if (!q) return [];
  const toks = q.split(" ");
  const scored: { p: Place; tier: number }[] = [];
  for (const p of places) {
    let tier = -1;
    if (p.key === q) tier = 0;
    else if (p.key.startsWith(q)) tier = 1;
    else if (toks.every((t) => p.words.some((w) => w.startsWith(t)))) tier = 2;
    else if (toks.every((t) => p.all.some((w) => w.startsWith(t))) && toks.some((t) => p.words.some((w) => w.startsWith(t)))) tier = 3;
    if (tier >= 0) scored.push({ p, tier });
  }
  scored.sort((a, b) => a.tier - b.tier || b.p.pop - a.p.pop || a.p.name.localeCompare(b.p.name));
  return scored.slice(0, limit).map((s) => s.p);
}

/** "Paris, Île-de-France, France" (the region is left out when it repeats the name or is missing). */
export function placeLabel(p: Place): string {
  const parts = [p.name];
  if (p.region && normalize(p.region) !== p.key) parts.push(p.region);
  if (p.country) parts.push(p.country);
  return parts.join(", ");
}

/** Half the height of the box laid around a place, in degrees of latitude: big cities get a bigger box. */
export function halfHeightDeg(pop: number): number {
  return pop >= 5e6 ? 0.25 : pop >= 1e6 ? 0.15 : pop >= 2e5 ? 0.08 : pop >= 5e4 ? 0.05 : 0.03;
}

/** The box around a place: roughly square on the ground, at most as wide as the map step allows, inside the limits. */
export function boxAround(p: { lat: number; lon: number; pop: number }): PlaceArea {
  const h = halfHeightDeg(p.pop);
  const cos = Math.max(0.05, Math.cos((p.lat * Math.PI) / 180));
  const w = Math.min(h / cos, MAX_SPAN_DEG / 2 - 0.01);
  const r2 = (n: number) => Math.round(n * 100) / 100;
  let south = p.lat - h, north = p.lat + h;
  if (north > MAX_LAT) { north = MAX_LAT; south = Math.min(south, north - 2 * h); }
  if (south < MIN_LAT) { south = MIN_LAT; north = Math.max(north, south + 2 * h); }
  const west = Math.max(-180, p.lon - w), east = Math.min(180, p.lon + w);
  return { west: r2(west), south: r2(south), east: r2(east), north: r2(north) };
}
