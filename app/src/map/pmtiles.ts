// A small PMTiles (version 3) reader for the optional MapLibre map. Written for
// Logos so no package is needed (the `pmtiles` package would add `fflate`); it reads one archive on this
// computer through a `read(offset, length)` function (the host's `pmtiles_read` command), and gives tile
// bytes for MapLibre's custom protocol. Format: https://github.com/protomaps/PMTiles/blob/main/spec/v3/spec.md

export type Read = (offset: number, length: number) => Promise<Uint8Array>;

export const TILE_TYPES: Record<number, string> = { 1: "mvt", 2: "png", 3: "jpeg", 4: "webp", 5: "avif" };

export interface Header {
  rootOffset: number; rootLength: number;
  leafOffset: number; leafLength: number;
  dataOffset: number; dataLength: number;
  /** 1 none, 2 gzip. */
  internalCompression: number; tileCompression: number;
  tileType: number; minZoom: number; maxZoom: number;
  /** Degrees. */
  west: number; south: number; east: number; north: number;
}

const u64 = (v: DataView, at: number) => Number(v.getBigUint64(at, true));
const i32 = (v: DataView, at: number) => v.getInt32(at, true) / 1e7;

/** Reads the 127-byte header; throws for anything that is not a version 3 archive. */
export function parseHeader(bytes: Uint8Array): Header {
  if (bytes.length < 127) throw new Error("This file is too short to be a PMTiles archive.");
  if (new TextDecoder().decode(bytes.subarray(0, 7)) !== "PMTiles") throw new Error("This is not a PMTiles archive.");
  if (bytes[7] !== 3) throw new Error(`This PMTiles archive is version ${bytes[7]}; Logos reads version 3.`);
  const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return {
    rootOffset: u64(v, 8), rootLength: u64(v, 16), leafOffset: u64(v, 40), leafLength: u64(v, 48), dataOffset: u64(v, 56), dataLength: u64(v, 64),
    internalCompression: bytes[97], tileCompression: bytes[98], tileType: bytes[99], minZoom: bytes[100], maxZoom: bytes[101],
    west: i32(v, 102), south: i32(v, 106), east: i32(v, 110), north: i32(v, 114),
  };
}

/** The tile's place along the archive's Hilbert curve (zoom 0 is 0, then each zoom's tiles follow). */
export function tileId(z: number, x: number, y: number): number {
  if (z > 26 || x < 0 || y < 0 || x >= 2 ** z || y >= 2 ** z) throw new Error(`There is no tile ${z}/${x}/${y}.`);
  let acc = 0;
  for (let i = 0; i < z; i++) acc += 4 ** i;
  const n = 2 ** z;
  let rx = 0, ry = 0, d = 0, tx = x, ty = y;
  for (let s = n / 2; s > 0; s = Math.floor(s / 2)) {
    rx = (tx & s) > 0 ? 1 : 0;
    ry = (ty & s) > 0 ? 1 : 0;
    d += s * s * ((3 * rx) ^ ry);
    // Rotate the quadrant.
    if (ry === 0) {
      if (rx === 1) { tx = n - 1 - tx; ty = n - 1 - ty; }
      const t = tx; tx = ty; ty = t;
    }
  }
  return acc + d;
}

export interface Entry { tileId: number; offset: number; length: number; runLength: number }

/** Reads a directory's varints: the entries, ordered by tile id. A run length of 0 points to a leaf directory. */
export function parseDirectory(bytes: Uint8Array): Entry[] {
  let at = 0;
  const varint = (): number => {
    let out = 0, mul = 1;
    for (let i = 0; i < 10; i++) {
      if (at >= bytes.length) throw new Error("A directory ended in the middle of a number.");
      const b = bytes[at++];
      out += (b & 0x7f) * mul;
      if (!(b & 0x80)) return out;
      mul *= 128;
    }
    throw new Error("A directory holds a number that is too long.");
  };
  const n = varint();
  const entries: Entry[] = Array.from({ length: n }, () => ({ tileId: 0, offset: 0, length: 0, runLength: 0 }));
  let last = 0;
  for (const e of entries) { last += varint(); e.tileId = last; }
  for (const e of entries) e.runLength = varint();
  for (const e of entries) e.length = varint();
  for (let i = 0; i < n; i++) {
    const o = varint();
    entries[i].offset = o === 0 && i > 0 ? entries[i - 1].offset + entries[i - 1].length : o - 1;
  }
  return entries;
}

/** The entry that holds a tile id: an exact one, or the run that covers it, or the leaf directory it lies under. */
export function findEntry(entries: Entry[], id: number): Entry | null {
  let lo = 0, hi = entries.length - 1;
  while (lo <= hi) {
    const m = (lo + hi) >> 1, e = entries[m];
    if (id > e.tileId) lo = m + 1;
    else if (id < e.tileId) hi = m - 1;
    else return e;
  }
  const e = entries[hi];
  if (e && (e.runLength === 0 || id - e.tileId < e.runLength)) return e;
  return null;
}

async function gunzip(bytes: Uint8Array): Promise<Uint8Array> {
  const stream = new Blob([bytes as BlobPart]).stream().pipeThrough(new DecompressionStream("gzip"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

export class PMTiles {
  private dirs = new Map<number, Entry[]>();
  private constructor(private read: Read, readonly header: Header) {}

  static async open(read: Read): Promise<PMTiles> {
    return new PMTiles(read, parseHeader(await read(0, 127)));
  }

  private async plain(bytes: Uint8Array, compression: number): Promise<Uint8Array> {
    if (compression === 2) return gunzip(bytes);
    if (compression === 1 || compression === 0) return bytes;
    throw new Error("This PMTiles archive uses a compression Logos does not read (only none and gzip).");
  }

  private async directory(offset: number, length: number): Promise<Entry[]> {
    let d = this.dirs.get(offset);
    if (!d) {
      const raw = await this.read(offset, length);
      if (raw.length < length) throw new Error("This PMTiles archive ends in the middle of a directory (the file is cut short).");
      d = parseDirectory(await this.plain(raw, this.header.internalCompression));
      if (this.dirs.size > 64) this.dirs.clear();
      this.dirs.set(offset, d);
    }
    return d;
  }

  /** The bytes of a tile, decompressed, or null when the archive has none there. */
  async tile(z: number, x: number, y: number): Promise<Uint8Array | null> {
    if (z < this.header.minZoom || z > this.header.maxZoom) return null;
    const id = tileId(z, x, y);
    let offset = this.header.rootOffset, length = this.header.rootLength;
    for (let depth = 0; depth < 4; depth++) {
      const e = findEntry(await this.directory(offset, length), id);
      if (!e) return null;
      if (e.runLength > 0) {
        const raw = await this.read(this.header.dataOffset + e.offset, e.length);
        if (raw.length < e.length) throw new Error("This PMTiles archive ends in the middle of a tile (the file is cut short).");
        return this.plain(raw, this.header.tileCompression);
      }
      offset = this.header.leafOffset + e.offset;
      length = e.length;
    }
    return null;
  }
}
