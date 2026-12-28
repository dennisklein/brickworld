use super::*;
use brick_core::camera::CameraPlace;
use brick_core::colors::ColorId;
use brick_core::glam::IVec3;
use brick_core::null::FixedCamera;
use brick_core::rot::Rot;
use brick_core::state::{PickerId, ToolId};
use brick_core::terrain::CELL_SIZE;
use brick_core::units::{FLY_SPEED_STUDS, PLATE, STUD};
use brick_core::world::BrickInit;
use brick_fixtures::{BoxSnap, FlatTerrain, fixture_pack};
use std::rc::Rc;

const FRAME: f64 = 1.0 / 60.0;
const GROUND: f64 = (FlatTerrain::GROUND * PLATE) as f64;
/// The camera is above the ground and looks along -Z.
const CAMERA: CameraPose =
    CameraPose { pos: DVec3::new(0.0, GROUND + 400.0, 600.0), yaw: 0.0, pitch: 0.0 };

fn add(game: &mut Game, pos: IVec3, frame: Frame) {
    let part = game.pack.find("fixture:brick-2x4").unwrap();
    let init = BrickInit { part, color: ColorId::RED, pos, rot: Rot::IDENTITY, frame };
    game.world.add_brick(init).unwrap();
}

/// A game with an object of two bricks. The crosshair is on it.
fn game() -> (Game, Control, ObjectId) {
    let mut game = Game::null(Rc::new(fixture_pack()));
    game.terrain = Box::new(FlatTerrain::new(1));
    game.snap = Box::new(BoxSnap);
    game.camera = Box::new(FixedCamera::new(CAMERA));
    game.state.pointer_locked = true;
    add(&mut game, IVec3::new(20, 24, 0), Frame::Studio);
    add(&mut game, IVec3::new(20, 48, 0), Frame::Studio);
    let pos = DVec3::new(-20.0, GROUND + 376.0, 0.0);
    let id = game.world.spawn_studio(pos, DQuat::IDENTITY).unwrap().id;
    (game, Control::default(), id)
}

fn step(game: &mut Game, control: &mut Control) {
    control.update(game, FRAME);
    game.input.end_frame();
}

fn tap(game: &mut Game, control: &mut Control, action: Action) {
    game.input.press(action);
    step(game, control);
    game.input.release(action);
}

fn seconds(game: &mut Game, control: &mut Control, seconds: f64) {
    for _ in 0..(seconds / FRAME).round() as u32 {
        step(game, control);
    }
}

fn taken() -> (Game, Control, ObjectId) {
    let (mut game, mut control, id) = game();
    tap(&mut game, &mut control, Action::Remote);
    assert_eq!(game.state.place, Place::Remote(id));
    (game, control, id)
}

fn center(game: &Game, id: ObjectId) -> DVec3 {
    let body = Body::of_frame(&game.world, &game.pack, Frame::Object(id)).unwrap();
    game.world.object(id).unwrap().to_world(body.center())
}

#[test]
fn rem_01_j_takes_the_object_at_the_crosshair_and_does_not_move_it() {
    let (mut game, mut control, id) = game();
    let before = *game.world.object(id).unwrap();
    tap(&mut game, &mut control, Action::Remote);
    seconds(&mut game, &mut control, 1.0);
    assert_eq!(game.state.place, Place::Remote(id));
    assert_eq!(*game.world.object(id).unwrap(), before);
}

#[test]
fn rem_01_j_needs_an_object_at_the_crosshair() {
    let (mut game, mut control, _) = game();
    // A brick of the world is in front of the object.
    add(&mut game, IVec3::new(0, GROUND as i32 + 408, 300), Frame::World);
    tap(&mut game, &mut control, Action::Remote);
    assert_eq!(game.state.place, Place::World);
    assert_eq!(game.tool_status.label.as_deref(), Some(NO_OBJECT));
    game.tool_status = Default::default();
    seconds(&mut game, &mut control, 2.0);
    game.tool_status = Default::default();
    step(&mut game, &mut control);
    assert_eq!(game.tool_status.label, None, "the text goes away");
}

#[test]
fn b_06_a_tab_that_cannot_build_does_not_control_objects() {
    let (mut game, mut control, _) = game();
    game.state.read_only = true;
    tap(&mut game, &mut control, Action::Remote);
    assert_eq!(game.state.place, Place::World);
    let (mut game, mut control, _) = taken();
    game.state.read_only = true;
    step(&mut game, &mut control);
    assert_eq!(game.state.place, Place::World);
}

#[test]
fn rem_03_the_camera_follows_the_object() {
    let (mut game, mut control, id) = taken();
    let distance = |game: &Game| game.camera.pose().pos.distance(center(game, id));
    let start = distance(&game);
    game.input.press(Action::MoveForward);
    seconds(&mut game, &mut control, 1.0);
    assert!((distance(&game) - start).abs() < 1e-6);
    assert!(game.camera.pose().pos.z > center(&game, id).z);
    // REM-09: the camera of the world stays where it was.
    assert_eq!(game.camera.stored_pose(CameraPlace::World), CAMERA);
}

#[test]
fn rem_04_the_other_keys_are_off() {
    let (mut game, mut control, id) = taken();
    game.state.press_tool(ToolId::Paint);
    game.state.toggle_picker(PickerId::Brick);
    game.state.toggle_studio();
    step(&mut game, &mut control);
    assert_eq!((game.state.tool, game.state.picker), (ToolId::Terrain, None));
    assert_eq!((game.state.place, game.state.active_tool()), (Place::Remote(id), None));
}

