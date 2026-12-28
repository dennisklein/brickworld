//! G-05: where a new object goes. It appears in front of the player, at a distance where
//! the player sees all of it. It is level and on the stud grid, and its nose points away
//! from the player. If something is in the way, it appears higher.

use brick_core::body::{Body, LevelPose, nearest_quarter};
use brick_core::camera::{CameraPlace, CameraPose, FLIGHT_MAX_Y, FLIGHT_MIN_Y};
use brick_core::game::Game;
use brick_core::snap::{SnapContext, SnapEngine, SnapSpace};
use brick_core::world::{Frame, GameObject};

/// The object is not farther above or below the player than this angle. Thus it does not
/// appear around a player who looks straight down at the ground.
const STEEPEST: f64 = std::f64::consts::FRAC_PI_4;
/// Something nearer to the camera than this contains the camera.
const INSIDE: f64 = 0.001;

/// OBJ-09: makes an object from the studio build. The place must be the world, because
/// its rules for the reach apply. `None` if the studio is empty.
///
/// The camera of the world stays where it is. It turns to the middle of the object, so
/// that the player can take control of it immediately. Usually this turn is very small.
pub fn spawn(game: &mut Game) -> Option<GameObject> {
    let body = Body::of_frame(&game.world, &game.pack, Frame::Studio)?;
    let camera = game.camera.stored_pose(CameraPlace::World);
    let reach = game.reach();
    let ctx = SnapContext { world: &game.world, pack: &game.pack, terrain: &*game.terrain };

    // The crosshair is on this point of the body. The distance is level, so the player
    // also sees all of the object when it goes up.
    let middle = body.solid_point();
    let distance = body.view_distance(middle);
    let level = CameraPose { pitch: 0.0, ..camera };
    let mut target = level.aim_ray().at(distance);
    target.y += distance * camera.pitch.clamp(-STEEPEST, STEEPEST).tan();
    target.y = target.y.clamp(FLIGHT_MIN_Y, FLIGHT_MAX_Y);
    let front = game.world.studio_front();
    let start = body.level_pose(middle, target, (nearest_quarter(camera.yaw) + 4 - front) % 4);

    // True if something of the world is on the way to a point.
    let hidden = |snap: &mut dyn SnapEngine, view: &CameraPose, distance: f64| {
        let ray = view.aim_ray();
        ctx.terrain.raycast(&ray, distance).is_some()
            || snap.raycast(&ctx, &ray, distance, SnapSpace::World).is_some()
    };
    // A player who is in a hill or in a brick sees no place, so each one is good.
    let blind = hidden(&mut *game.snap, &camera, INSIDE);
    let visible = |snap: &mut dyn SnapEngine, pose: &LevelPose| {
        let sees = |view: &CameraPose| body.raycast(pose, &view.aim_ray());
        let view = view_of(&camera, &body, pose);
        blind || sees(&view).is_some_and(|t| t <= reach && !hidden(snap, &view, t))
    };
    let pose = body.raise_until_free(&ctx, &mut *game.snap, start, None, visible);

    let view = view_of(&camera, &body, &pose);
    let object = game.world.spawn_studio(pose.position(), pose.quat()).ok()?;
    game.camera.set_stored_pose(CameraPlace::World, view);
    Some(object)
}

