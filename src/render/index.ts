/**
 * STUB. The thread "Rendering" replaces this file with the real module.
 * Keep the exported names and their types: src/app/main.ts imports them.
 *
 * This stub proves that the page gets a WebGPU or WebGL 2 renderer (B-07). It draws
 * each brick and each terrain chunk as a plain mesh, so other threads can see their
 * work. It has no plastic look, no shadows, no sky, no instancing, no terrain studs,
 * no fixed tint colors and no ghost.
 */
import {
  AmbientLight,
  BufferAttribute,
  BufferGeometry,
  Color,
  DirectionalLight,
  Group,
  Mesh,
  MeshStandardMaterial,
  PerspectiveCamera,
  Quaternion,
  Scene,
  WebGPURenderer,
} from 'three/webgpu';
import { COLORS, colorOf } from '@core/colors';
import type { RenderDeps } from '@core/game';
import type { PartId } from '@core/pack';
import type { RenderHost, TerrainChunkMesh } from '@core/render';
import { rotToQuat } from '@core/rot';
import { FIELD_OF_VIEW_DEGREES, STUD } from '@core/units';
import { type Brick, FRAME_STUDIO } from '@core/world';

const SKY = { world: 0x7db4e6, studio: 0x05070d };

export const createRenderer = async (deps: RenderDeps): Promise<RenderHost> => {
  const { store, world, pack, camera: rig, canvas } = deps;
  const renderer = new WebGPURenderer({ canvas, antialias: true });
  await renderer.init();
  const backend = (renderer.backend as { isWebGPUBackend?: boolean }).isWebGPUBackend
    ? 'webgpu'
    : 'webgl2';

  const scene = new Scene();
  scene.background = new Color(SKY.world);
  const sun = new DirectionalLight(0xffffff, 2.5);
  sun.position.set(0.4, 1, 0.3);
  scene.add(new AmbientLight(0xffffff, 1.2), sun);
  const overlay = new Group();
  const brickGroup = new Group();
  const terrainGroup = new Group();
  scene.add(overlay, brickGroup, terrainGroup);
  const camera = new PerspectiveCamera(FIELD_OF_VIEW_DEGREES, 1, STUD / 4, 600 * STUD);
  camera.rotation.order = 'YXZ';

  const materials = COLORS.map(
    (c) =>
      new MeshStandardMaterial({
        color: c.rgb,
        roughness: 0.35,
        transparent: c.alpha < 1,
        opacity: c.alpha,
      }),
  );
  const geometries = new Map<PartId, BufferGeometry>();
  const geometryOf = (part: PartId): BufferGeometry => {
    let geometry = geometries.get(part);
    if (!geometry) {
      const data = pack.geometry(part, 0);
      geometry = new BufferGeometry();
      geometry.setAttribute('position', new BufferAttribute(data.positions, 3));
      geometry.setAttribute('normal', new BufferAttribute(data.normals, 3));
      geometry.setIndex(new BufferAttribute(data.indices, 1));
      geometries.set(part, geometry);
    }
    return geometry;
  };

  const inStudio = (): boolean => store.get().place === 'studio';
  const meshes = new Map<number, Mesh>();
  const place = (brick: Brick): void => {
    if (!pack.has(brick.part)) return;
    const mesh = meshes.get(brick.id) ?? new Mesh(geometryOf(brick.part));
    mesh.material = materials[brick.color]!;
    mesh.position.set(...world.frameToWorld(brick.frame, brick.pos));
    mesh.quaternion.set(...rotToQuat(brick.rot));
    const object = world.object(brick.frame);
    if (object) mesh.quaternion.premultiply(new Quaternion(...object.quat));
    mesh.visible = (brick.frame === FRAME_STUDIO) === inStudio();
    meshes.set(brick.id, mesh);
    brickGroup.add(mesh);
  };
  const remove = (brick: Brick): void => {
    const mesh = meshes.get(brick.id);
    if (mesh) brickGroup.remove(mesh);
    meshes.delete(brick.id);
  };
  const rebuild = (): void => {
    brickGroup.clear();
    meshes.clear();
    for (const brick of world.bricks()) place(brick);
  };
  world.events.on('brickAdded', place);
  world.events.on('brickPainted', ({ brick }) => place(brick));
  world.events.on('brickRemoved', ({ brick }) => remove(brick));
  world.events.on('objectSpawned', ({ bricks }) => bricks.forEach(place));
  world.events.on('objectMoved', (object) => [...world.bricksIn(object.id)].forEach(place));
  world.events.on('loaded', rebuild);
  rebuild();

  const chunks = new Map<string, Mesh>();
  const terrainMaterial = new MeshStandardMaterial({ vertexColors: true, roughness: 0.5 });
  const setTerrainChunk = (key: string, data: TerrainChunkMesh | null): void => {
    const old = chunks.get(key);
    if (old) {
      terrainGroup.remove(old);
      old.geometry.dispose();
      chunks.delete(key);
    }
    if (!data) return;
    const geometry = new BufferGeometry();
    const colors = new Float32Array(data.colors.length * 3);
    data.colors.forEach((id, i) => new Color(colorOf(id).rgb).toArray(colors, i * 3));
    geometry.setAttribute('position', new BufferAttribute(data.positions, 3));
    geometry.setAttribute('normal', new BufferAttribute(new Float32Array(data.normals), 3));
    geometry.setAttribute('color', new BufferAttribute(colors, 3));
    geometry.setIndex(new BufferAttribute(data.indices, 1));
    const mesh = new Mesh(geometry, terrainMaterial);
    mesh.position.set(...data.origin);
    chunks.set(key, mesh);
    terrainGroup.add(mesh);
  };

  store.subscribe((state, previous) => {
    if ((state.place === 'studio') === (previous.place === 'studio')) return;
    scene.background = new Color(inStudio() ? SKY.studio : SKY.world);
    terrainGroup.visible = !inStudio();
    for (const brick of world.bricks()) place(brick);
  });

  let fps = 0;
  return {
    backend,
    scene,
    camera,
    overlay,
    setTerrainChunk,
    setGhost: () => {},
    render: (dt) => {
      const width = canvas.clientWidth;
      const height = canvas.clientHeight;
      if (canvas.width !== width || canvas.height !== height) {
        renderer.setSize(width, height, false);
        camera.aspect = width / Math.max(1, height);
        camera.updateProjectionMatrix();
      }
      const { pos, yaw, pitch } = rig.pose;
      camera.position.set(...pos);
      camera.rotation.set(pitch, yaw, 0);
      if (dt > 0) fps += (1 / dt - fps) * 0.05;
      renderer.render(scene, camera);
    },
    get fps() {
      return fps;
    },
  };
};
