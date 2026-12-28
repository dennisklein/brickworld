/**
 * Small math types that the contracts share. They are plain tuples and objects, so
 * they work in workers, in tests and in save data. Modules outside src/core can use
 * the three.js math classes for their own work and convert at the contract boundary.
 */

export type Vec3 = readonly [x: number, y: number, z: number];
/** Unit quaternion (x, y, z, w). */
export type Quat = readonly [x: number, y: number, z: number, w: number];

/** Axis-aligned box. `min` is inside the box and `max` is its open end. */
export interface Aabb {
  readonly min: Vec3;
  readonly max: Vec3;
}

/** `dir` has length 1. */
export interface Ray {
  readonly origin: Vec3;
  readonly dir: Vec3;
}

export const VEC3_ZERO: Vec3 = [0, 0, 0];
export const QUAT_IDENTITY: Quat = [0, 0, 0, 1];

export const add = (a: Vec3, b: Vec3): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const scale = (a: Vec3, s: number): Vec3 => [a[0] * s, a[1] * s, a[2] * s];
export const dot = (a: Vec3, b: Vec3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const length = (a: Vec3): number => Math.hypot(a[0], a[1], a[2]);
export const equals = (a: Vec3, b: Vec3): boolean =>
  a[0] === b[0] && a[1] === b[1] && a[2] === b[2];

export const cross = (a: Vec3, b: Vec3): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];

/** Returns [0, 0, 0] for a vector of length 0. */
export const normalize = (a: Vec3): Vec3 => {
  const len = length(a);
  return len === 0 ? VEC3_ZERO : scale(a, 1 / len);
};

/** Rotates `v` by the unit quaternion `q`. */
export const rotateByQuat = (q: Quat, v: Vec3): Vec3 => {
  const u: Vec3 = [q[0], q[1], q[2]];
  const t = scale(cross(u, v), 2);
  return add(add(v, scale(t, q[3])), cross(u, t));
};

/** The rotation `a` after the rotation `b`. */
export const mulQuat = (a: Quat, b: Quat): Quat => [
  a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
  a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
  a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
  a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
];

export const conjugate = (q: Quat): Quat => [-q[0], -q[1], -q[2], q[3]];

/** True when the two boxes share a volume. Boxes that only touch do not overlap. */
export const aabbOverlap = (a: Aabb, b: Aabb): boolean =>
  a.min[0] < b.max[0] &&
  b.min[0] < a.max[0] &&
  a.min[1] < b.max[1] &&
  b.min[1] < a.max[1] &&
  a.min[2] < b.max[2] &&
  b.min[2] < a.max[2];

export const aabbContainsPoint = (box: Aabb, p: Vec3): boolean =>
  p[0] >= box.min[0] &&
  p[0] < box.max[0] &&
  p[1] >= box.min[1] &&
  p[1] < box.max[1] &&
  p[2] >= box.min[2] &&
  p[2] < box.max[2];

/** The smallest box that contains all the points. */
export const aabbOfPoints = (points: readonly Vec3[]): Aabb => {
  const min: [number, number, number] = [Infinity, Infinity, Infinity];
  const max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  for (const p of points) {
    for (let i = 0; i < 3; i++) {
      min[i] = Math.min(min[i]!, p[i]!);
      max[i] = Math.max(max[i]!, p[i]!);
    }
  }
  return { min, max };
};
