/**
 * The snap contract. src/snap implements it.
 *
 * The snap engine owns all questions about connections and collisions of bricks:
 * where a held brick goes, what a ray hits, and if a box is free.
 * docs/snap-notes.html lists what applies from the article "How brick editors snap".
 */
import type { Aabb, Ray, Vec3 } from './math';
import type { PartId } from './pack';
import type { Rot } from './rot';
import type { TerrainHit } from './terrain';
import type { Brick, FrameId } from './world';

/** 'world': terrain, world bricks and objects. 'studio': only the studio build. */
export type SnapSpace = 'world' | 'studio';

/** SNP-09 automatic, SNP-10 manual with a distance from the camera. */
export type SnapMode =
  { readonly kind: 'auto' } | { readonly kind: 'manual'; readonly distanceStuds: number };
export const SNAP_AUTO: SnapMode = { kind: 'auto' };

/** The pose of a brick in a frame. See world.ts for frames. */
export interface SnapPose {
  readonly frame: FrameId;
  readonly pos: Vec3;
  readonly rot: Rot;
}

export interface SnapRequest {
  readonly part: PartId;
  /**
   * The direction that the player gave the held brick. The engine never changes it
   * (SNP-01). It is relative to the frame that the brick joins, so the 90 degree
   * steps follow an object at any angle (C-03).
   */
  readonly rot: Rot;
  /** The ray from the camera through the crosshair, in the space of `space`. */
  readonly ray: Ray;
  readonly mode: SnapMode;
  readonly space: SnapSpace;
  /** The result of the frame before. The engine prefers it, so the ghost does not jump (SNP-09). */
  readonly previous: SnapPose | null;
}

/**
 * 'ok'             The ghost is green. A click places the brick at `pose`.
 * 'blocked'        A brick or a block is in the way. Label "Blocked" (PRT-03).
 * 'no-connection'  Nothing to connect to. Label "No connection" (C-06, PRT-04).
 * 'out-of-reach'   The target is too far away (G-13).
 */
export type SnapStatus = 'ok' | 'blocked' | 'no-connection' | 'out-of-reach';

export interface SnapResult {
  readonly status: SnapStatus;
  /** Where the ghost shows, also when the status is not 'ok'. */
  readonly pose: SnapPose;
  /** The number of connector pairs that hold the brick. 0 for a free first brick (OBJ-05). */
  readonly contacts: number;
}

export interface BrickHit {
  readonly brick: Brick;
  /** In the space of the ray. */
  readonly point: Vec3;
  readonly normal: Vec3;
  /** Distance from the ray origin in LDU. */
  readonly distance: number;
}

export interface SnapEngine {
  /**
   * Finds the pose of the held brick. It always gives a pose for the ghost.
   * In an empty studio the first brick is free (OBJ-05): the status is 'ok' and the
   * pose is on the floor (y = 0) or at the manual distance.
   */
  solve(request: SnapRequest): SnapResult;
  /** The first brick that the ray hits within `maxDistance` LDU. */
  raycast(ray: Ray, maxDistance: number, space: SnapSpace): BrickHit | null;
  /**
   * True when the box overlaps a brick of the world frame. A terrain fill goes around
   * such bricks (G-02). Bricks of objects do not count.
   */
  boxHitsBrick(box: Aabb): boolean;
}

/** What the crosshair points at. */
export type AimHit =
  ({ readonly kind: 'terrain' } & TerrainHit) | ({ readonly kind: 'brick' } & BrickHit);

/** The nearer one of a terrain hit and a brick hit. */
export const nearestHit = (terrain: TerrainHit | null, brick: BrickHit | null): AimHit | null => {
  if (terrain && (!brick || terrain.distance <= brick.distance)) {
    return { kind: 'terrain', ...terrain };
  }
  return brick ? { kind: 'brick', ...brick } : null;
};
