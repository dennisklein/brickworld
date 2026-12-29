//! The Brick tool, the snap engine and the bricks of the game together, as a player
//! uses them: where the ghost goes when the player aims from near and from far, and
//! what the label tells. These tests need no browser.

mod player;

use brick_core::glam::DVec3;
use brick_core::input::Action;
use brick_core::rot::{Axis, Rot};
use brick_core::snap::SnapMode;
use brick_core::units::{BRICK, PLATE, STUD};
use player::*;

/// A point on the flat ground, not on a stud.
fn on_ground() -> DVec3 {
    DVec3::new(207.0, f64::from(GROUND), 133.0)
}

/// A wall of 1 x 4 bricks, 8 studs long: its studs are at x = 10 to 150 and z = 10,
/// and its front face is at z = 20.
fn wall(player: &mut Player, layers: i32) {
    for layer in 1..=layers {
        for x in [40, 120] {
            player.put("3010", v(x, GROUND + layer * BRICK, 10), Rot::IDENTITY);
        }
    }
}

#[test]
fn snp_09_the_ghost_is_green_on_the_ground_from_each_distance() {
    let mut player = Player::flat();
    for id in ["3005", "3001", "3008", "3024", "3035"] {
        player.hold(id);
        for studs in [0.6, 1.0, 3.0, 8.0, 21.0, 60.0, 139.0] {
            for pitch in [-88.0, -50.0, -15.0, -5.0] {
                let seen = player.look_at(on_ground(), 37.0, pitch, studs);
                assert!(seen.green(), "{id} from {studs} studs, pitch {pitch}: {seen:?}");
                assert_eq!(seen.label, None);
            }
        }
    }
}

#[test]
fn snp_10_one_step_of_the_wheel_alone_has_no_effect() {
    let mut player = Player::flat();
    let ghost = player.look_at(on_ground(), 20.0, -35.0, 14.0);
    // The wheel moves a little, and the player does not see it. The ghost stays, and
    // a label tells for a moment what the wheel does.
    let after = player.wheel(-1);
    assert_eq!(player.snap_mode(), SnapMode::Auto);
    assert_eq!(after.ghost, ghost.ghost);
    assert_eq!(after.label.as_deref(), Some("Wheel: one more step sets the distance"));
    // The same when the wheel goes back, and for a step much later.
    player.wheel(1);
    assert_eq!(player.snap_mode(), SnapMode::Auto);
    (0..70).for_each(|_| drop(player.frame()));
    assert_eq!(player.frame(), ghost);
    player.wheel(1);
    assert_eq!(player.snap_mode(), SnapMode::Auto);
}

#[test]
fn snp_10_the_manual_distance_never_stops_the_placement_on_the_thing_at_the_crosshair() {
    let mut player = Player::flat();
    let ghost = player.look_at(on_ground(), 20.0, -35.0, 14.0);
    assert!(ghost.green());
    player.wheel(-2);
    assert_eq!(player.frame().label.as_deref(), Some("Distance 13.25 studs"));
    // The player looks at the result for some seconds.
    (0..130).for_each(|_| drop(player.frame()));
    let manual = player.snap_mode();
    assert!(matches!(manual, SnapMode::Manual { .. }));
    // Nearer to the target, the ghost stays on the ground.
    for studs in [13.0, 12.0, 11.0] {
        let seen = player.look_at(on_ground(), 20.0, -35.0, studs);
        assert_eq!((seen.ghost, &seen.label), (ghost.ghost, &None), "from {studs} studs");
    }
    // A little farther away, the ghost is in front of the ground at its distance, and
    // the label tells that distance.
    let far = player.look_at(on_ground(), 20.0, -35.0, 17.5);
    assert_eq!(far.label.as_deref(), Some("Distance 13.25 studs"));
    // The player turns to a target that is much farther away than the distance. No
    // connection is near the distance, so the brick goes on that target.
    let pose = player.game.camera.pose();
    let target = pose.pos + (on_ground() - pose.pos) * 3.0;
    let target = DVec3::new(target.x, f64::from(GROUND), target.z);
    let seen = player.look_from(pose.pos, target);
    assert!(seen.green() && seen.label.is_none(), "{seen:?}");
    assert!(seen.pos().as_dvec3().distance(target) < 2.0 * f64::from(STUD), "{seen:?}");
    // With nothing at the crosshair, the ghost is red in the air at the distance. The
    // label tells why, and what to do.
    let air = player.stand(pose.pos, pose.yaw, 0.3);
    let label = air.label.clone().unwrap_or_default();
    assert!(!air.green() && label.starts_with("No connection at 13.25 studs."), "{air:?}");
    assert!(label.ends_with("Middle click: automatic"), "{label}");
    // The distance stayed all the time, for the place where the player set it.
    assert_eq!(player.snap_mode(), manual);
    player.look_at(on_ground(), 20.0, -35.0, 17.5);
    // SNP-11: one input gives automatic snap again.
    let auto = player.action(Action::SnapAuto);
    assert!(auto.green() && auto.label.is_none());
    assert_eq!(player.click().map(|brick| brick.pos), Some(auto.pos()));
}

