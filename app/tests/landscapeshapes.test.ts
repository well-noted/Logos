// The turtle solids: triangulation, extrusion and the color rules.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  BASE_HEIGHT, LAYER_HEIGHT, area2, earcut, footprint, linear, segmentBox, shapeHeight, shapeSolids, type ShapeDef, type ShapePart, type Solid,
} from "../src/landscape/shapes";

type Pt = [number, number];
const sum = (pts: Pt[], tris: number[]) => {
  let a = 0;
  for (let i = 0; i < tris.length; i += 3) a += Math.abs(area2([pts[tris[i]], pts[tris[i + 1]], pts[tris[i + 2]]])) / 2;
  return a;
};

test("a square is two triangles that cover it", () => {
  const sq: Pt[] = [[0, 0], [10, 0], [10, 10], [0, 10]];
  const t = earcut(sq);
  assert.equal(t.length, 6);
  assert.equal(sum(sq, t), 100);
});

test("an L shape is cut into n-2 triangles that cover exactly its area, either way round", () => {
  const l: Pt[] = [[0, 0], [20, 0], [20, 10], [10, 10], [10, 30], [0, 30]];
  for (const pts of [l, [...l].reverse()]) {
    const t = earcut(pts);
    assert.equal(t.length / 3, pts.length - 2);
    assert.equal(sum(pts, t), 20 * 10 + 10 * 20);
    // Each triangle keeps the polygon's turning direction.
    for (let i = 0; i < t.length; i += 3) assert.ok(Math.sign(area2([pts[t[i]], pts[t[i + 1]], pts[t[i + 2]]])) === Math.sign(area2(pts)));
  }
});

test("a concave arrow keeps its notch empty", () => {
  const arrow: Pt[] = [[150, 5], [40, 250], [150, 205], [260, 250]];
  const t = earcut(arrow);
  assert.equal(t.length / 3, 2);
  assert.ok(Math.abs(sum(arrow, t) - Math.abs(area2(arrow)) / 2) < 1e-6);
});

test("too few points or no area gives no triangles", () => {
  assert.deepEqual(earcut([[0, 0], [1, 1]]), []);
  assert.deepEqual(earcut([[0, 0], [1, 1], [2, 2]]), []);
  assert.deepEqual(earcut([]), []);
});

test("a repeated point does not stop the cut", () => {
  const pts: Pt[] = [[0, 0], [10, 0], [10, 0], [10, 10], [0, 10]];
  assert.equal(sum(pts, earcut(pts)), 100);
});

test("a segment becomes a thin box and a zero-length one nothing", () => {
  const b = segmentBox([0, 0], [10, 0], 4)!;
  assert.equal(Math.abs(area2(b)) / 2, 40);
  assert.equal(segmentBox([1, 1], [1, 1], 4), null);
});

const part = (p: Partial<ShapePart> & { kind: ShapePart["kind"] }, rgba = [10, 20, 30, 255], marked = false): ShapePart => ({ rgba, marked, filled: true, ...p } as ShapePart);

test("filled parts are one polygon, outlines are boxes along the edges, a circle has many sides", () => {
  const rect = part({ kind: "rectangle", x0: 0, y0: 0, x1: 30, y1: 40 });
  assert.equal(footprint(rect).length, 1);
  assert.equal(footprint({ ...rect, filled: false } as ShapePart).length, 4);
  const circle = part({ kind: "circle", x: 0, y: 0, diameter: 100 });
  assert.equal(footprint(circle).length, 1);
  assert.ok(footprint(circle)[0].length >= 16);
  const [cx, cy] = footprint(circle)[0].reduce(([sx, sy], [x, y]) => [sx + x, sy + y], [0, 0]).map((v) => v / footprint(circle)[0].length);
  assert.ok(Math.abs(cx - 50) < 1e-6 && Math.abs(cy - 50) < 1e-6);
  assert.equal(footprint(part({ kind: "line", x0: 0, y0: 0, x1: 100, y1: 0 })).length, 1);
  assert.equal(footprint(part({ kind: "line", x0: 5, y0: 5, x1: 5, y1: 5 })).length, 0);
  assert.equal(footprint(part({ kind: "polygon", points: [[0, 0]] })).length, 0);
});

