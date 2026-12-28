/**
 * STUB. The thread "Camera and UI" replaces this file with the real module.
 * Keep the exported names and their types: src/app/main.ts imports them.
 */
import { type CameraPose, type CameraRig, directionOfPose } from '@core/camera';
import type { CameraDeps } from '@core/game';

/** A camera that stays at the start point and looks a little down. */
export const createCameraRig = ({ terrain }: CameraDeps): CameraRig => {
  const start: CameraPose = { pos: terrain.startPoint, yaw: 0, pitch: -0.35 };
  const stored = { world: start, studio: start };
  let pose = start;
  return {
    get pose() {
      return pose;
    },
    setPose: (next) => {
      pose = next;
    },
    aimRay: () => ({ origin: pose.pos, dir: directionOfPose(pose) }),
    storedPose: (place) => stored[place],
    setStoredPose: (place, next) => {
      stored[place] = next;
    },
    update: () => {},
  };
};