#[test]
fn snp_10_the_ghost_shows_a_step_of_the_distance_and_goes_back_to_the_target() {
    let mut player = Player::flat();
    let ghost = player.look_at(on_ground(), 20.0, -35.0, 30.0);
    // The player turns the wheel: the brick comes nearer, away from the ground.
    let stepped = player.wheel(-12);
    let label = stepped.label.clone().unwrap_or_default();
    assert!(!stepped.green() && label.starts_with("No connection at "), "{stepped:?}");
    // Nothing is there. Two seconds later the brick is on the ground again.
    (0..130).for_each(|_| drop(player.frame()));
    assert_eq!(player.frame(), ghost);
    // One step of the wheel alone has no effect again. The next step starts at the
    // brick that the player sees.
    assert_eq!(player.wheel(-1).ghost, ghost.ghost);
    let next = player.wheel(-1);
    assert_eq!(next.label.as_deref(), Some("Distance 29.25 studs"));
    assert!(next.green() && (next.pos() - ghost.pos()).abs().max_element() <= STUD, "{next:?}");
}

#[test]
fn snp_10_the_manual_distance_has_no_effect_at_the_next_place() {
    let mut player = Player::flat();
    player.look_at(on_ground(), 20.0, -35.0, 14.0);
    player.wheel(-2);
    assert!(matches!(player.snap_mode(), SnapMode::Manual { .. }));
    // The player flies away from the target, and to a different target.
    for (target, studs) in [(on_ground(), 30.0), (on_ground() + DVec3::X * 400.0, 9.0)] {
        let seen = player.look_at(target, 20.0, -35.0, studs);
        assert!(seen.green() && seen.label.is_none(), "{seen:?}");
        assert_eq!(player.snap_mode(), SnapMode::Auto);
    }
}

#[test]
fn snp_09_a_player_in_front_of_a_high_wall_builds_it_higher() {
    let mut player = Player::flat();
    wall(&mut player, 5);
    // The camera is lower than the wall, 12 studs in front of it.
    let eye = DVec3::new(80.0, f64::from(GROUND + 60), 260.0);
    for id in ["3005", "3010", "3001", "3024"] {
        player.hold(id);
        let height = player.game.pack.brick(player.game.state.part.unwrap()).collision[0];
        let height = (height.max.y - height.min.y).round() as i32;
        for layer in 5..8 {
            // The crosshair is on the face of the top brick, 10 LDU below its top.
            let top = GROUND + layer * BRICK;
            let seen = player.look_from(eye, DVec3::new(73.0, f64::from(top - 10), 20.0));
            assert!(seen.green(), "{id} on layer {layer}: {seen:?}");
            assert_eq!(seen.pos().y, top + height, "{id} goes on the top of layer {layer}");
            // The hand is never still: the ghost stays.
            for shake in [-2.0, 1.5, -0.7, 2.0] {
                let target = DVec3::new(73.0 + shake, f64::from(top - 10) - shake, 20.0);
                assert_eq!(player.look_from(eye, target).ghost, seen.ghost);
            }
            // The next layer of the wall, for the next turn of the loop.
            if layer < 7 {
                wall_layer(&mut player, layer + 1);
            }
        }
        // Remove the added layers.
        let added: Vec<_> = player
            .game
            .world
            .bricks()
            .filter(|brick| brick.pos.y > GROUND + 5 * BRICK)
            .map(|brick| brick.id)
            .collect();
        for id in added {
            player.game.world.remove_brick(id).unwrap();
        }
    }
}

fn wall_layer(player: &mut Player, layer: i32) {
    for x in [40, 120] {
        player.put("3010", v(x, GROUND + layer * BRICK, 10), Rot::IDENTITY);
    }
}

#[test]
fn snp_09_a_long_brick_goes_between_two_walls_from_each_point_between_them() {
    let mut player = Player::flat();
    // Two walls along z, 3 bricks high. The floor between them is 6 studs wide:
    // x = 20 to 140.
    for layer in 1..=3 {
        for x in [10, 150] {
            player.put("3008", v(x, GROUND + layer * BRICK, 40), Rot::about(Axis::PY, 1));
        }
    }
    let eye = DVec3::new(80.0, f64::from(GROUND + 300), 260.0);
    // A brick and a plate that are 6 studs long fit in one place only.
    for (id, height) in [("3009", BRICK), ("3795", PLATE)] {
        player.hold(id);
        for x in [23, 35, 60, 80, 105, 125, 137] {
            let seen = player.look_from(eye, DVec3::new(f64::from(x), f64::from(GROUND), 43.0));
            assert!(seen.green() && seen.label.is_none(), "{id} at x = {x}: {seen:?}");
            assert_eq!((seen.pos().x, seen.pos().y), (80, GROUND + height), "{id} at x = {x}");
        }
    }
    // A brick that is 8 studs long does not fit, and the label tells it.
    player.hold("3008");
    let seen = player.look_from(eye, DVec3::new(60.0, f64::from(GROUND), 43.0));
    assert_eq!((seen.green(), seen.label.as_deref()), (false, Some("Blocked")));
}

