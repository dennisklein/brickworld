/**
 * Fixture bricks: simple shapes that this code makes, so tests and dev mode have a
 * brick pack before the real one exists.
 *
 * They are NOT LDraw models and they never go into the game (GEN-02: no placeholder
 * cubes). The production build does not contain this folder. ESLint and the
 * end-to-end test examine that. Their ids start with "fixture:".
 */
import type { Aabb, Vec3 } from '@core/math';
import {
  type BrickDef,
  type BrickFamily,
  type BrickGeometry,
  type BrickPack,
  type Connector,
  type Lod,
  type PartId,
} from '@core/pack';
import { AXIS_NY, AXIS_PY, AXIS_PZ, type Axis } from '@core/rot';
import { BRICK, HALF_STUD, PLATE, STUD, STUD_HEIGHT, STUD_RADIUS } from '@core/units';

export const FIXTURE = {
  brick1x1: 'fixture:brick-1x1',
  brick1x2: 'fixture:brick-1x2',
  brick2x2: 'fixture:brick-2x2',
  brick2x4: 'fixture:brick-2x4',
  plate1x2: 'fixture:plate-1x2',
  plate2x2: 'fixture:plate-2x2',
  plate2x4: 'fixture:plate-2x4',
  /** No studs. Its top has a white stripe with a fixed color (COL-07). */
  tile1x2: 'fixture:tile-1x2',
  /** One stud at the center of its top: half a stud off the grid. */
  jumper1x2: 'fixture:jumper-1x2',
  /** Its underside is one tube: it fits on one stud or between four studs (SNP-05). */
  round1x1: 'fixture:round-1x1',
  /** A stud on top and a stud on its +Z side (SNP-03). */
  sideStud1x1: 'fixture:side-stud-1x1',
} as const;

interface Spec {
  readonly id: PartId;
  readonly name: string;
  readonly family: BrickFamily;
  /** Studs, studs, LDU. */
  readonly width: number;
  readonly depth: number;
  readonly height: number;
  readonly studs?: 'all' | 'none' | 'center';
  readonly underside?: 'sockets' | 'tube';
  readonly sideStud?: boolean;
  readonly stripe?: boolean;
}

const SPECS: readonly Spec[] = [
  {
    id: FIXTURE.brick1x1,
    name: 'Fixture brick 1 x 1',
    family: 'brick',
    width: 1,
    depth: 1,
    height: BRICK,
  },
  {
    id: FIXTURE.brick1x2,
    name: 'Fixture brick 1 x 2',
    family: 'brick',
    width: 2,
    depth: 1,
    height: BRICK,
  },
  {
    id: FIXTURE.brick2x2,
    name: 'Fixture brick 2 x 2',
    family: 'brick',
    width: 2,
    depth: 2,
    height: BRICK,
  },
  {
    id: FIXTURE.brick2x4,
    name: 'Fixture brick 2 x 4',
    family: 'brick',
    width: 4,
    depth: 2,
    height: BRICK,
  },
  {
    id: FIXTURE.plate1x2,
    name: 'Fixture plate 1 x 2',
    family: 'plate',
    width: 2,
    depth: 1,
    height: PLATE,
  },
  {
    id: FIXTURE.plate2x2,
    name: 'Fixture plate 2 x 2',
    family: 'plate',
    width: 2,
    depth: 2,
    height: PLATE,
  },
  {
    id: FIXTURE.plate2x4,
    name: 'Fixture plate 2 x 4',
    family: 'plate',
    width: 4,
    depth: 2,
    height: PLATE,
  },
  {
    id: FIXTURE.tile1x2,
    name: 'Fixture tile 1 x 2 with stripe',
    family: 'printed-tile',
    width: 2,
    depth: 1,
    height: PLATE,
    studs: 'none',
    stripe: true,
  },
  {
    id: FIXTURE.jumper1x2,
    name: 'Fixture jumper plate 1 x 2',
    family: 'jumper',
    width: 2,
    depth: 1,
    height: PLATE,
    studs: 'center',
  },
  {
    id: FIXTURE.round1x1,
    name: 'Fixture round brick 1 x 1',
    family: 'round',
    width: 1,
    depth: 1,
    height: BRICK,
    underside: 'tube',
  },
  {
    id: FIXTURE.sideStud1x1,
    name: 'Fixture brick 1 x 1 with side stud',
    family: 'side-stud',
    width: 1,
    depth: 1,
    height: BRICK,
    sideStud: true,
  },
];

