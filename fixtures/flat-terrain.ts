/**
 * A small `Terrain` for tests and dev mode: flat ground with the top of its highest
 * blocks at `groundPlates`, plus the changes of the player. It has no chunks and no
 * meshes. Its answers to `raycast`, `connectors` and `boxHitsTerrain` follow the
 * contract in src/core/terrain.ts, so tests of other modules can trust them.
 */
import { COLOR_GRASS_GREEN } from '@core/colors';
import { Emitter } from '@core/events';
import type { Aabb, Ray, Vec3 } from '@core/math';
import type { Connector } from '@core/pack';
import { AXIS_NY, AXIS_PY, type Axis } from '@core/rot';
import {
  BLOCK_EMPTY,
  type BlockEdit,
  type BlockValue,
  type Cell,
  type Terrain,
  type TerrainChangeReason,
  type TerrainEdits,
  type TerrainEvents,
  type TerrainHit,
  blockIsTile,
  cellBox,
  cellInWorld,
  cellIndexInChunk,
  cellOfPoint,
  cellStud,
  chunkKey,
  chunkOfCell,
  makeBlock,
} from '@core/terrain';
import { CHUNK_STUDS, GROUND_LEVEL_PLATES, PLATE, STUD } from '@core/units';

const SIZE: Vec3 = [STUD, PLATE, STUD];
const key = (cell: Cell): string => cell.join();

export class FlatTerrain implements Terrain {
  readonly events = new Emitter<TerrainEvents>();
  readonly chunkCount = 0;
  seed = 0;
  private readonly edits = new Map<string, { cell: Cell; value: BlockValue }>();

  constructor(readonly groundPlates = GROUND_LEVEL_PLATES) {}

  get startPoint(): Vec3 {
    return [STUD / 2, (this.groundPlates + 12) * PLATE, STUD / 2];
  }

  block(cell: Cell): BlockValue {
    if (!cellInWorld(cell)) return BLOCK_EMPTY;
    const edit = this.edits.get(key(cell));
    if (edit) return edit.value;
    return cell[1] < this.groundPlates ? makeBlock(COLOR_GRASS_GREEN) : BLOCK_EMPTY;
  }

  setBlocks(edits: readonly BlockEdit[], reason: TerrainChangeReason): void {
    if (edits.length === 0) return;
    const min = [Infinity, Infinity, Infinity];
    const max = [-Infinity, -Infinity, -Infinity];
    for (const { cell, value } of edits) {
      if (!cellInWorld(cell)) throw new RangeError(`Cell ${key(cell)} is outside the world`);
      this.edits.set(key(cell), { cell, value });
      const box = cellBox(cell);
      for (let i = 0; i < 3; i++) {
        min[i] = Math.min(min[i]!, box.min[i]!);
        max[i] = Math.max(max[i]!, box.max[i]!);
      }
    }
    const box = { min: min as unknown as Vec3, max: max as unknown as Vec3 };
    this.events.emit('changed', { reason, count: edits.length, box });
  }

  /** Steps from cell to cell along the ray (Amanatides and Woo). */
  raycast(ray: Ray, maxDistance: number): TerrainHit | null {
    const cell = [...cellOfPoint(ray.origin)] as [number, number, number];
    const step = ray.dir.map(Math.sign);
    // Distance along the ray to the next cell border on each axis, and between borders.
    const next = ray.dir.map((d, i) => {
      if (d === 0) return Infinity;
      const border = (cell[i]! + (d > 0 ? 1 : 0)) * SIZE[i]!;
      return (border - ray.origin[i]!) / d;
    });
    const delta = ray.dir.map((d, i) => (d === 0 ? Infinity : SIZE[i]! / Math.abs(d)));
    let distance = 0;
    let entered = -1;
    while (distance <= maxDistance) {
      if (entered >= 0 && this.block(cell) !== BLOCK_EMPTY) {
        const point = ray.origin.map((o, i) => o + ray.dir[i]! * distance) as unknown as Vec3;
        const face = (entered * 2 + (step[entered]! > 0 ? 1 : 0)) as Axis;
        return { cell: [...cell], face, point, distance };
      }
      entered = next.indexOf(Math.min(...next));
      if (next[entered] === Infinity) return null;
      distance = next[entered]!;
      next[entered]! += delta[entered]!;
      cell[entered]! += step[entered]!;
    }
    return null;
  }

