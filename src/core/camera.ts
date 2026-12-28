/**
 * The camera contract. src/camera implements it.
 *
 * The rig has one fly camera for the world (CAM-01) and one for the studio (OBJ-03).
 * It moves the camera of the active place from the input, and it does nothing during
 * remote control: there the remote control module sets the pose each frame (REM-03).
 */
import type { Ray, Vec3 } from './math';
import { FLIGHT_MARGIN_PLATES, PLATE, WORLD_HEIGHT_PLATES } from './units';

export interface CameraPose {
  readonly pos: Vec3;
  /** Radians. 0 looks along -Z. Positive turns to the left. */
  readonly yaw: number;
  /** Radians. 0 is level. Positive looks up. CAM-03 limits it. */
  readonly pitch: number;
}

/** The unit vector along which a pose looks. */
export const directionOfPose = (pose: Pick<CameraPose, 'yaw' | 'pitch'>): Vec3 => {
  const level = Math.cos(pose.pitch);
  return [-Math.sin(pose.yaw) * level, Math.sin(pose.pitch), -Math.cos(pose.yaw) * level];
};

/** G-17: the lowest and highest y of the camera and of objects, in LDU. */
export const FLIGHT_MIN_Y = -FLIGHT_MARGIN_PLATES * PLATE;
export const FLIGHT_MAX_Y = (WORLD_HEIGHT_PLATES + FLIGHT_MARGIN_PLATES) * PLATE;

export interface CameraRig {
  /** The pose that the renderer uses now. */
  readonly pose: CameraPose;
  /** Sets the pose that the renderer uses now. It does not change a stored pose. */
  setPose(pose: CameraPose): void;
  /** The ray through the crosshair at the screen center. */
  aimRay(): Ray;
  /**
   * The fly camera of a place. The save file keeps these (G-28). After remote
   * control, the rig shows the stored world pose again (REM-09).
   */
  storedPose(place: 'world' | 'studio'): CameraPose;
  setStoredPose(place: 'world' | 'studio', pose: CameraPose): void;
  /** Each frame, before the renderer. `dt` is in seconds. */
  update(dt: number): void;
}
