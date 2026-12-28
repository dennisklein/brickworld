/**
 * The brick pack (B-01): all data of the catalog bricks that the page loads.
 *
 * WHO USES WHAT. All modules read the pack through the `BrickPack` interface below.
 * Only src/pack knows the files. The build step in tools/brickpack writes them.
 *
 * FILES in public/pack/ (the layout inside geometry.bin is private to src/pack):
 *   pack.json         `PackManifestFile`: bricks, shapes for collision, mesh ranges, credits
 *   geometry.bin      vertex and index data of all bricks, 2 levels of detail
 *   connections.json  `PackConnectionsFile`: connectors, made from the LDCad Shadow Library
 *   thumbs.webp       one image per brick for the brick picker (CAT-05)
 * B-02: connections.json is a separate file because its license is CC BY-SA 4.0.
 * The shapes come from LDraw and have CC BY. See docs/licensing.html.
 *
 * SPACE. All positions are in brick space: LDU, +Y up, LDraw origin (see units.ts).
 */
import type { Aabb, Vec3 } from './math';
import type { Axis } from './rot';

/** LDraw part number without ".dat", for example "3001". Fixture bricks start with "fixture:". */
export type PartId = string;

/** G-18: the 12 groups of the brick list, in the order of the brick picker. */
export const BRICK_FAMILIES = [
  'brick',
  'plate',
  'slope',
  'round',
  'panel',
  'arch',
  'windshield-wing-dish',
  'printed-tile',
  'jumper',
  'side-stud',
  'jet-engine',
  'decorative',
] as const;
export type BrickFamily = (typeof BRICK_FAMILIES)[number];

/** G-18: the number of bricks in each family. The sum is 80. */
export const BRICK_FAMILY_COUNTS: Readonly<Record<BrickFamily, number>> = {
  brick: 12,
  plate: 12,
  slope: 10,
  round: 8,
  panel: 5,
  arch: 4,
  'windshield-wing-dish': 8,
  'printed-tile': 6,
  jumper: 2,
  'side-stud': 5,
  'jet-engine': 2,
  decorative: 6,
};

/**
 * A place where bricks connect. The game has only the stud family of connections,
 * because bricks turn only in steps of 90 degrees.
 *
 *   stud    Male, radius 6. `pos` is the center of its base. `dir` points out of the brick.
 *   socket  Female, radius 6: a hole that receives one stud. This includes the hole of
 *           an underside tube and of a round brick. `pos` is the center of its opening.
 *           `dir` points out of the brick, to the brick that brings the stud.
 *   tube    Male, radius 8: the outside of an underside tube. It fits in the space
 *           between four studs (SNP-05). `pos` and `dir` as for a socket.
 *
 * A stud and a socket connect when they have the same position and opposite directions.
 * The space between four studs is not stored. The snap engine finds it: a tube connects
 * when four free studs with the direction opposite to `dir` are at the corners of a
 * square of 20 x 20 LDU around `pos`.
 */
export type ConnectorKind = 'stud' | 'socket' | 'tube';
export const CONNECTOR_KINDS: readonly ConnectorKind[] = ['stud', 'socket', 'tube'];

export interface Connector {
  readonly kind: ConnectorKind;
  readonly pos: Vec3;
  readonly dir: Axis;
}

export interface BrickDef {
  readonly id: PartId;
  /** CAT-04: the LDraw description, for example "Brick 2 x 4". */
  readonly name: string;
  readonly family: BrickFamily;
  /** UI-07: width and depth in studs, height in plates, without studs. */
  readonly size: { readonly width: number; readonly depth: number; readonly height: number };
  /** The box around the full shape, with studs. */
  readonly bounds: Aabb;
  /**
   * The collision shape: boxes that the body of the brick fills. Studs are not part of
   * it, because a stud goes into the brick above. Slopes and round shapes use some
   * boxes as steps. The boxes have their true size. The snap engine makes them
   * a little smaller for its test, so bricks that touch do not collide.
   */
  readonly collision: readonly Aabb[];
  /** G-01: each brick has at least one connector. */
  readonly connectors: readonly Connector[];
}

/** 0 is the full shape. 1 is the simple shape for bricks that are far away (VIS-07). */
export type Lod = 0 | 1;

/** A triangle mesh. Each vertex has 3 position values, 3 normal values and 4 tint values. */
export interface BrickGeometry {
  readonly positions: Float32Array;
  readonly normals: Float32Array;
  /**
   * RGBA for each vertex (COL-07). Alpha 0: the vertex has the body color of the
   * brick, and paint changes it. Alpha 255: the vertex has this fixed sRGB color,
   * for example a print.
   */
  readonly tints: Uint8Array;
  readonly indices: Uint16Array | Uint32Array;
}

/** Position of the image of a brick in the image file of the pack. */
export interface Thumbnail {
  readonly url: string;
  readonly x: number;
  readonly y: number;
  readonly size: number;
}

