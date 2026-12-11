// The PMTiles reader: ids along the Hilbert curve, directories, and reading a tile from a small archive.
import { test } from "node:test";
import assert from "node:assert/strict";
import { PMTiles, findEntry, parseDirectory, parseHeader, tileId, type Entry } from "../src/map/pmtiles";

const varint = (n: number): number[] => {
  const out: number[] = [];
  while (n >= 128) { out.push((n % 128) | 128); n = Math.floor(n / 128); }
  out.push(n);
  return out;
};

/** A directory as the format writes it: count, id deltas, run lengths, lengths, offsets (0 meaning "right after the last"). */
function directory(entries: Entry[]): Uint8Array {
  const out: number[] = [...varint(entries.length)];
  let last = 0;
  for (const e of entries) { out.push(...varint(e.tileId - last)); last = e.tileId; }
  for (const e of entries) out.push(...varint(e.runLength));
  for (const e of entries) out.push(...varint(e.length));
  entries.forEach((e, i) => out.push(...varint(i > 0 && e.offset === entries[i - 1].offset + entries[i - 1].length ? 0 : e.offset + 1)));
  return Uint8Array.from(out);
}

/** A PMTiles v3 archive: header, root directory, and tile data, all uncompressed. */
function archive(tiles: { id: number; data: Uint8Array }[], over: { minZoom?: number; maxZoom?: number; type?: number } = {}): Uint8Array {
  let at = 0;
  const entries: Entry[] = tiles.map((t) => { const e = { tileId: t.id, offset: at, length: t.data.length, runLength: 1 }; at += t.data.length; return e; });
  const root = directory(entries);
  const data = new Uint8Array(at);
  let o = 0;
  for (const t of tiles) { data.set(t.data, o); o += t.data.length; }
  const head = new Uint8Array(127);
  head.set(new TextEncoder().encode("PMTiles"));
  head[7] = 3;
  const v = new DataView(head.buffer);
  v.setBigUint64(8, 127n, true); v.setBigUint64(16, BigInt(root.length), true);
  v.setBigUint64(56, BigInt(127 + root.length), true); v.setBigUint64(64, BigInt(data.length), true);
  head[97] = 1; head[98] = 1; head[99] = over.type ?? 2; head[100] = over.minZoom ?? 0; head[101] = over.maxZoom ?? 3;
  v.setInt32(102, -1800000000, true); v.setInt32(106, -850000000, true); v.setInt32(110, 1800000000, true); v.setInt32(114, 850000000, true);
  const all = new Uint8Array(127 + root.length + data.length);
  all.set(head); all.set(root, 127); all.set(data, 127 + root.length);
  return all;
}

const reader = (bytes: Uint8Array) => async (offset: number, length: number) => bytes.slice(offset, offset + length);

test("tile ids follow the Hilbert curve, zoom by zoom", () => {
  assert.equal(tileId(0, 0, 0), 0);
  assert.deepEqual([tileId(1, 0, 0), tileId(1, 0, 1), tileId(1, 1, 1), tileId(1, 1, 0)], [1, 2, 3, 4]);
  assert.equal(tileId(2, 0, 0), 5);
  // Every tile of zoom 3 has its own id in 21..84.
  const seen = new Set<number>();
  for (let x = 0; x < 8; x++) for (let y = 0; y < 8; y++) seen.add(tileId(3, x, y));
  assert.equal(seen.size, 64);
  assert.equal(Math.min(...seen), 21);
  assert.equal(Math.max(...seen), 84);
  assert.throws(() => tileId(1, 2, 0));
});

test("a header is read and anything else is refused", () => {
  const a = archive([{ id: 0, data: Uint8Array.of(1) }]);
  const h = parseHeader(a);
  assert.deepEqual([h.minZoom, h.maxZoom, h.tileType, h.west, h.north], [0, 3, 2, -180, 85]);
  assert.throws(() => parseHeader(new Uint8Array(127)), /not a PMTiles/);
  assert.throws(() => parseHeader(new Uint8Array(10)), /too short/);
  const v2 = a.slice(); v2[7] = 2;
  assert.throws(() => parseHeader(v2), /version 2/);
});