#[test]
fn rem_05_the_mouse_turns_the_object_around_its_center_without_roll() {
    let (mut game, mut control, id) = taken();
    let before = center(&game, id);
    game.input.look = (300.0, -200.0);
    step(&mut game, &mut control);
    let object = *game.world.object(id).unwrap();
    assert!(object.nose().x > 0.1 && object.nose().y > 0.1, "right and up: {}", object.nose());
    assert!((object.quat * DVec3::X).y.abs() < 1e-9, "the sides stay level");
    assert!(center(&game, id).distance(before) < 1e-9);
}

#[test]
fn rem_06_and_g_04_the_object_flies_along_its_nose() {
    for front in 0..4 {
        let (mut game, _, _) = game();
        add(&mut game, IVec3::new(0, 24, 0), Frame::Studio);
        game.world.set_studio_front(front);
        let id = game.world.spawn_studio(DVec3::Y * 1000.0, DQuat::IDENTITY).unwrap().id;
        let mut control = Control::default();
        assert!(game.state.enter_remote(id));
        step(&mut game, &mut control);
        let (start, nose) = (center(&game, id), game.world.object(id).unwrap().nose());
        game.input.press(Action::MoveForward);
        seconds(&mut game, &mut control, 1.0);
        let way = center(&game, id) - start;
        // REM-07: about 20 studs in a second.
        let full = FLY_SPEED_STUDS * f64::from(STUD);
        assert!(way.normalize().distance(nose) < 1e-9, "{way} {nose}");
        assert!(way.length() > 0.85 * full && way.length() < full, "{way}");
        assert!(game.world.object(id).unwrap().nose().distance(nose) < 1e-9);
    }
}

#[test]
fn rem_08_the_object_goes_into_the_ground_and_stays_there() {
    let (mut game, mut control, id) = taken();
    game.input.press(Action::MoveDown);
    seconds(&mut game, &mut control, 1.5);
    tap(&mut game, &mut control, Action::Remote);
    let left = center(&game, id);
    assert!(left.y < GROUND, "{left}");
    seconds(&mut game, &mut control, 1.0);
    assert_eq!(center(&game, id), left);
}

#[test]
fn rem_09_j_and_esc_release_the_object() {
    let (mut game, mut control, _) = taken();
    tap(&mut game, &mut control, Action::Remote);
    assert_eq!(game.state.place, Place::World);
    let (mut game, mut control, _) = taken();
    // The browser frees the mouse before the action comes.
    game.state.pointer_locked = false;
    tap(&mut game, &mut control, Action::Cancel);
    assert_eq!(game.state.place, Place::World);
}

#[test]
fn g_07_an_object_that_stands_still_makes_no_change_to_save() {
    let (mut game, mut control, _) = taken();
    game.input.look = (123.0, 45.0);
    game.input.press(Action::MoveForward);
    seconds(&mut game, &mut control, 0.5);
    game.input.release(Action::MoveForward);
    seconds(&mut game, &mut control, 2.0);
    let revision = game.world.revision();
    seconds(&mut game, &mut control, 1.0);
    assert_eq!(game.world.revision(), revision);
}

#[test]
fn g_26_holding_delete_for_one_second_removes_the_object() {
    let (mut game, mut control, id) = taken();
    game.input.press(Action::RemoveObject);
    seconds(&mut game, &mut control, 0.5);
    assert!(control.remove_progress() > 0.4);
    assert!(game.world.object(id).is_some());
    seconds(&mut game, &mut control, 0.6);
    assert_eq!((game.world.object(id), game.state.place), (None, Place::World));
    assert_eq!(game.world.bricks().count(), 0);
}

#[test]
fn g_27_g_parks_the_object_level_and_on_the_stud_grid() {
    let (mut game, mut control, id) = taken();
    game.input.look = (-650.0, 170.0);
    game.input.press(Action::MoveRight);
    seconds(&mut game, &mut control, 0.7);
    game.input.release(Action::MoveRight);
    let before = center(&game, id);
    tap(&mut game, &mut control, Action::Park);
    let object = *game.world.object(id).unwrap();
    assert!(object.nose().distance(DVec3::NEG_X) < 1e-9, "{}", object.nose());
    assert!((object.quat * DVec3::Y).distance(DVec3::Y) < 1e-9);
    assert_eq!(object.pos.as_ivec3() % CELL_SIZE, IVec3::ZERO);
    assert!(center(&game, id).distance(before) < 20.0);
    // It stands still and the player continues to control it.
    seconds(&mut game, &mut control, 1.0);
    assert_eq!(*game.world.object(id).unwrap(), object);
    assert_eq!(game.state.place, Place::Remote(id));
}

#[test]
fn g_27_a_parked_object_goes_on_top_of_what_is_in_the_way() {
    let (mut game, mut control, id) = taken();
    game.input.press(Action::MoveDown);
    seconds(&mut game, &mut control, 1.5);
    assert!(center(&game, id).y < GROUND);
    game.input.release(Action::MoveDown);
    tap(&mut game, &mut control, Action::Park);
    // Two bricks are 48 LDU high.
    assert!((center(&game, id).y - GROUND - 24.0).abs() < 1e-9);
}

#[test]
fn a_different_world_stops_the_remote_control() {
    let (mut game, mut control, id) = taken();
    // What `WorldSave::apply` does: the new world can have an object with the same id.
    let snapshot = game.world.snapshot();
    game.world.load(&snapshot).unwrap();
    game.state.place = Place::World;
    let before = *game.world.object(id).unwrap();
    game.input.press(Action::MoveForward);
    seconds(&mut game, &mut control, 0.5);
    assert_eq!(*game.world.object(id).unwrap(), before);
    // An object that does not exist cannot be controlled.
    assert!(game.state.enter_remote(ObjectId(999)));
    step(&mut game, &mut control);
    assert_eq!(game.state.place, Place::World);
}