/** The normal of each triangle of a solid. */
function normals(s: Solid): [number, number, number][] {
  const out: [number, number, number][] = [];
  const v = (i: number) => [s.positions[i * 3], s.positions[i * 3 + 1], s.positions[i * 3 + 2]];
  for (let i = 0; i < s.indices.length; i += 3) {
    const a = v(s.indices[i]), b = v(s.indices[i + 1]), c = v(s.indices[i + 2]);
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    out.push([u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]]);
  }
  return out;
}

const square: ShapeDef = { name: "sq", rotatable: true, parts: [part({ kind: "polygon", points: [[0, 0], [300, 0], [300, 300], [0, 300]] }, [255, 0, 0, 255], true)] };

test("a square shape is one unit across, stands on the ground and faces outward", () => {
  const { marked, fixed } = shapeSolids(square);
  assert.equal(fixed, null);
  const s = marked!;
  const xs = Array.from(s.positions).filter((_, i) => i % 3 === 0), ys = Array.from(s.positions).filter((_, i) => i % 3 === 1), zs = Array.from(s.positions).filter((_, i) => i % 3 === 2);
  assert.deepEqual([Math.min(...xs), Math.max(...xs)], [-0.5, 0.5]);
  assert.deepEqual([Math.min(...zs), Math.max(...zs)], [-0.5, 0.5]);
  assert.deepEqual([Math.min(...ys), Math.max(...ys)], [0, Math.fround(BASE_HEIGHT)]);
  // 2 top triangles and 2 for each of 4 walls; every normal points up, or away from the middle.
  assert.equal(s.indices.length / 3, 2 + 8);
  const n = normals(s);
  const tris = s.indices.length / 3;
  let up = 0;
  for (let t = 0; t < tris; t++) {
    const [nx, ny, nz] = n[t];
    const cx = [0, 1, 2].reduce((a, k) => a + s.positions[s.indices[t * 3 + k] * 3], 0) / 3;
    const cz = [0, 1, 2].reduce((a, k) => a + s.positions[s.indices[t * 3 + k] * 3 + 2], 0) / 3;
    if (ny > 1e-9) up++;
    else assert.ok(nx * cx + nz * cz > 0, "a wall faces outward");
    assert.ok(ny > -1e-9, "nothing faces down");
  }
  assert.equal(up, 2);
});

test("a polygon wound the other way is drawn the same", () => {
  const rev: ShapeDef = { ...square, parts: [part({ kind: "polygon", points: [[0, 300], [300, 300], [300, 0], [0, 0]] }, [255, 0, 0, 255], true)] };
  const n = normals(shapeSolids(rev).marked!);
  assert.ok(n.every(([, ny]) => ny > -1e-9));
  assert.equal(n.filter(([, ny]) => ny > 1e-9).length, 2);
});

test("the north of a shape (its top, y small) is -z", () => {
  const tri: ShapeDef = { name: "t", rotatable: true, parts: [part({ kind: "polygon", points: [[150, 0], [300, 300], [0, 300]] }, [0, 0, 0, 255], true)] };
  const s = shapeSolids(tri).marked!;
  const apex = Array.from({ length: s.positions.length / 3 }, (_, i) => i).map((i) => [s.positions[i * 3], s.positions[i * 3 + 1], s.positions[i * 3 + 2]]).find((v) => v[1] === Math.fround(BASE_HEIGHT) && v[2] < 0)!;
  assert.equal(apex[0], 0);
  assert.equal(apex[2], -0.5);
});

test("a marked part is white to take the turtle's color and an unmarked part keeps its own, in linear light", () => {
  const sh: ShapeDef = {
    name: "two", rotatable: true,
    parts: [
      part({ kind: "rectangle", x0: 0, y0: 0, x1: 100, y1: 100 }, [255, 0, 0, 255], true),
      part({ kind: "rectangle", x0: 150, y0: 150, x1: 250, y1: 250 }, [0, 128, 255, 255], false),
    ],
  };
  const { marked, fixed } = shapeSolids(sh);
  assert.ok(Array.from(marked!.colors).every((c) => c === 1));
  assert.equal(fixed!.colors[0], 0);
  assert.ok(Math.abs(fixed!.colors[1] - linear(128)) < 1e-6);
  assert.equal(fixed!.colors[2], 1);
  assert.ok(linear(128) < 0.5 / 1.0 && linear(128) > 0.2);
});