/** Centers of the stud cells of a body with `count` studs along one axis. */
const cellCenters = (count: number): number[] =>
  Array.from({ length: count }, (_, i) => (i + 0.5 - count / 2) * STUD);

const connectorsOf = (spec: Spec): Connector[] => {
  const list: Connector[] = [];
  const xs = cellCenters(spec.width);
  const zs = cellCenters(spec.depth);
  if (spec.studs === 'center') list.push({ kind: 'stud', pos: [0, 0, 0], dir: AXIS_PY });
  else if (spec.studs !== 'none') {
    for (const z of zs)
      for (const x of xs) list.push({ kind: 'stud', pos: [x, 0, z], dir: AXIS_PY });
  }
  if (spec.sideStud) list.push({ kind: 'stud', pos: [0, -14, HALF_STUD], dir: AXIS_PZ });
  const bottom = -spec.height;
  for (const z of zs)
    for (const x of xs) list.push({ kind: 'socket', pos: [x, bottom, z], dir: AXIS_NY });
  if (spec.underside === 'tube') list.push({ kind: 'tube', pos: [0, bottom, 0], dir: AXIS_NY });
  // A body of 2 x 2 or larger has a tube between each four sockets. A stud fits in its hole.
  for (const z of zs.slice(1)) {
    for (const x of xs.slice(1)) {
      const pos: Vec3 = [x - HALF_STUD, bottom, z - HALF_STUD];
      list.push({ kind: 'tube', pos, dir: AXIS_NY }, { kind: 'socket', pos, dir: AXIS_NY });
    }
  }
  return list;
};

class MeshBuilder {
  readonly positions: number[] = [];
  readonly normals: number[] = [];
  readonly tints: number[] = [];
  readonly indices: number[] = [];

  /** A flat polygon. The points go counter-clockwise when you look against the normal. */
  face(points: readonly Vec3[], normal: Vec3, tint: readonly number[] = [0, 0, 0, 0]): void {
    const first = this.positions.length / 3;
    for (const point of points) {
      this.positions.push(...point);
      this.normals.push(...normal);
      this.tints.push(...tint);
    }
    for (let i = 1; i < points.length - 1; i++) this.indices.push(first, first + i, first + i + 1);
  }

