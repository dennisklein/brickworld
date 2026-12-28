/**
 * The brick and object model, and the store that holds it.
 *
 * BRICK. One piece from the catalog (also a plate, a slope or a tree) with a part id,
 * a color and a pose. The pose is an integer position in LDU and a `Rot`.
 *
 * FRAME. The space in which a brick has its pose. There are three types:
 *   FRAME_WORLD   the world. Frame space is world space.
 *   FRAME_STUDIO  the build in the studio (OBJ-02). It is a separate space.
 *   an ObjectId   an object. `GameObject` gives the pose of its frame in the world.
 * Poses are exact in each frame. Only the pose of an object has fractions, so an
 * object can fly at any angle (C-03) and its bricks stay exactly connected.
 *
 * OBJECT. A group of bricks that moves as one unit (OBJ-01). Only a spawn from the
 * studio makes one (NON-08). Bricks can join it later (C-03).
 *
 * SCENERY. Generated bricks such as trees (WLD-04). They are usual bricks (G-20) with
 * a `scenery` key. The terrain module adds them when it loads a chunk and unloads them
 * with the chunk. The store keeps which ones the player deleted or painted (WLD-05).
 *
 * TERRAIN is not in this store. See terrain.ts.
 *
 * The store is the single owner of this data. All modules change it only through the
 * methods below and listen to `events`.
 */
import { type ColorId, isColorId } from './colors';
import { Emitter } from './events';
import { type Quat, type Vec3, add, rotateByQuat } from './math';
import type { PartId } from './pack';
import { ROT_COUNT, type Rot } from './rot';

export type BrickId = number;
export type ObjectId = number;
export type FrameId = number;
export const FRAME_WORLD: FrameId = 0;
export const FRAME_STUDIO: FrameId = -1;
export const isObjectFrame = (frame: FrameId): boolean => frame > 0;

export interface Brick {
  readonly id: BrickId;
  readonly part: PartId;
  readonly color: ColorId;
  /** Position of the brick origin in its frame. Integers, in LDU. */
  readonly pos: Vec3;
  readonly rot: Rot;
  readonly frame: FrameId;
  /** Only for scenery: a key that is the same each time the chunk loads. */
  readonly scenery?: string;
}
export type BrickInit = Omit<Brick, 'id' | 'scenery'>;

export type QuarterTurns = 0 | 1 | 2 | 3;

export interface GameObject {
  readonly id: ObjectId;
  /** Pose of the object frame in the world: world = pos + quat * local. */
  readonly pos: Vec3;
  readonly quat: Quat;
  /**
   * G-04: the nose of the object. It points along the local -Z axis, turned by this
   * number of quarter turns about the local +Y axis.
   */
  readonly front: QuarterTurns;
}

/** Why a brick went away. Only 'delete' is an action of the player on one brick. */
export type RemoveReason = 'delete' | 'unload' | 'object' | 'discard';

export interface WorldEvents {
  brickAdded: Brick;
  brickRemoved: { readonly brick: Brick; readonly reason: RemoveReason };
  brickPainted: { readonly brick: Brick; readonly previous: ColorId };
  /** OBJ-09: the studio build became this object. The bricks have a new frame. */
  objectSpawned: { readonly object: GameObject; readonly bricks: readonly Brick[] };
  objectMoved: GameObject;
  /** Comes after the `brickRemoved` events of its bricks. */
  objectRemoved: GameObject;
  studioFrontChanged: QuarterTurns;
  /** `load` replaced all data. Listeners must build their own data again. */
  loaded: undefined;
  /** Comes after each change that the save file must keep. Not for scenery that loads. */
  changed: undefined;
}

/** The part of the save file that this store owns. Plain data. */
export interface WorldSnapshot {
  readonly nextId: number;
  /** All bricks without scenery. */
  readonly bricks: readonly Brick[];
  readonly objects: readonly GameObject[];
  readonly studioFront: QuarterTurns;
  readonly scenery: {
    readonly removed: readonly string[];
    readonly painted: readonly (readonly [key: string, color: ColorId])[];
  };
}

const isIntVec = (v: Vec3): boolean => v.length === 3 && v.every(Number.isInteger);

export class World {
  readonly events = new Emitter<WorldEvents>();
  private readonly brickMap = new Map<BrickId, Brick>();
  private readonly frames = new Map<FrameId, Set<BrickId>>();
  private readonly objectMap = new Map<ObjectId, GameObject>();
  private readonly sceneryIds = new Map<string, BrickId>();
  private readonly sceneryRemoved = new Set<string>();
  private readonly sceneryPainted = new Map<string, ColorId>();
  private nextId = 1;
  private front: QuarterTurns = 0;