test("a later part stands taller than an earlier one, so it shows on top", () => {
  const sh: ShapeDef = {
    name: "layers", rotatable: false,
    parts: [part({ kind: "rectangle", x0: 0, y0: 0, x1: 300, y1: 300 }, [1, 2, 3, 255]), part({ kind: "rectangle", x0: 100, y0: 100, x1: 200, y1: 200 }, [9, 9, 9, 255])],
  };
  const f = shapeSolids(sh).fixed!;
  const tops = new Set(Array.from(f.positions).filter((_, i) => i % 3 === 1));
  assert.ok(tops.has(Math.fround(BASE_HEIGHT)) && tops.has(Math.fround(BASE_HEIGHT + LAYER_HEIGHT)));
  assert.equal(shapeHeight(sh), BASE_HEIGHT + LAYER_HEIGHT);
});

test("a shape with no usable parts has no solids", () => {
  const { marked, fixed } = shapeSolids({ name: "empty", rotatable: true, parts: [part({ kind: "polygon", points: [] })] });
  assert.equal(marked, null);
  assert.equal(fixed, null);
});

test("an unfilled circle is a ring of thin boxes, still solid", () => {
  const ring = shapeSolids({ name: "ring", rotatable: true, parts: [part({ kind: "circle", x: 0, y: 0, diameter: 300, filled: false } as Partial<ShapePart> & { kind: "circle" }, [0, 0, 0, 255], true)] }).marked!;
  assert.ok(ring.indices.length / 3 >= 20 * 10);
  assert.ok(normals(ring).every(([, ny]) => ny > -1e-9));
});

import { standModeOf, standUp, standsUp } from "../src/landscape/shapes";

test("an upright shape has its base on the ground, its top one unit up and its thickness along z", () => {
  const flat = shapeSolids(square).marked!;
  const up = standUp(flat)!;
  const col = (s: Solid, k: number) => Array.from(s.positions).filter((_, i) => i % 3 === k);
  const [ys, zs, xs] = [col(up, 1), col(up, 2), col(up, 0)];
  assert.deepEqual([Math.min(...ys), Math.max(...ys)], [0, 1]);
  assert.deepEqual([Math.min(...xs), Math.max(...xs)], [-0.5, 0.5]);
  assert.ok(Math.max(...zs) - Math.min(...zs) - BASE_HEIGHT < 1e-6);
  assert.ok(Math.abs(Math.max(...zs) + Math.min(...zs)) < 1e-6, "centered on its depth");
  assert.equal(standUp(null), null);
});

test("standing a shape up keeps its faces facing outward and puts the shape's top at the top", () => {
  const tri: ShapeDef = { name: "t", rotatable: false, parts: [part({ kind: "polygon", points: [[150, 0], [300, 300], [0, 300]] }, [0, 0, 0, 255], true)] };
  const up = standUp(shapeSolids(tri).marked!)!;
  // The apex (the shape's top, y = 0) is the highest point and sits at x = 0.
  const verts = Array.from({ length: up.positions.length / 3 }, (_, i) => [up.positions[i * 3], up.positions[i * 3 + 1], up.positions[i * 3 + 2]]);
  const top = verts.filter((v) => v[1] === 1);
  assert.ok(top.length > 0 && top.every((v) => v[0] === 0));
  // Outward: every face's normal points away from the middle of the solid (0, 0.5 of the height, 0).
  const n = normals(up);
  for (let t = 0; t < n.length; t++) {
    const c = [0, 1, 2].map((k) => [0, 1, 2].reduce((a, j) => a + up.positions[up.indices[t * 3 + j] * 3 + k], 0) / 3);
    const dot = n[t][0] * c[0] + n[t][1] * (c[1] - 0.33) + n[t][2] * c[2];
    assert.ok(dot > -1e-9, `face ${t} points inward`);
  }
});

test("shapes stand up by the rule: side views upright, top views flat, unless the mode says otherwise", () => {
  assert.ok(standsUp(false, "auto"));
  assert.ok(!standsUp(true, "auto"));
  assert.ok(standsUp(true, "upright"));
  assert.ok(!standsUp(false, "flat"));
  assert.equal(standModeOf("upright"), "upright");
  assert.equal(standModeOf("nonsense"), "auto");
  assert.equal(standModeOf(undefined), "auto");
});