  boxHitsTerrain(box: Aabb): boolean {
    for (const cell of this.cellsTouching(box, 0)) {
      if (this.block(cell) !== BLOCK_EMPTY) return true;
    }
    return false;
  }

  connectors(box: Aabb): Connector[] {
    const list: Connector[] = [];
    const within = (p: Vec3): boolean =>
      p.every((value, i) => value >= box.min[i]! && value <= box.max[i]!);
    for (const cell of this.cellsTouching(box, 1)) {
      const value = this.block(cell);
      if (value === BLOCK_EMPTY) continue;
      const [cx, cy, cz] = cell;
      const stud = cellStud(cell);
      if (!blockIsTile(value) && this.block([cx, cy + 1, cz]) === BLOCK_EMPTY && within(stud)) {
        list.push({ kind: 'stud', pos: stud, dir: AXIS_PY });
      }
      const socket: Vec3 = [stud[0], cy * PLATE, stud[2]];
      if (this.block([cx, cy - 1, cz]) === BLOCK_EMPTY && within(socket)) {
        list.push({ kind: 'socket', pos: socket, dir: AXIS_NY });
      }
    }
    return list;
  }

  update(): void {}

  exportEdits(): TerrainEdits {
    const chunks = new Map<string, { chunkX: number; chunkZ: number; cells: [number, number][] }>();
    for (const { cell, value } of this.edits.values()) {
      const [chunkX, chunkZ] = chunkOfCell(cell);
      const id = chunkKey(chunkX, chunkZ);
      if (!chunks.has(id)) chunks.set(id, { chunkX, chunkZ, cells: [] });
      chunks.get(id)!.cells.push([cellIndexInChunk(cell), value]);
    }
    return {
      chunks: [...chunks.values()].map(({ chunkX, chunkZ, cells }) => {
        cells.sort((a, b) => a[0] - b[0]);
        return {
          chunkX,
          chunkZ,
          indices: Uint32Array.from(cells, (entry) => entry[0]),
          values: Uint8Array.from(cells, (entry) => entry[1]),
        };
      }),
    };
  }

  reset(seed: number, edits: TerrainEdits): void {
    this.seed = seed;
    this.edits.clear();
    for (const chunk of edits.chunks) {
      chunk.indices.forEach((index, i) => {
        const cell: Cell = [
          chunk.chunkX * CHUNK_STUDS + (index % CHUNK_STUDS),
          Math.floor(index / (CHUNK_STUDS * CHUNK_STUDS)),
          chunk.chunkZ * CHUNK_STUDS + (Math.floor(index / CHUNK_STUDS) % CHUNK_STUDS),
        ];
        this.edits.set(key(cell), { cell, value: chunk.values[i]! });
      });
    }
    this.events.emit('reset', undefined);
  }

  /** The cells that share a volume with the box, grown by `margin` cells on each side. */
  private *cellsTouching(box: Aabb, margin: number): IterableIterator<Cell> {
    const lo = box.min.map((value, i) => Math.floor(value / SIZE[i]!) - margin);
    const hi = box.max.map((value, i) => Math.ceil(value / SIZE[i]!) - 1 + margin);
    for (let cy = lo[1]!; cy <= hi[1]!; cy++) {
      for (let cz = lo[2]!; cz <= hi[2]!; cz++) {
        for (let cx = lo[0]!; cx <= hi[0]!; cx++) yield [cx, cy, cz];
      }
    }
  }
}