/// The camera with the crosshair on the brick that is nearest to the middle of the body.
fn view_of(camera: &CameraPose, body: &Body, pose: &LevelPose) -> CameraPose {
    let way = pose.to_world(body.solid_point()) - camera.pos;
    let pitch = way.y.atan2(way.x.hypot(way.z));
    CameraPose { yaw: (-way.x).atan2(-way.z), pitch, ..*camera }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::tests::{CAMERA, GROUND, add, game};
    use brick_core::colors::ColorId;
    use brick_core::glam::{DVec3, IVec3};
    use brick_core::snap::AimHit;
    use brick_core::state::Place;
    use brick_core::terrain::{BlockEdit, BlockValue, CELL_SIZE, TerrainChangeReason};
    use brick_core::units::{FIELD_OF_VIEW_DEGREES, PLATE};
    use brick_core::world::ObjectId;

    /// Builds two bricks beside each other in the studio and goes to the world.
    fn build(game: &mut Game) {
        add(game, IVec3::new(20, 24, 0), Frame::Studio);
        add(game, IVec3::new(100, 24, 0), Frame::Studio);
        game.state.place = Place::World;
    }

    fn look(game: &mut Game, camera: CameraPose) {
        game.camera.set_stored_pose(CameraPlace::World, camera);
    }

    /// The object at the crosshair, as the key J finds it in the next frame.
    fn aimed(game: &mut Game) -> Option<ObjectId> {
        game.camera.set_pose(game.camera.stored_pose(CameraPlace::World));
        match game.aim() {
            Some(AimHit::Brick(hit)) => match hit.brick.frame {
                Frame::Object(id) => Some(id),
                _ => None,
            },
            _ => None,
        }
    }

    fn lowest(game: &Game, object: &GameObject) -> f64 {
        let body = Body::of_frame(&game.world, &game.pack, Frame::Object(object.id)).unwrap();
        // Both bricks are 24 high.
        object.to_world(body.center()).y - 12.0
    }

    fn assert_player_sees(game: &Game, object: &GameObject, corners: [DVec3; 2]) {
        let camera = game.camera.stored_pose(CameraPlace::World);
        for corner in corners {
            let way = object.to_world(corner) - camera.pos;
            let angle = way.angle_between(camera.direction()).to_degrees();
            assert!(angle < f64::from(FIELD_OF_VIEW_DEGREES / 2.0), "{angle}");
        }
    }

    #[test]
    fn obj_09_the_arrangement_of_the_bricks_does_not_change() {
        let mut game = game();
        build(&mut game);
        let before: Vec<_> = game.world.bricks().map(|b| (b.id, b.pos, b.rot)).collect();
        let object = spawn(&mut game).unwrap();
        let bricks = game.world.bricks_in(Frame::Object(object.id));
        assert_eq!(bricks.map(|b| (b.id, b.pos, b.rot)).collect::<Vec<_>>(), before);
        assert!(spawn(&mut game).is_none(), "the studio is empty");
    }

    #[test]
    fn g_05_the_object_is_level_on_the_grid_and_its_nose_points_away() {
        for front in 0..4 {
            for (yaw, nose) in [(0.3, DVec3::NEG_Z), (1.4, DVec3::NEG_X), (-2.9, DVec3::Z)] {
                let mut game = game();
                look(&mut game, CameraPose { yaw, ..CAMERA });
                build(&mut game);
                game.world.set_studio_front(front);
                let object = spawn(&mut game).unwrap();
                assert!(object.nose().distance(nose) < 1e-9, "{front} {yaw}: {}", object.nose());
                assert!((object.quat * DVec3::Y).distance(DVec3::Y) < 1e-9);
                assert_eq!(object.pos.as_ivec3() % CELL_SIZE, IVec3::ZERO);
                assert_eq!(aimed(&mut game), Some(object.id));
            }
        }
    }

    #[test]
    fn g_05_the_player_sees_all_of_the_object() {
        let mut game = game();
        build(&mut game);
        let object = spawn(&mut game).unwrap();
        let camera = game.camera.stored_pose(CameraPlace::World);
        assert_eq!(camera.pos, CAMERA.pos);
        let turn = camera.direction().angle_between(CAMERA.direction()).to_degrees();
        assert!(turn < 15.0, "the player continues to look ahead: {turn}");
        let corners = [DVec3::new(-20.0, 0.0, -20.0), DVec3::new(140.0, 24.0, 20.0)];
        assert_player_sees(&game, &object, corners);
    }

    #[test]
    fn g_05_a_player_who_looks_down_at_the_ground_gets_the_object_on_the_ground_ahead() {
        let mut game = game();
        let pos = DVec3::new(0.0, GROUND + 50.0, 0.0);
        look(&mut game, CameraPose { pos, yaw: 0.0, pitch: -1.5 });
        build(&mut game);
        let object = spawn(&mut game).unwrap();
        assert_eq!(lowest(&game, &object), GROUND);
        assert!(object.pos.z < -50.0);
        let corners = [DVec3::new(-20.0, 0.0, -20.0), DVec3::new(140.0, 24.0, 20.0)];
        assert_player_sees(&game, &object, corners);
        assert_eq!(aimed(&mut game), Some(object.id), "the camera turned to it");
        assert_eq!(game.camera.stored_pose(CameraPlace::World).pos, pos);
    }

    #[test]
    fn g_05_a_second_object_goes_above_the_first() {
        let mut game = game();
        build(&mut game);
        let first = spawn(&mut game).unwrap();
        build(&mut game);
        let second = spawn(&mut game).unwrap();
        assert_eq!(second.pos, first.pos + DVec3::Y * 24.0);
        assert_eq!(aimed(&mut game), Some(second.id));
    }

    #[test]
    fn g_05_a_brick_or_a_wall_in_front_moves_the_object_up_until_the_player_sees_it() {
        let mut game = game();
        build(&mut game);
        let free = spawn(&mut game).unwrap();
        game.world.remove_object(free.id).unwrap();
        // A wall between the player and the place, 60 plates higher than the player.
        let wall = (CAMERA.pos / CELL_SIZE.as_dvec3()).as_ivec3() - IVec3::Z * 4;
        let cells = (-20..20).flat_map(|x| (-60..60).map(move |y| wall + IVec3::new(x, y, 0)));
        let value = BlockValue::new(ColorId::GRAY, false);
        let edits: Vec<_> = cells.map(|cell| BlockEdit { cell, value }).collect();
        game.terrain.set_blocks(&edits, TerrainChangeReason::Place);
        build(&mut game);
        let object = spawn(&mut game).unwrap();
        assert!(object.pos.y > free.pos.y + f64::from(60 * PLATE), "{}", object.pos);
        assert_eq!(aimed(&mut game), Some(object.id));
        let ctx = game.snap_context();
        let body = Body::of_frame(ctx.world, ctx.pack, Frame::Object(object.id)).unwrap();
        assert!(object.to_world(body.center()).y < FLIGHT_MAX_Y);
    }

    #[test]
    fn g_05_a_player_inside_a_hill_gets_the_object_at_the_lowest_free_place() {
        let mut game = game();
        look(&mut game, CameraPose { pos: DVec3::new(0.0, GROUND - 200.0, 0.0), ..CAMERA });
        build(&mut game);
        let object = spawn(&mut game).unwrap();
        assert_eq!(lowest(&game, &object), GROUND);
    }

    #[test]
    fn g_05_the_crosshair_is_on_a_brick_also_when_the_middle_is_empty() {
        let mut game = game();
        add(&mut game, IVec3::new(-200, 24, 0), Frame::Studio);
        add(&mut game, IVec3::new(200, 24, 0), Frame::Studio);
        game.state.place = Place::World;
        let object = spawn(&mut game).unwrap();
        assert_eq!(aimed(&mut game), Some(object.id));
        assert_player_sees(&game, &object, [DVec3::new(-240.0, 0.0, -20.0), DVec3::X * 240.0]);
    }
}
