// The parts of three.js the 3D view uses, typed by hand: the package has no types of its own, and
// `@types/three` would be a second download for a handful of calls. Add to this when the view
// uses more of the library.

declare module "three" {
  export class Color { r: number; g: number; b: number; constructor(c?: string | number); setRGB(r: number, g: number, b: number, colorSpace?: string): this; toArray(out: Float32Array, at?: number): Float32Array; }
  export class Vector2 { x: number; y: number; constructor(x?: number, y?: number); }
  export class Vector3 { x: number; y: number; z: number; set(x: number, y: number, z: number): this; distanceTo(v: Vector3): number; project(camera: PerspectiveCamera): this; }
  export class Matrix4 { }
  export class Object3D {
    position: Vector3; scale: Vector3; matrix: Matrix4; rotation: { y: number }; visible: boolean; frustumCulled: boolean;
    add(...o: Object3D[]): this; remove(...o: Object3D[]): this; updateMatrix(): void; lookAt(x: number, y: number, z: number): void;
  }
  export class FogExp2 { color: Color; density: number; constructor(color?: string | number | Color, density?: number); }
  export class Scene extends Object3D { background: Color | null; fog: FogExp2 | null; }
  export class PerspectiveCamera extends Object3D {
    aspect: number; near: number; far: number; constructor(fov?: number, aspect?: number, near?: number, far?: number);
    updateProjectionMatrix(): void;
  }
  export class Light extends Object3D { intensity: number; }
  export class HemisphereLight extends Light { constructor(sky?: number, ground?: number, intensity?: number); }
  export class DirectionalLight extends Light { constructor(color?: number, intensity?: number); }
  export class BufferAttribute {
    needsUpdate: boolean; array: Float32Array; constructor(array: ArrayLike<number>, itemSize: number, normalized?: boolean);
  }
  export class BufferGeometry {
    setAttribute(name: string, a: BufferAttribute): this; getAttribute(name: string): BufferAttribute;
    setIndex(a: BufferAttribute): this; computeVertexNormals(): void; dispose(): void; setDrawRange(start: number, count: number): void;
  }
  export class SphereGeometry extends BufferGeometry { constructor(r?: number, w?: number, h?: number); }
  export class Texture { wrapS: number; wrapT: number; offset: { x: number; y: number }; colorSpace: string; magFilter: number; minFilter: number; generateMipmaps: boolean; needsUpdate: boolean; dispose(): void; }
  export class DataTexture extends Texture { constructor(data: Uint8Array, w: number, h: number, format?: number, type?: number); }
  export const NearestFilter: number;
  export const RepeatWrapping: number;
  export const ClampToEdgeWrapping: number;
  export const LinearFilter: number;
  export const RGBAFormat: number;
  export const UnsignedByteType: number;
  export const SRGBColorSpace: string;
  export class Material { needsUpdate: boolean; opacity: number; dispose(): void; }
  export const DoubleSide: number;
  export class MeshBasicMaterial extends Material { constructor(o?: { vertexColors?: boolean; transparent?: boolean; depthWrite?: boolean; side?: number; map?: Texture; color?: Color | string | number; opacity?: number }); }
  export class ShaderMaterial extends Material {
    uniforms: Record<string, { value: number }>;
    constructor(o: { vertexShader: string; fragmentShader: string; uniforms?: Record<string, { value: number }>; transparent?: boolean; depthWrite?: boolean; side?: number });
  }
  export class MeshLambertMaterial extends Material { map: Texture | null; constructor(o?: { vertexColors?: boolean; map?: Texture; emissive?: number }); }
  export class Mesh extends Object3D { geometry: BufferGeometry; material: Material; constructor(g?: BufferGeometry, m?: Material); }
  export class LineBasicMaterial extends Material { constructor(p?: { vertexColors?: boolean; color?: Color | string | number; transparent?: boolean; opacity?: number }); }
  export class Group extends Object3D { }
  export class LineSegments extends Object3D { geometry: BufferGeometry; material: Material; constructor(g?: BufferGeometry, m?: Material); }
  export class InstancedMesh extends Mesh {
    dispose(): void;
    count: number; instanceColor: BufferAttribute | null; instanceMatrix: BufferAttribute;
    constructor(g: BufferGeometry, m: Material, count: number);
    setMatrixAt(i: number, m: Matrix4): void; setColorAt(i: number, c: Color): void; computeBoundingSphere(): void;
  }
  export class Raycaster {
    ray: { origin: Vector3; direction: Vector3 };
    setFromCamera(p: Vector2, c: PerspectiveCamera): void;
    intersectObject(o: Object3D, recursive?: boolean): { instanceId?: number; distance: number }[];
    intersectObjects(o: Object3D[], recursive?: boolean): { instanceId?: number; distance: number; object: Object3D }[];
  }
  export class WebGLRenderer {
    domElement: HTMLCanvasElement; capabilities: { isWebGL2: boolean };
    info: { render: { triangles: number } };
    constructor(o?: { antialias?: boolean });
    setPixelRatio(r: number): void; setSize(w: number, h: number, updateStyle?: boolean): void;
    render(s: Scene, c: PerspectiveCamera): void; dispose(): void;
  }
}

declare module "three/examples/jsm/controls/OrbitControls.js" {
  import type { PerspectiveCamera, Vector3 } from "three";
  export class OrbitControls {
    target: Vector3;
    constructor(camera: PerspectiveCamera, dom: HTMLElement);
    addEventListener(type: "change", f: () => void): void;
    getAzimuthalAngle(): number; update(): void; dispose(): void;
  }
}