/** B-02 and G-25: one entry for the credits page. */
export interface PackCredit {
  readonly title: string;
  readonly authors: string;
  readonly license: string;
  readonly url: string;
  /** What the build step changed, as the licenses require. */
  readonly changes: string;
}

export interface BrickPack {
  /** All bricks in the order of the brick picker (G-18). */
  readonly bricks: readonly BrickDef[];
  /** It throws for an unknown id. Use `has` first if the id comes from a save file. */
  brick(id: PartId): BrickDef;
  has(id: PartId): boolean;
  geometry(id: PartId, lod: Lod): BrickGeometry;
  thumbnail(id: PartId): Thumbnail | null;
  readonly credits: readonly PackCredit[];
}

export const PACK_FORMAT = 1;

/** A range in geometry.bin. src/pack defines the byte layout. */
export interface PackMeshRange {
  readonly vertexStart: number;
  readonly vertexCount: number;
  readonly indexStart: number;
  readonly indexCount: number;
}

/** A box as [minX, minY, minZ, maxX, maxY, maxZ]. */
export type PackBox = readonly [number, number, number, number, number, number];

export interface PackManifestFile {
  readonly format: typeof PACK_FORMAT;
  readonly bricks: readonly {
    readonly id: PartId;
    readonly name: string;
    readonly family: BrickFamily;
    readonly size: readonly [width: number, depth: number, height: number];
    readonly bounds: PackBox;
    readonly collision: readonly PackBox[];
    readonly lods: readonly [PackMeshRange, PackMeshRange];
  }[];
  readonly thumbnails: { readonly file: string; readonly size: number; readonly columns: number };
  readonly credits: readonly PackCredit[];
}

export interface PackConnectionsFile {
  readonly format: typeof PACK_FORMAT;
  readonly license: 'CC-BY-SA-4.0';
  /** Source, authors and the changes that the build step made. */
  readonly notice: string;
  /** For each brick: a list of [kind, x, y, z, dir]. */
  readonly connectors: Readonly<
    Record<PartId, readonly (readonly [ConnectorKind, number, number, number, Axis])[]>
  >;
}

const isFiniteVec = (v: Vec3): boolean => v.length === 3 && v.every(Number.isFinite);
const isBox = (box: Aabb): boolean =>
  isFiniteVec(box.min) && isFiniteVec(box.max) && box.min.every((value, i) => value < box.max[i]!);
const inside = (inner: Aabb, outer: Aabb, slack: number): boolean =>
  inner.min.every((value, i) => value >= outer.min[i]! - slack) &&
  inner.max.every((value, i) => value <= outer.max[i]! + slack);

/**
 * Examines a pack against this contract. It returns one text for each problem and an
 * empty list for a correct pack. The brick pack build and the fixture tests use it.
 */
export const validatePack = (pack: BrickPack): string[] => {
  const problems: string[] = [];
  const seen = new Set<PartId>();
  for (const def of pack.bricks) {
    const fail = (text: string): number => problems.push(`${def.id}: ${text}`);
    if (seen.has(def.id)) fail('the id is not unique');
    seen.add(def.id);
    if (!def.name) fail('the name is empty');
    if (!BRICK_FAMILIES.includes(def.family)) fail(`unknown family ${String(def.family)}`);
    if (!isBox(def.bounds)) fail('the bounds are not a box');
    if (def.collision.length === 0) fail('no collision box');
    for (const box of def.collision) {
      if (!isBox(box)) fail('a collision box is not a box');
      else if (!inside(box, def.bounds, 0.001)) fail('a collision box is outside the bounds');
    }
    if (def.connectors.length === 0) fail('no connector (G-01)');
    for (const connector of def.connectors) {
      if (!CONNECTOR_KINDS.includes(connector.kind)) {
        fail(`unknown connector kind ${String(connector.kind)}`);
      }
      if (!isFiniteVec(connector.pos)) fail('a connector position is not a point');
      else if (!inside({ min: connector.pos, max: connector.pos }, def.bounds, 0.001)) {
        fail('a connector is outside the bounds');
      }
      if (!Number.isInteger(connector.dir) || connector.dir < 0 || connector.dir > 5) {
        fail('a connector direction is not an axis');
      }
    }
    for (const lod of [0, 1] as const) {
      const mesh = pack.geometry(def.id, lod);
      const vertices = mesh.positions.length / 3;
      if (!Number.isInteger(vertices) || vertices === 0) fail(`lod ${lod}: no vertices`);
      if (mesh.normals.length !== vertices * 3) fail(`lod ${lod}: wrong number of normals`);
      if (mesh.tints.length !== vertices * 4) fail(`lod ${lod}: wrong number of tints`);
      if (mesh.indices.length === 0 || mesh.indices.length % 3 !== 0) {
        fail(`lod ${lod}: the indices are not triangles`);
      }
      if (mesh.indices.some((index) => index >= vertices)) {
        fail(`lod ${lod}: an index is outside the vertices`);
      }
    }
    if (pack.brick(def.id) !== def || !pack.has(def.id)) fail('brick() does not return the entry');
  }
  return problems;
};