#[test]
fn prt_03_a_long_brick_stops_at_a_wall_and_is_not_blocked() {
    let mut player = Player::flat();
    wall(&mut player, 6);
    // A brick 1 x 8 that points at the wall. The crosshair is on the ground, less than
    // one stud in front of the wall.
    player.hold("3008");
    player.action(Action::RotateLeft);
    let eye = DVec3::new(80.0, f64::from(GROUND + 200), 300.0);
    for z in [22, 30, 45, 70] {
        let seen = player.look_from(eye, DVec3::new(83.0, f64::from(GROUND), f64::from(z)));
        // The end of the brick is at the front face of the wall.
        assert_eq!(seen.ghost, Some((true, v(90, GROUND + BRICK, 100))), "z = {z}");
    }
}

/// PRT-06: the label of a tilted brick that names these keys. B-08: the label has the
/// text on the keys of the keyboard of the player.
fn tilt_hint(player: &Player, keys: &[Action]) -> String {
    let keys: Vec<String> =
        keys.iter().map(|key| player.game.input_source.key_label(*key)).collect();
    format!("No connection. The brick is tilted: push {}", keys.join(" "))
}

#[test]
fn prt_06_one_push_of_an_arrow_key_makes_each_ghost_red_and_the_label_tells_the_way_back() {
    let aims = |player: &mut Player| -> Vec<Seen> {
        let ground =
            (0..10).map(|i| DVec3::new(70.0 + 11.0 * f64::from(i), f64::from(GROUND), 85.0));
        let brick = DVec3::new(200.0, f64::from(GROUND + BRICK), 100.0);
        let targets: Vec<DVec3> = ground.chain([brick]).collect();
        targets.into_iter().map(|target| player.look_at(target, 20.0, -35.0, 14.0)).collect()
    };
    for id in ["3024", "3005", "3001", "3020", "3008"] {
        for (tilt, back) in
            [(Action::TiltForward, Action::TiltBack), (Action::TiltBack, Action::TiltForward)]
        {
            let mut player = Player::flat();
            player.put("3001", v(200, GROUND + BRICK, 100), Rot::IDENTITY);
            player.hold(id);
            assert!(aims(&mut player).iter().all(Seen::green), "{id}");
            // The player wants to move with the arrow keys. The brick tilts, and it
            // connects in no place on the ground or on a brick.
            player.action(tilt);
            let hint = tilt_hint(&player, &[back]);
            for seen in aims(&mut player) {
                assert_eq!(seen.label.as_deref(), Some(hint.as_str()), "{id}");
            }
            // A turn after the tilt: the arrow key alone cannot put the brick upright.
            player.action(Action::RotateLeft);
            let hint = tilt_hint(&player, &[Action::RotateRight, back]);
            assert_eq!(aims(&mut player)[0].label.as_deref(), Some(hint.as_str()), "{id}");
            // The keys of the label are the way back.
            player.action(Action::RotateRight);
            player.action(back);
            assert!(aims(&mut player).iter().all(Seen::green), "{id}");
        }
    }
}

#[test]
fn prt_06_the_label_tells_the_tilt_only_where_the_upright_brick_connects() {
    let mut player = Player::flat();
    wall(&mut player, 8);
    let eye = DVec3::new(80.0, f64::from(GROUND + 60), 260.0);
    let face = DVec3::new(73.0, f64::from(GROUND + 4 * BRICK + 7), 20.0);
    let sky = DVec3::new(80.0, f64::from(GROUND + 400), 20.0);
    for id in ["3005", "3001", "3020"] {
        player.hold(id);
        player.look_from(eye, face);
        let tilted = player.action(Action::TiltForward);
        // The middle of the face of a high wall has no connection for the upright
        // brick also (PRT-04), so the tilt is not the cause.
        assert_eq!(tilted.label.as_deref(), Some("No connection"), "{id}");
        let seen = player.look_from(eye, sky);
        assert_ne!(seen.label.as_deref().map(|label| label.contains("tilted")), Some(true), "{id}");
        let ground = player.look_from(eye, DVec3::new(83.0, f64::from(GROUND), 133.0));
        let hint = tilt_hint(&player, &[Action::TiltBack]);
        assert_eq!(ground.label.as_deref(), Some(hint.as_str()), "{id}");
        player.action(Action::TiltBack);
    }
}

#[test]
fn prt_04_the_face_of_a_wall_far_from_its_top_and_from_the_ground_has_no_connection() {
    let mut player = Player::flat();
    wall(&mut player, 8);
    let eye = DVec3::new(80.0, f64::from(GROUND + 60), 260.0);
    for id in ["3005", "3001", "3020"] {
        player.hold(id);
        let seen = player.look_from(eye, DVec3::new(73.0, f64::from(GROUND + 4 * BRICK + 7), 20.0));
        assert_eq!(seen.label.as_deref(), Some("No connection"), "{id}");
        // The red ghost is in front of the face, not in the wall.
        let depth = if id == "3005" { STUD / 2 } else { STUD };
        assert_eq!(seen.pos().z, 20 + depth, "{id}");
    }
}
