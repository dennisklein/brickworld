/**
 * The 24 right-angle directions of a brick.
 *
 * A brick turns only in steps of 90 degrees (PRT-05, PRT-06), so its direction is one
 * of 24 rotations. A `Rot` is the index of that rotation. Save files store it, so the
 * numbering below never changes:
 *
 *   rot = 4 * up + yaw
 *
 * `up` says where the local +Y axis of the brick points: 0 +Y, 1 -Y, 2 +X, 3 -X, 4 +Z,
 * 5 -Z. `yaw` is the number of quarter turns about the local +Y axis, done first.
 * Thus Rot 0 to 3 are the upright brick with a yaw of 0, 90, 180 and 270 degrees.
 *
 * All tables contain integers, so a rotation never adds a rounding error.
 */
import type { Quat, Vec3 } from './math';

/** Index of a right-angle rotation, 0 to 23. 0 is "not turned". */
export type Rot = number;
export const ROT_COUNT = 24;
export const ROT_IDENTITY: Rot = 0;

/** A signed main axis. Connectors use it for their direction. */
export type Axis = 0 | 1 | 2 | 3 | 4 | 5;
export const AXIS_PX: Axis = 0;
export const AXIS_NX: Axis = 1;
export const AXIS_PY: Axis = 2;
export const AXIS_NY: Axis = 3;
export const AXIS_PZ: Axis = 4;
export const AXIS_NZ: Axis = 5;
export const AXIS_VECTORS: readonly Vec3[] = [
  [1, 0, 0],
  [-1, 0, 0],
  [0, 1, 0],
  [0, -1, 0],
  [0, 0, 1],
  [0, 0, -1],
];
export const axisOpposite = (axis: Axis): Axis => (axis ^ 1) as Axis;

/** Row-major 3 x 3 matrix with the entries -1, 0 and 1. */
export type Mat3 = readonly [
  number,
  number,
  number,
  number,
  number,
  number,
  number,
  number,
  number,
];

const mul = (a: Mat3, b: Mat3): Mat3 => {
  const m: number[] = [];
  for (let r = 0; r < 3; r++) {
    for (let c = 0; c < 3; c++) {
      m.push(a[r * 3]! * b[c]! + a[r * 3 + 1]! * b[3 + c]! + a[r * 3 + 2]! * b[6 + c]!);
    }
  }
  return m as unknown as Mat3;
};

const IDENTITY: Mat3 = [1, 0, 0, 0, 1, 0, 0, 0, 1];
/** Quarter turns about the main axes, in the positive direction. */
const QUARTER_X: Mat3 = [1, 0, 0, 0, 0, -1, 0, 1, 0];
const QUARTER_Y: Mat3 = [0, 0, 1, 0, 1, 0, -1, 0, 0];
const QUARTER_Z: Mat3 = [0, -1, 0, 1, 0, 0, 0, 0, 1];
const power = (m: Mat3, n: number): Mat3 => {
  let result = IDENTITY;
  for (let i = 0; i < ((n % 4) + 4) % 4; i++) result = mul(m, result);
  return result;
};

/** Base rotations that move local +Y to +Y, -Y, +X, -X, +Z and -Z. */
const UP_BASES: readonly Mat3[] = [
  IDENTITY,
  power(QUARTER_X, 2),
  power(QUARTER_Z, 3),
  QUARTER_Z,
  QUARTER_X,
  power(QUARTER_X, 3),
];

const MATRICES: readonly Mat3[] = UP_BASES.flatMap((base) =>
  [0, 1, 2, 3].map((yaw) => mul(base, power(QUARTER_Y, yaw))),
);
const INDEX_BY_KEY = new Map(MATRICES.map((m, rot) => [m.join(), rot]));

const lookup = (m: Mat3): Rot => {
  const rot = INDEX_BY_KEY.get(m.join());
  if (rot === undefined) throw new Error(`Not a right-angle rotation: ${m.join()}`);
  return rot;
};

const COMPOSE: readonly Rot[] = MATRICES.flatMap((a) => MATRICES.map((b) => lookup(mul(a, b))));
const INVERSE: readonly Rot[] = MATRICES.map((_, a) =>
  MATRICES.findIndex((__, b) => COMPOSE[a * ROT_COUNT + b] === ROT_IDENTITY),
);

const assertRot = (rot: Rot): void => {
  if (!Number.isInteger(rot) || rot < 0 || rot >= ROT_COUNT) {
    throw new RangeError(`Rot must be an integer from 0 to 23, got ${rot}`);
  }
};