test("a directory's numbers come back as entries, with offsets that follow each other", () => {
  const entries: Entry[] = [
    { tileId: 0, offset: 0, length: 10, runLength: 1 },
    { tileId: 5, offset: 10, length: 20, runLength: 3 },
    { tileId: 300, offset: 500, length: 7, runLength: 1 },
  ];
  assert.deepEqual(parseDirectory(directory(entries)), entries);
  assert.throws(() => parseDirectory(Uint8Array.of(3)));
});

test("an entry is found exactly, by its run, or as the leaf directory over it", () => {
  const es: Entry[] = [
    { tileId: 10, offset: 0, length: 1, runLength: 4 },
    { tileId: 50, offset: 1, length: 1, runLength: 0 },
  ];
  assert.equal(findEntry(es, 10)?.tileId, 10);
  assert.equal(findEntry(es, 13)?.tileId, 10);
  assert.equal(findEntry(es, 14), null);
  assert.equal(findEntry(es, 9), null);
  assert.equal(findEntry(es, 999)?.tileId, 50);
});

test("a tile is read from the archive, and a missing one is null", async () => {
  const id = tileId(2, 1, 2), other = tileId(1, 0, 1);
  const bytes = archive([{ id: Math.min(id, other), data: Uint8Array.of(7, 7) }, { id: Math.max(id, other), data: Uint8Array.of(9, 8, 7) }]);
  const pm = await PMTiles.open(reader(bytes));
  const first = id < other ? [2, 1, 2] : [1, 0, 1];
  assert.deepEqual([...(await pm.tile(first[0], first[1], first[2]))!], [7, 7]);
  const second = id < other ? [1, 0, 1] : [2, 1, 2];
  assert.deepEqual([...(await pm.tile(second[0], second[1], second[2]))!], [9, 8, 7]);
  assert.equal(await pm.tile(1, 1, 1), null);
  assert.equal(await pm.tile(5, 0, 0), null); // beyond the archive's zooms
});

test("a gzip archive's tile is decompressed", async () => {
  const payload = new TextEncoder().encode("hello tile");
  const gz = new Uint8Array(await new Response(new Blob([payload]).stream().pipeThrough(new CompressionStream("gzip"))).arrayBuffer());
  const bytes = archive([{ id: 0, data: gz }]);
  bytes[98] = 2; // tile compression: gzip
  const pm = await PMTiles.open(reader(bytes));
  assert.equal(new TextDecoder().decode((await pm.tile(0, 0, 0))!), "hello tile");
});

test("a cut-short archive says so instead of returning part of a tile or a directory", async () => {
  const bytes = archive([{ id: 0, data: Uint8Array.of(1, 2, 3, 4, 5, 6) }]);
  const cutData = bytes.slice(0, bytes.length - 3);
  await assert.rejects((await PMTiles.open(reader(cutData))).tile(0, 0, 0), /middle of a tile/);
  const cutDir = bytes.slice(0, 127 + 2);
  await assert.rejects((await PMTiles.open(reader(cutDir))).tile(0, 0, 0), /middle of a directory/);
  await assert.rejects(PMTiles.open(reader(bytes.slice(0, 50))), /too short/);
});

test("a corrupt header is refused before any tile is read", async () => {
  const bytes = archive([{ id: 0, data: Uint8Array.of(1) }]);
  bytes[0] = 0x58;
  await assert.rejects(PMTiles.open(reader(bytes)), /not a PMTiles/);
  const odd = archive([{ id: 0, data: Uint8Array.of(1) }]);
  odd[98] = 9; // a tile compression Logos doesn't read
  await assert.rejects((await PMTiles.open(reader(odd))).tile(0, 0, 0), /compression/);
});
