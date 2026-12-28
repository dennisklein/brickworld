import { describe, expect, it } from 'vitest';
import { rotateByQuat } from './math';
import {
  AXIS_NX,
  AXIS_NZ,
  AXIS_PX,
  AXIS_PY,
  AXIS_PZ,
  ROT_COUNT,
  ROT_IDENTITY,
  axisOfVector,
  axisOpposite,
  brickPointToFrame,
  rotAbout,
  rotAngles,
  rotApply,
  rotAxis,
  rotCompose,
  rotFromMatrix,
  rotInverse,
  rotMatrix,
  rotToQuat,
  rotTurn,
} from './rot';

const all = Array.from({ length: ROT_COUNT }, (_, rot) => rot);

describe('rot', () => {
  it('has 24 different proper rotations', () => {
    const keys = new Set(all.map((rot) => rotMatrix(rot).join()));
    expect(keys.size).toBe(24);
    for (const rot of all) {
      const [a, b, c, d, e, f, g, h, i] = rotMatrix(rot);
      expect(a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)).toBe(1);
    }
  });

  it('keeps the numbering that save files use', () => {
    // If this test fails, old save files show their bricks in wrong directions.
    expect(all.map((rot) => rotMatrix(rot).join(''))).toMatchInlineSnapshot(`
      [
        "100010001",
        "001010-100",
        "-10001000-1",
        "00-1010100",
        "1000-1000-1",
        "0010-10100",
        "-1000-10001",
        "00-10-10-100",
        "010-100001",
        "01000-1-100",
        "01010000-1",
        "010001100",
        "0-10100001",
        "0-10001-100",
        "0-10-10000-1",
        "0-1000-1100",
        "10000-1010",
        "001100010",
        "-100001010",
        "00-1-100010",
        "1000010-10",
        "001-1000-10",
        "-10000-10-10",
        "00-11000-10",
      ]
    `);
  });

  it('uses rot = 4 * up + yaw', () => {
    const ups = [AXIS_PY, 3, AXIS_PX, AXIS_NX, AXIS_PZ, AXIS_NZ];
    for (const rot of all) expect(rotAxis(rot, AXIS_PY)).toBe(ups[rot >> 2]);
    // Yaw is counter-clockwise from above: +X goes to -Z.
    expect(rotApply(1, [1, 0, 0])).toEqual([0, 0, -1]);
    expect(rotAbout(AXIS_PY, 1)).toBe(1);
    expect(rotAbout(AXIS_PY, -1)).toBe(3);
  });

  it('composes and inverts', () => {
    for (const a of all) {
      expect(rotCompose(a, rotInverse(a))).toBe(ROT_IDENTITY);
      expect(rotFromMatrix(rotMatrix(a))).toBe(a);
      for (const b of all) {
        const v = [1, 2, 3] as const;
        expect(rotApply(rotCompose(a, b), v)).toEqual(rotApply(a, rotApply(b, v)));
      }
    }
  });

  it('turns about signed axes', () => {
    expect(rotAbout(AXIS_NX, 1)).toBe(rotAbout(AXIS_PX, -1));
    expect(rotAbout(AXIS_PZ, 4)).toBe(ROT_IDENTITY);
    // Four turns in the same direction give the start direction again.
    for (const a of all) {
      let rot = a;
      for (let i = 0; i < 4; i++) rot = rotTurn(rot, AXIS_PX, 1);
      expect(rot).toBe(a);
    }
    expect(axisOpposite(AXIS_PX)).toBe(AXIS_NX);
    expect(axisOfVector([0.2, -0.1, -0.9])).toBe(AXIS_NZ);
  });

  it('gives quaternions that agree with the matrices', () => {
    for (const rot of all) {
      const turned = rotateByQuat(rotToQuat(rot), [1, 2, 3]);
      const exact = rotApply(rot, [1, 2, 3]);
      for (let i = 0; i < 3; i++) expect(turned[i]).toBeCloseTo(exact[i]!, 12);
    }
  });

  it('gives yaw, pitch and roll for all 24 directions (C-07)', () => {
    const seen = new Set(all.map((rot) => JSON.stringify(rotAngles(rot))));
    expect(seen.size).toBe(24);
    for (const yaw of [0, 1, 2, 3]) {
      expect(rotAngles(yaw)).toEqual({ yaw: yaw * 90, pitch: 0, roll: 0 });
    }
  });

  it('moves a point of a brick into its frame', () => {
    expect(brickPointToFrame([100, 8, 40], 1, [10, 0, 0])).toEqual([100, 8, 30]);
  });
});