  // ---- Bricks ----

  /** Adds a brick of the player. The store does not examine connections or collisions. */
  addBrick(init: BrickInit): Brick {
    if (
      init.frame !== FRAME_WORLD &&
      init.frame !== FRAME_STUDIO &&
      !this.objectMap.has(init.frame)
    ) {
      throw new Error(`Unknown frame ${init.frame}`);
    }
    const brick = this.insert({ ...init, id: this.nextId++ });
    this.events.emit('brickAdded', brick);
    this.events.emit('changed', undefined);
    return brick;
  }

  /**
   * Adds a scenery brick to the world frame. It returns null if the player deleted
   * this brick before or if it is there already. A painted brick keeps its paint.
   */
  addScenery(key: string, init: Omit<BrickInit, 'frame'>): Brick | null {
    if (this.sceneryRemoved.has(key) || this.sceneryIds.has(key)) return null;
    const color = this.sceneryPainted.get(key) ?? init.color;
    const brick = this.insert({
      ...init,
      color,
      frame: FRAME_WORLD,
      id: this.nextId++,
      scenery: key,
    });
    this.sceneryIds.set(key, brick.id);
    this.events.emit('brickAdded', brick);
    return brick;
  }

  /** Takes a scenery brick out of memory when its chunk unloads. It can load again. */
  unloadScenery(id: BrickId): void {
    const brick = this.brickMap.get(id);
    if (!brick?.scenery) throw new Error(`Brick ${id} is not scenery`);
    this.drop(brick);
    this.events.emit('brickRemoved', { brick, reason: 'unload' });
  }

  /**
   * Deletes one brick (PRT-07, OBJ-11). Deleted scenery does not come back (WLD-05).
   * An object goes away with its last brick.
   */
  removeBrick(id: BrickId): Brick {
    const brick = this.require(id);
    this.drop(brick);
    if (brick.scenery) this.sceneryRemoved.add(brick.scenery);
    this.events.emit('brickRemoved', { brick, reason: 'delete' });
    const object = this.objectMap.get(brick.frame);
    if (object && this.frameSize(brick.frame) === 0) {
      this.objectMap.delete(object.id);
      this.events.emit('objectRemoved', object);
    }
    this.events.emit('changed', undefined);
    return brick;
  }

  /** COL-05. Painted scenery stays painted (WLD-05). */
  paintBrick(id: BrickId, color: ColorId): Brick {
    const previous = this.require(id);
    if (!isColorId(color)) throw new RangeError(`Unknown color id ${String(color)}`);
    if (previous.color === color) return previous;
    const brick: Brick = { ...previous, color };
    this.brickMap.set(id, brick);
    if (brick.scenery) this.sceneryPainted.set(brick.scenery, color);
    this.events.emit('brickPainted', { brick, previous: previous.color });
    this.events.emit('changed', undefined);
    return brick;
  }

  brick(id: BrickId): Brick | undefined {
    return this.brickMap.get(id);
  }

  bricks(): IterableIterator<Brick> {
    return this.brickMap.values();
  }

  *bricksIn(frame: FrameId): IterableIterator<Brick> {
    for (const id of this.frames.get(frame) ?? []) yield this.brickMap.get(id)!;
  }

  frameSize(frame: FrameId): number {
    return this.frames.get(frame)?.size ?? 0;
  }

  /** UI-07: the number of bricks of the player and of scenery bricks in memory. */
  get counts(): { readonly player: number; readonly scenery: number } {
    return { player: this.brickMap.size - this.sceneryIds.size, scenery: this.sceneryIds.size };
  }

  // ---- Objects ----

  /**
   * OBJ-09: makes an object from all bricks of the studio. The bricks keep their ids
   * and their poses, which are now poses in the object frame. The studio is then empty.
   */
  spawnStudio(pos: Vec3, quat: Quat): GameObject {
    const ids = [...(this.frames.get(FRAME_STUDIO) ?? [])];
    if (ids.length === 0) throw new Error('The studio has no bricks');
    const object: GameObject = { id: this.nextId++, pos, quat, front: this.front };
    this.objectMap.set(object.id, object);
    const bricks = ids.map((id) => {
      const brick: Brick = { ...this.brickMap.get(id)!, frame: object.id };
      this.brickMap.set(id, brick);
      return brick;
    });
    this.frames.delete(FRAME_STUDIO);
    this.frames.set(object.id, new Set(ids));
    this.events.emit('objectSpawned', { object, bricks });
    this.events.emit('changed', undefined);
    return object;
  }