export const rotMatrix = (rot: Rot): Mat3 => {
  assertRot(rot);
  return MATRICES[rot]!;
};

/** The rotation with this matrix. It throws if the matrix is not one of the 24. */
export const rotFromMatrix = (m: Mat3): Rot => lookup(m);

/** Turns the vector `v`. */
export const rotApply = (rot: Rot, v: Vec3): Vec3 => {
  const m = rotMatrix(rot);
  return [
    m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
    m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
    m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
  ];
};

/** The rotation that does `first` and then `second`. */
export const rotCompose = (second: Rot, first: Rot): Rot => {
  assertRot(second);
  assertRot(first);
  return COMPOSE[second * ROT_COUNT + first]!;
};

export const rotInverse = (rot: Rot): Rot => {
  assertRot(rot);
  return INVERSE[rot]!;
};

/** The main axis nearest to `v`. */
export const axisOfVector = (v: Vec3): Axis => {
  let best = 0;
  for (let i = 1; i < 3; i++) if (Math.abs(v[i]!) > Math.abs(v[best]!)) best = i;
  return (best * 2 + (v[best]! < 0 ? 1 : 0)) as Axis;
};

/** Where the axis points after the rotation. */
export const rotAxis = (rot: Rot, axis: Axis): Axis =>
  axisOfVector(rotApply(rot, AXIS_VECTORS[axis]!));

/** The rotation of `quarterTurns` times 90 degrees about a signed main axis. */
export const rotAbout = (axis: Axis, quarterTurns: number): Rot => {
  const base = [QUARTER_X, QUARTER_Y, QUARTER_Z][axis >> 1]!;
  return lookup(power(base, axis & 1 ? -quarterTurns : quarterTurns));
};

/**
 * Turns a brick that has the direction `rot` about an axis of its frame.
 * PRT-05 uses the axis +Y. PRT-06 uses the horizontal axis nearest to the view.
 */
export const rotTurn = (rot: Rot, axis: Axis, quarterTurns: number): Rot =>
  rotCompose(rotAbout(axis, quarterTurns), rot);

/** A point of a brick, given in brick space, in the frame of the brick. */
export const brickPointToFrame = (pos: Vec3, rot: Rot, local: Vec3): Vec3 => {
  const turned = rotApply(rot, local);
  return [pos[0] + turned[0], pos[1] + turned[1], pos[2] + turned[2]];
};

const QUATS: readonly Quat[] = MATRICES.map((m): Quat => {
  // Standard conversion. The largest of the four terms keeps the division safe.
  const [m00, m01, m02, m10, m11, m12, m20, m21, m22] = m;
  const trace = m00 + m11 + m22;
  if (trace > 0) {
    const s = Math.sqrt(trace + 1) * 2;
    return [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, s / 4];
  }
  if (m00 > m11 && m00 > m22) {
    const s = Math.sqrt(1 + m00 - m11 - m22) * 2;
    return [s / 4, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s];
  }
  if (m11 > m22) {
    const s = Math.sqrt(1 + m11 - m00 - m22) * 2;
    return [(m01 + m10) / s, s / 4, (m12 + m21) / s, (m02 - m20) / s];
  }
  const s = Math.sqrt(1 + m22 - m00 - m11) * 2;
  return [(m02 + m20) / s, (m12 + m21) / s, s / 4, (m10 - m01) / s];
});

export const rotToQuat = (rot: Rot): Quat => {
  assertRot(rot);
  return QUATS[rot]!;
};

/** Angles in degrees, each one 0, 90, 180 or 270. */
export interface RotAngles {
  readonly yaw: number;
  readonly pitch: number;
  readonly roll: number;
}

const ANGLES: readonly RotAngles[] = (() => {
  const table: RotAngles[] = [];
  // The search order prefers a roll of 0 and then a pitch of 0, so the panel shows
  // the simplest numbers (C-07). Each rotation is yaw, then pitch, then roll.
  for (let roll = 0; roll < 4; roll++) {
    for (let pitch = 0; pitch < 4; pitch++) {
      for (let yaw = 0; yaw < 4; yaw++) {
        const m = mul(power(QUARTER_Y, yaw), mul(power(QUARTER_X, pitch), power(QUARTER_Z, roll)));
        table[lookup(m)] ??= { yaw: yaw * 90, pitch: pitch * 90, roll: roll * 90 };
      }
    }
  }
  return table;
})();

/** C-07: yaw, pitch and roll of a brick for the panel. */
export const rotAngles = (rot: Rot): RotAngles => {
  assertRot(rot);
  return ANGLES[rot]!;
};
