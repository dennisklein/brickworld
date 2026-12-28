/**
 * The render contract. src/render implements it.
 *
 * The renderer draws the bricks of the `World` store by itself: it listens to the
 * world events and reads shapes from the brick pack. Other modules give it only what
 * it cannot know: terrain meshes, the ghost and their own preview objects.
 *
 * It reads `GameState.place` to select what it shows (C-05): the world with the blue
 * sky, or the studio build alone in front of the star sky (OBJ-02).
 *
 * THREE.JS. Import three.js only from 'three/webgpu'. This build contains the WebGPU
 * renderer and its WebGL 2 fallback (B-07). A second import from 'three' would put
 * a second copy of the library into the page.
 *
 * LARGE COORDINATES. The world has no horizontal limit and its unit is the LDU, so
 * positions become large. Vertex data and instance matrices have only 32-bit
 * precision. Thus each mesh keeps its vertices and instances near its own origin,
 * and the large offset is in the position of its scene node. three.js joins node
 * positions and the camera with 64-bit precision.
 */
import type { Group, PerspectiveCamera, Scene } from 'three/webgpu';
import type { ColorId } from './colors';
import type { Vec3 } from './math';
import type { PartId } from './pack';
import type { SnapPose } from './snap';

/** Positions and colors of repeated terrain details. The renderer draws them with LOD (VIS-07). */
export interface TerrainInstances {
  /** 3 values for each instance: the base center, relative to the mesh origin. */
  readonly positions: Float32Array;
  /** The ColorId of each instance. */
  readonly colors: Uint8Array;
}

export const TERRAIN_VERTEX_TILE = 1;
export const TERRAIN_VERTEX_UNDERSIDE = 2;

/**
 * The mesh of one terrain chunk, without studs and tubes. The terrain module makes it
 * in the background (B-07). The renderer gives it the plastic look, the seams (UI-04),
 * the brightness change (UI-05) and the fade at the edge (G-16).
 */
export interface TerrainChunkMesh {
  /** World position of the mesh origin. */
  readonly origin: Vec3;
  /** 3 values for each vertex, relative to `origin`. */
  readonly positions: Float32Array;
  readonly normals: Int8Array;
  /** The ColorId of each vertex. */
  readonly colors: Uint8Array;
  /** `TERRAIN_VERTEX_*` bits of each vertex. Seams do not show on tiles and undersides. */
  readonly flags: Uint8Array;
  /** A random value of each vertex, the same for all vertices of one block (UI-05). */
  readonly shades: Uint8Array;
  readonly indices: Uint32Array;
  /** WLD-06: studs on top of blocks. */
  readonly studs: TerrainInstances;
  /** WLD-08: tubes below blocks. */
  readonly tubes: TerrainInstances;
}

/** PRT-02: the preview of the held brick. 'valid' is green and 'invalid' is red. */
export interface GhostSpec {
  readonly part: PartId;
  readonly color: ColorId;
  readonly pose: SnapPose;
  readonly state: 'valid' | 'invalid';
}

export interface RenderHost {
  /** B-07: the graphics interface in use. */
  readonly backend: 'webgpu' | 'webgl2';
  readonly scene: Scene;
  readonly camera: PerspectiveCamera;
  /**
   * A group in world space for preview objects of other modules, for example the box
   * of a terrain drag (TER-09). The owner of an object adds and removes it.
   */
  readonly overlay: Group;

  /** Adds or replaces the mesh of a chunk. Null removes it. `key` is `chunkKey`. */
  setTerrainChunk(key: string, mesh: TerrainChunkMesh | null): void;
  /** Shows the ghost. Null hides it. */
  setGhost(ghost: GhostSpec | null): void;

  /** Draws one frame. `dt` is in seconds. */
  render(dt: number): void;
  /** UI-02: frames per second, as an average. */
  readonly fps: number;
}