  moveObject(id: ObjectId, pos: Vec3, quat: Quat): GameObject {
    const previous = this.objectMap.get(id);
    if (!previous) throw new Error(`Unknown object ${id}`);
    const object: GameObject = { ...previous, pos, quat };
    this.objectMap.set(id, object);
    this.events.emit('objectMoved', object);
    this.events.emit('changed', undefined);
    return object;
  }

  /** G-26: removes an object and all its bricks. */
  removeObject(id: ObjectId): void {
    const object = this.objectMap.get(id);
    if (!object) throw new Error(`Unknown object ${id}`);
    this.removeFrame(id, 'object');
    this.objectMap.delete(id);
    this.events.emit('objectRemoved', object);
    this.events.emit('changed', undefined);
  }

  object(id: ObjectId): GameObject | undefined {
    return this.objectMap.get(id);
  }

  objects(): IterableIterator<GameObject> {
    return this.objectMap.values();
  }

  /** A point of a frame in world space. The studio has no place in the world. */
  frameToWorld(frame: FrameId, point: Vec3): Vec3 {
    const object = this.objectMap.get(frame);
    return object ? add(object.pos, rotateByQuat(object.quat, point)) : point;
  }

  // ---- Studio ----

  get studioFront(): QuarterTurns {
    return this.front;
  }

  /** G-04: turns the arrow that shows the front of the build. */
  setStudioFront(front: QuarterTurns): void {
    if (front === this.front) return;
    this.front = front;
    this.events.emit('studioFrontChanged', front);
    this.events.emit('changed', undefined);
  }

  /** G-09: the Discard button empties the studio. */
  discardStudio(): void {
    this.removeFrame(FRAME_STUDIO, 'discard');
    this.setStudioFront(0);
    this.events.emit('changed', undefined);
  }

  // ---- Save ----

  snapshot(): WorldSnapshot {
    return {
      nextId: this.nextId,
      bricks: [...this.brickMap.values()].filter((brick) => !brick.scenery),
      objects: [...this.objectMap.values()],
      studioFront: this.front,
      scenery: { removed: [...this.sceneryRemoved], painted: [...this.sceneryPainted] },
    };
  }

  /** Replaces all data. Scenery in memory goes away. The terrain module adds it again. */
  load(snapshot: WorldSnapshot): void {
    this.brickMap.clear();
    this.frames.clear();
    this.objectMap.clear();
    this.sceneryIds.clear();
    this.sceneryRemoved.clear();
    this.sceneryPainted.clear();
    for (const object of snapshot.objects) this.objectMap.set(object.id, object);
    for (const brick of snapshot.bricks) {
      if (isObjectFrame(brick.frame) && !this.objectMap.has(brick.frame)) {
        throw new Error(`Brick ${brick.id} is in the unknown frame ${brick.frame}`);
      }
      this.insert(brick);
    }
    for (const key of snapshot.scenery.removed) this.sceneryRemoved.add(key);
    for (const [key, color] of snapshot.scenery.painted) this.sceneryPainted.set(key, color);
    const ids = [...this.brickMap.keys(), ...this.objectMap.keys()];
    this.nextId = Math.max(snapshot.nextId, 1 + Math.max(0, ...ids));
    this.front = snapshot.studioFront;
    this.events.emit('loaded', undefined);
  }

  // ---- Internal ----

  private require(id: BrickId): Brick {
    const brick = this.brickMap.get(id);
    if (!brick) throw new Error(`Unknown brick ${id}`);
    return brick;
  }

  private insert(brick: Brick): Brick {
    if (!isIntVec(brick.pos))
      throw new RangeError(`Brick position must be integers: ${brick.pos.join()}`);
    if (!Number.isInteger(brick.rot) || brick.rot < 0 || brick.rot >= ROT_COUNT) {
      throw new RangeError(`Unknown rot ${brick.rot}`);
    }
    if (!isColorId(brick.color)) throw new RangeError(`Unknown color id ${String(brick.color)}`);
    if (this.brickMap.has(brick.id)) throw new Error(`Brick id ${brick.id} is in use`);
    this.brickMap.set(brick.id, brick);
    let frame = this.frames.get(brick.frame);
    if (!frame) this.frames.set(brick.frame, (frame = new Set()));
    frame.add(brick.id);
    return brick;
  }

  private drop(brick: Brick): void {
    this.brickMap.delete(brick.id);
    this.frames.get(brick.frame)?.delete(brick.id);
    if (brick.scenery) this.sceneryIds.delete(brick.scenery);
  }

  private removeFrame(frame: FrameId, reason: RemoveReason): void {
    for (const brick of [...this.bricksIn(frame)]) {
      this.drop(brick);
      this.events.emit('brickRemoved', { brick, reason });
    }
    this.frames.delete(frame);
  }
}