  box({ min, max }: Aabb): void {
    const [x0, y0, z0] = min;
    const [x1, y1, z1] = max;
    this.face(
      [
        [x1, y0, z1],
        [x1, y0, z0],
        [x1, y1, z0],
        [x1, y1, z1],
      ],
      [1, 0, 0],
    );
    this.face(
      [
        [x0, y0, z0],
        [x0, y0, z1],
        [x0, y1, z1],
        [x0, y1, z0],
      ],
      [-1, 0, 0],
    );
    this.face(
      [
        [x0, y1, z1],
        [x1, y1, z1],
        [x1, y1, z0],
        [x0, y1, z0],
      ],
      [0, 1, 0],
    );
    this.face(
      [
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y0, z1],
        [x0, y0, z1],
      ],
      [0, -1, 0],
    );
    this.face(
      [
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
      ],
      [0, 0, 1],
    );
    this.face(
      [
        [x1, y0, z0],
        [x0, y0, z0],
        [x0, y1, z0],
        [x1, y1, z0],
      ],
      [0, 0, -1],
    );
  }

  /** A stud with its base center at `base`. `dir` is +Y or +Z. */
  stud(base: Vec3, dir: Axis): void {
    const sides = 16;
    const point = (angle: number, out: number): Vec3 => {
      const a = Math.cos(angle) * STUD_RADIUS;
      const b = Math.sin(angle) * STUD_RADIUS;
      return dir === AXIS_PY
        ? [base[0] + a, base[1] + out, base[2] - b]
        : [base[0] + a, base[1] + b, base[2] + out];
    };
    const normalOf = (angle: number): Vec3 =>
      dir === AXIS_PY
        ? [Math.cos(angle), 0, -Math.sin(angle)]
        : [Math.cos(angle), Math.sin(angle), 0];
    const top: Vec3[] = [];
    for (let i = 0; i < sides; i++) {
      const a0 = (i / sides) * Math.PI * 2;
      const a1 = ((i + 1) / sides) * Math.PI * 2;
      top.push(point(a0, STUD_HEIGHT));
      this.face(
        [point(a0, 0), point(a1, 0), point(a1, STUD_HEIGHT), point(a0, STUD_HEIGHT)],
        normalOf((a0 + a1) / 2),
      );
    }
    this.face(top, dir === AXIS_PY ? [0, 1, 0] : [0, 0, 1]);
  }

  build(): BrickGeometry {
    return {
      positions: new Float32Array(this.positions),
      normals: new Float32Array(this.normals),
      tints: new Uint8Array(this.tints),
      indices: new Uint16Array(this.indices),
    };
  }
}

const bodyOf = (spec: Spec): Aabb => ({
  min: [(-spec.width * STUD) / 2, -spec.height, (-spec.depth * STUD) / 2],
  max: [(spec.width * STUD) / 2, 0, (spec.depth * STUD) / 2],
});

const meshOf = (spec: Spec, connectors: readonly Connector[], lod: Lod): BrickGeometry => {
  const mesh = new MeshBuilder();
  const body = bodyOf(spec);
  mesh.box(body);
  if (spec.stripe) {
    const y = 0.05;
    mesh.face(
      [
        [-12, y, 4],
        [12, y, 4],
        [12, y, -4],
        [-12, y, -4],
      ],
      [0, 1, 0],
      [244, 244, 244, 255],
    );
  }
  // The simple shape for far away has no studs (VIS-07).
  if (lod === 0) {
    for (const connector of connectors) {
      if (connector.kind === 'stud') mesh.stud(connector.pos, connector.dir);
    }
  }
  return mesh.build();
};

/** A brick pack with the fixture bricks. Each call makes a new one. */
export const createFixturePack = (): BrickPack => {
  const bricks: BrickDef[] = [];
  const meshes = new Map<PartId, readonly [BrickGeometry, BrickGeometry]>();
  for (const spec of SPECS) {
    const connectors = connectorsOf(spec);
    const body = bodyOf(spec);
    const hasTopStud = connectors.some((c) => c.kind === 'stud' && c.dir === AXIS_PY);
    bricks.push({
      id: spec.id,
      name: spec.name,
      family: spec.family,
      size: { width: spec.width, depth: spec.depth, height: spec.height / PLATE },
      bounds: {
        min: body.min,
        max: [
          body.max[0],
          hasTopStud ? STUD_HEIGHT : spec.stripe ? 0.05 : 0,
          body.max[2] + (spec.sideStud ? STUD_HEIGHT : 0),
        ],
      },
      collision: [body],
      connectors,
    });
    meshes.set(spec.id, [meshOf(spec, connectors, 0), meshOf(spec, connectors, 1)]);
  }
  const byId = new Map(bricks.map((def) => [def.id, def]));
  const brick = (id: PartId): BrickDef => {
    const def = byId.get(id);
    if (!def) throw new Error(`Unknown part ${id}`);
    return def;
  };
  return {
    bricks,
    brick,
    has: (id) => byId.has(id),
    geometry: (id, lod) => meshes.get(brick(id).id)![lod],
    thumbnail: () => null,
    credits: [],
  };
};
