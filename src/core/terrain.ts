/**
 * The terrain contract. src/terrain implements it.
 *
 * Terrain is a grid of terrain blocks (WLD-01). A block is not a brick. The game
 * generates the terrain from a seed (WLD-02, G-06) and keeps only the cells that the
 * player changed. See units.ts for the cell grid.
 */
import type { ColorId } from './colors';
import type { Emitter } from './events';
import type { Aabb, Ray, Vec3 } from './math';
import type { Connector } from './pack';
import type { TerrainChunkMesh } from './render';
import type { Axis } from './rot';
import { CHUNK_STUDS, PLATE, STUD, WORLD_HEIGHT_PLATES } from './units';

/**
 * The content of one cell in 1 byte. 0 is empty. If not 0: bits 0 to 3 contain the
 * ColorId + 1, and bit 4 says that the block is a smooth tile (WLD-07).
 */
export type BlockValue = number;
export const BLOCK_EMPTY: BlockValue = 0;
const TILE_BIT = 0x10;

export const makeBlock = (color: ColorId, tile = false): BlockValue =>
  (color + 1) | (tile ? TILE_BIT : 0);
export const blockColor = (value: BlockValue): ColorId => (value & 0x0f) - 1;
export const blockIsTile = (value: BlockValue): boolean => (value & TILE_BIT) !== 0;

/** Integer cell coordinates (cx, cy, cz). */
export type Cell = Vec3;

export const cellOfPoint = (p: Vec3): Cell => [
  Math.floor(p[0] / STUD),
  Math.floor(p[1] / PLATE),
  Math.floor(p[2] / STUD),
];
export const cellBox = (cell: Cell): Aabb => ({
  min: [cell[0] * STUD, cell[1] * PLATE, cell[2] * STUD],
  max: [(cell[0] + 1) * STUD, (cell[1] + 1) * PLATE, (cell[2] + 1) * STUD],
});
/** The base of the stud of a block: the center of its top face. */
export const cellStud = (cell: Cell): Vec3 => [
  cell[0] * STUD + STUD / 2,
  (cell[1] + 1) * PLATE,
  cell[2] * STUD + STUD / 2,
];
export const cellInWorld = (cell: Cell): boolean => cell[1] >= 0 && cell[1] < WORLD_HEIGHT_PLATES;

/** Chunk coordinates (chunkX, chunkZ) of a cell. A chunk has the full world height. */
export const chunkOfCell = (cell: Cell): readonly [number, number] => [
  Math.floor(cell[0] / CHUNK_STUDS),
  Math.floor(cell[2] / CHUNK_STUDS),
];
export const chunkKey = (chunkX: number, chunkZ: number): string => `${chunkX},${chunkZ}`;
/** Index of a cell in its chunk: x + 32 * (z + 32 * y), with x and z inside the chunk. */
export const cellIndexInChunk = (cell: Cell): number => {
  const x = ((cell[0] % CHUNK_STUDS) + CHUNK_STUDS) % CHUNK_STUDS;
  const z = ((cell[2] % CHUNK_STUDS) + CHUNK_STUDS) % CHUNK_STUDS;
  return x + CHUNK_STUDS * (z + CHUNK_STUDS * cell[1]);
};

export interface BlockEdit {
  readonly cell: Cell;
  readonly value: BlockValue;
}

export interface TerrainHit {
  readonly cell: Cell;
  /** The side of the block that the ray hit: the axis that points out of it. */
  readonly face: Axis;
  readonly point: Vec3;
  /** Distance from the ray origin in LDU. */
  readonly distance: number;
}

/** What the player did. The sound module selects its sound from this (G-25). */
export type TerrainChangeReason = 'place' | 'dig' | 'paint';

export interface TerrainEvents {
  /** The player changed blocks. `box` contains all changed cells, in LDU. */
  changed: { readonly reason: TerrainChangeReason; readonly count: number; readonly box: Aabb };
  /** `reset` replaced the seed and all changes. */
  reset: undefined;
  /**
   * The mesh of a chunk is new or changed. Null: the chunk went out of memory.
   * `key` is `chunkKey`. src/app/main.ts gives these to `RenderHost.setTerrainChunk`.
   */
  chunkMesh: { readonly key: string; readonly mesh: TerrainChunkMesh | null };
}

/** The part of the save file that the terrain owns: only the changed cells. */
export interface TerrainEdits {
  readonly chunks: readonly {
    readonly chunkX: number;
    readonly chunkZ: number;
    /** `cellIndexInChunk` of each changed cell, in rising order. */
    readonly indices: Uint32Array;
    /** The `BlockValue` of each changed cell. */
    readonly values: Uint8Array;
  }[];
}

export interface Terrain {
  readonly events: Emitter<TerrainEvents>;
  readonly seed: number;
  /** UI-02: the number of chunks in memory. */
  readonly chunkCount: number;
  /** G-28: where a new world starts and where the key H goes. A camera position. */
  readonly startPoint: Vec3;

  /** The content of a cell, with the changes of the player. Also for chunks not in memory. */
  block(cell: Cell): BlockValue;
  /** Changes cells. It does not examine bricks. The terrain tool does that (G-02). */
  setBlocks(edits: readonly BlockEdit[], reason: TerrainChangeReason): void;

  /** The first block that the ray hits within `maxDistance` LDU. */
  raycast(ray: Ray, maxDistance: number): TerrainHit | null;
  /** True when a block overlaps the box. Bricks cannot go into terrain. */
  boxHitsTerrain(box: Aabb): boolean;
  /**
   * The connectors of terrain in a box, in world space: a stud on each block with an
   * empty cell above it that is not a tile (WLD-06, SNP-02), and a socket below each
   * block with an empty cell below it (WLD-08). Bricks that cover them are not examined.
   */
  connectors(box: Aabb): Connector[];

  /**
   * Loads and unloads chunks around the camera and sends `chunkMesh` events.
   * The game loop calls it each frame, so it must return quickly (B-07).
   */
  update(center: Vec3, renderDistanceChunks: number): void;

  exportEdits(): TerrainEdits;
  /** Starts a different world. An empty `edits` gives a new world. */
  reset(seed: number, edits: TerrainEdits): void;
}
