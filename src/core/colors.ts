/**
 * The color palette (COL-01, G-19). A `ColorId` is the index in `COLORS`.
 * Save files store it, so the order of the list never changes.
 */

export type ColorId = number;

export interface BrickColor {
  readonly id: ColorId;
  readonly name: string;
  /** LDraw color code. */
  readonly ldraw: number;
  /** sRGB color, 0xRRGGBB. */
  readonly rgb: number;
  /** 1 is opaque. COL-02: only Trans Neon Orange is less than 1. */
  readonly alpha: number;
}

const color = (id: ColorId, name: string, ldraw: number, rgb: number, alpha = 1): BrickColor => ({
  id,
  name,
  ldraw,
  rgb,
  alpha,
});

export const COLORS: readonly BrickColor[] = [
  color(0, 'Red', 4, 0xb40000),
  color(1, 'Blue', 1, 0x1e5aa8),
  color(2, 'Green', 2, 0x00852b),
  color(3, 'Yellow', 14, 0xfac80a),
  color(4, 'White', 15, 0xf4f4f4),
  color(5, 'Gray', 71, 0x969696),
  color(6, 'Brown', 70, 0x5f3109),
  color(7, 'Grass green', 10, 0x58ab41),
  color(8, 'Dark Gray', 72, 0x646464),
  color(9, 'Black', 0, 0x1b2a34),
  color(10, 'Trans Neon Orange', 38, 0xff800d, 0.5),
];

export const COLOR_RED: ColorId = 0;
export const COLOR_GRAY: ColorId = 5;
export const COLOR_BROWN: ColorId = 6;
export const COLOR_GRASS_GREEN: ColorId = 7;
export const COLOR_DARK_GRAY: ColorId = 8;
export const COLOR_TRANS_NEON_ORANGE: ColorId = 10;
export const DEFAULT_COLOR: ColorId = COLOR_RED;

/** G-19: the layers of generated terrain, from the top down. */
export const TERRAIN_LAYER_COLORS: readonly ColorId[] = [
  COLOR_GRASS_GREEN,
  COLOR_BROWN,
  COLOR_GRAY,
  COLOR_DARK_GRAY,
];
/** G-19: rare spots deep in the ground. */
export const TERRAIN_DEEP_SPOT_COLOR: ColorId = COLOR_TRANS_NEON_ORANGE;

export const isColorId = (value: unknown): value is ColorId =>
  typeof value === 'number' && Number.isInteger(value) && value >= 0 && value < COLORS.length;

export const colorOf = (id: ColorId): BrickColor => {
  const found = COLORS[id];
  if (!found) throw new RangeError(`Unknown color id ${id}`);
  return found;
};

export const isTransparent = (id: ColorId): boolean => colorOf(id).alpha < 1;
