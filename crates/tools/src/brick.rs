//! The Brick tool: shows the held brick as a ghost, turns it and places it.
//!
//! Each frame the tool asks the snap engine for the pose of the held brick and shows the
//! answer. A click asks again, because the world and the camera can be different from
//! the frame before. It gives the engine the pose that the player sees, so the engine
//! stays on it (SNP-09).

use crate::aim::{cast, delete_brick};
use brick_core::game::Game;
use brick_core::glam::{DQuat, DVec3};
use brick_core::input::{Action, ActionEvent, ActionPhase, ActionSource};
use brick_core::math::Aabb;
use brick_core::pack::PartIndex;
use brick_core::render::{GhostSpec, GhostState};
use brick_core::rot::Axis;
use brick_core::snap::{SnapContext, SnapMode, SnapPose, SnapRequest, SnapResult};
use brick_core::snap::{SnapSpace, SnapStatus};
use brick_core::state::{Place, ToolId};
use brick_core::tools::{Tool, ToolStatus};
use brick_core::units::{REACH_STUDS, SNAP_KEY_STEP_STUDS, SNAP_WHEEL_STEP_STUDS, STUD};
use brick_core::world::{BrickInit, Frame};

/// The Brick tool.
#[derive(Default)]
pub struct BrickTool {
    /// The pose that the ghost has now.
    pose: Option<SnapPose>,
    status: ToolStatus,
}

impl BrickTool {
    /// Asks the snap engine where the held brick goes. `None`: the player holds no brick
    /// or cannot build.
    fn solve(&self, game: &mut Game) -> Option<(PartIndex, SnapResult)> {
        let part = game.state.part.filter(|part| game.pack.get(*part).is_some())?;
        if !game.state.can_build() {
            return None;
        }
        let ray = game.camera.pose().aim_ray();
        let in_studio = game.state.place == Place::Studio;
        let request = SnapRequest {
            part,
            rot: game.state.rot,
            ray,
            mode: game.state.snap,
            space: if in_studio { SnapSpace::Studio } else { SnapSpace::World },
            previous: self.pose,
        };
        let Game { snap, world, pack, terrain, .. } = game;
        let mut result = snap.solve(&SnapContext { world, pack, terrain: &**terrain }, &request);
        // G-13: the engine knows the reach of 140 studs, but not the edge of the visible
        // world, which can be nearer. The pose can be nearer than the thing behind the
        // crosshair: a brick that goes past the edge of a tower stays at the tower
        // (SNP-07).
        let (reach, full) = (game.reach(), f64::from(REACH_STUDS * STUD));
        if request.mode == SnapMode::Auto
            && reach < full
            && cast(game, &ray, full).is_some_and(|hit| hit.distance() > reach)
        {
            let local = result.pose.pos.as_dvec3();
            let pos = match result.pose.frame {
                Frame::Object(id) => game.world.object(id).map_or(local, |o| o.to_world(local)),
                Frame::World | Frame::Studio => local,
            };
            if pos.distance(ray.origin) > reach {
                result.status = SnapStatus::OutOfReach;
            }
        }
        Some((part, result))
    }

    /// Shows the ghost and the reason why it is red.
    fn show(&mut self, game: &mut Game) {
        let Some((part, SnapResult { status, pose, .. })) = self.solve(game) else {
            return self.hide(game);
        };
        self.pose = Some(pose);
        let label = match status {
            SnapStatus::Blocked => Some("Blocked"),
            SnapStatus::NoConnection => Some("No connection"),
            SnapStatus::Ok | SnapStatus::OutOfReach => None,
        };
        let out_of_reach = status == SnapStatus::OutOfReach;
        self.status =
            ToolStatus { label: label.map(str::to_string), at_limit: false, out_of_reach };
        let state = if status == SnapStatus::Ok { GhostState::Valid } else { GhostState::Invalid };
        // G-13: only the pale crosshair says "too far away". C-06: a red ghost always has
        // one of the two labels.
        let ghost = GhostSpec { part, color: game.state.color, pose, state };
        game.render.set_ghost((!out_of_reach).then_some(ghost));
    }

    fn hide(&mut self, game: &mut Game) {
        *self = Self::default();
        game.render.set_ghost(None);
    }

    /// PRT-02: a click places the brick when the ghost is green.
    fn place(&mut self, game: &mut Game) {
        let Some((part, result)) = self.solve(game) else { return };
        if result.status == SnapStatus::Ok {
            let SnapPose { frame, pos, rot } = result.pose;
            // C-03: the brick joins the frame of the pose, which can be an object.
            // The engine gives only frames that exist.
            let init = BrickInit { part, color: game.state.color, pos, rot, frame };
            let _ = game.world.add_brick(init);
        }
    }

    /// PRT-05 and PRT-06: the axes "up" and "right" of the player in the frame that the
    /// brick joins. C-03: a step of 90 degrees is relative to an object, so these are
    /// the axes of the object that are nearest to the directions that the player sees.
    fn turn_axes(&self, game: &Game) -> (Axis, Axis) {
        let to_frame = match self.pose.map(|pose| pose.frame) {
            Some(Frame::Object(id)) => {
                game.world.object(id).map_or(DQuat::IDENTITY, |object| object.quat.inverse())
            }
            _ => DQuat::IDENTITY,
        };
        let (sin, cos) = game.camera.pose().yaw.sin_cos();
        let up = Axis::nearest(to_frame * DVec3::Y);
        let mut right = to_frame * DVec3::new(cos, 0.0, -sin);
        // The two axes must be different, also when the object is at an angle.
        right[up as usize / 2] = 0.0;
        (up, Axis::nearest(right))
    }

    /// SNP-10: the manual distance starts where the ghost is.
    fn step_snap(&self, game: &mut Game, studs: f64) {
        if let Some(distance) = self.distance(game) {
            game.state.step_snap(studs, distance);
        }
    }

    /// The distance from the camera to the middle of the ghost, in studs.
    fn distance(&self, game: &Game) -> Option<f64> {
        let (pose, part) = (self.pose?, game.state.part?);
        let boxes = &game.pack.get(part)?.collision;
        let body = Aabb::of_points(boxes.iter().flat_map(|b| [b.min, b.max]))?;
        let center = pose.pos.as_dvec3() + pose.rot.apply_f64((body.min + body.max) / 2.0);
        let ray = game.camera.pose().aim_ray();
        let along = (game.world.frame_to_world(pose.frame, center) - ray.origin).dot(ray.dir);
        Some(along / f64::from(STUD))
    }
}

impl Tool for BrickTool {
    fn id(&self) -> ToolId {
        ToolId::Brick
    }

    fn activate(&mut self, game: &mut Game) {
        // The first key push needs the pose of the ghost.
        self.show(game);
    }

    fn deactivate(&mut self, game: &mut Game) {
        self.hide(game);
    }

    fn action(&mut self, game: &mut Game, event: &ActionEvent) {
        if event.phase != ActionPhase::Press {
            return;
        }
        let step = match event.source {
            ActionSource::Wheel => SNAP_WHEEL_STEP_STUDS,
            ActionSource::Key | ActionSource::Mouse => SNAP_KEY_STEP_STUDS,
        };
        let (up, right) = self.turn_axes(game);
        match event.action {
            Action::Primary => self.place(game),
            Action::Secondary => delete_brick(game),
            // To the left is counter-clockwise from above.
            Action::RotateLeft => game.state.turn_held(up, 1),
            Action::RotateRight => game.state.turn_held(up, -1),
            // Forward: the top of the brick goes away from the player.
            Action::TiltForward => game.state.turn_held(right, -1),
            Action::TiltBack => game.state.turn_held(right, 1),
            Action::SnapNearer => self.step_snap(game, -step),
            Action::SnapFarther => self.step_snap(game, step),
            Action::SnapAuto => game.state.snap_auto(),
            _ => {}
        }
    }

    fn update(&mut self, game: &mut Game, _dt: f64) {
        self.show(game);
    }

    fn status(&self) -> ToolStatus {
        self.status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Player;
    use brick_core::colors::ColorId;
    use brick_core::glam::IVec3;
    use brick_core::rot::Rot;
    use brick_core::world::SceneryKey;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn player() -> Player {
        Player::new(ToolId::Brick)
    }

    #[test]
    fn prt_02_a_click_places_the_brick_only_when_the_ghost_is_green() {
        let mut player = player();
        player.game.state.color = ColorId::GRAY;
        player.script().pos = IVec3::new(10, 792, -90);
        player.frame();
        let ghost = player.ghost().unwrap();
        assert_eq!((ghost.state, ghost.pose.pos), (GhostState::Valid, IVec3::new(10, 792, -90)));
        assert_eq!((Some(ghost.part), ghost.color), (player.game.state.part, ColorId::GRAY));
        assert_eq!(player.game.tool_status, ToolStatus::default());
        player.click(Action::Primary);
        let bricks: Vec<_> = player.game.world.bricks().copied().collect();
        assert_eq!(bricks.len(), 1, "one click, one brick");
        assert_eq!((bricks[0].pos, bricks[0].rot), (ghost.pose.pos, ghost.pose.rot));
        assert_eq!((bricks[0].part, bricks[0].color), (ghost.part, ColorId::GRAY));
        assert_eq!(bricks[0].frame, Frame::World);
    }

    #[test]
    fn prt_03_prt_04_c_06_a_red_ghost_gives_its_reason_and_a_click_does_nothing() {
        for (status, label) in
            [(SnapStatus::Blocked, "Blocked"), (SnapStatus::NoConnection, "No connection")]
        {
            let mut player = player();
            player.script().status = status;
            player.frame();
            assert_eq!(player.ghost().unwrap().state, GhostState::Invalid);
            assert_eq!(player.game.tool_status.label.as_deref(), Some(label));
            player.click(Action::Primary);
            assert_eq!(player.game.world.bricks().count(), 0);
        }
    }

    #[test]
    fn snp_09_the_engine_gets_the_pose_of_the_frame_before() {
        let mut player = player();
        player.frame();
        player.script().pos = IVec3::X;
        player.frame();
        player.frame();
        let requests = player.script().requests.clone();
        let previous: Vec<_> = requests.iter().map(|r| r.previous.map(|p| p.pos)).collect();
        assert_eq!(previous[..2], [None, Some(IVec3::ZERO)]);
        assert_eq!(previous.last(), Some(&Some(IVec3::X)));
        assert!(requests.iter().all(|r| r.space == SnapSpace::World && r.mode == SnapMode::Auto));
    }

    #[test]
    fn prt_05_turns_the_brick_to_the_left_and_to_the_right() {
        let mut player = player();
        player.click(Action::RotateLeft);
        assert_eq!(player.ghost().unwrap().pose.rot, Rot::about(Axis::PY, 1));
        // To the left: the side that looks at +X goes to -Z, away from the player.
        assert_eq!(player.game.state.rot.apply(IVec3::X), IVec3::NEG_Z);
        player.click(Action::RotateRight);
        player.click(Action::RotateRight);
        assert_eq!(player.game.state.rot, Rot::about(Axis::PY, -1));
    }

    #[test]
    fn prt_06_tilts_away_from_the_player_in_each_view_direction() {
        for (yaw, away) in [
            (0.0, IVec3::NEG_Z),
            (0.6, IVec3::NEG_Z),
            (FRAC_PI_2, IVec3::NEG_X),
            (PI, IVec3::Z),
            (-FRAC_PI_2, IVec3::X),
        ] {
            let mut player = player();
            player.look(yaw, -0.4);
            player.click(Action::TiltForward);
            assert_eq!(player.game.state.rot.apply(IVec3::Y), away, "yaw {yaw}");
            player.click(Action::TiltBack);
            assert_eq!(player.game.state.rot, Rot::IDENTITY);
            player.click(Action::TiltBack);
            assert_eq!(player.game.state.rot.apply(IVec3::Y), -away, "yaw {yaw}");
        }
    }

    #[test]
    fn c_03_a_brick_joins_the_object_and_turns_relative_to_it() {
        let mut player = player();
        // The object lies on its side: its +X axis is up, and it is a little at an angle.
        let quat = DQuat::from_rotation_y(0.3) * DQuat::from_rotation_z(FRAC_PI_2 + 0.2);
        let (object, _) = player.spawn_object(DVec3::new(0.0, 900.0, -200.0), quat);
        player.script().frame = Frame::Object(object.id);
        player.frame();
        assert_eq!(player.ghost().unwrap().pose.frame, Frame::Object(object.id));

        // The world direction of a direction of the brick, after the turns.
        let seen = |player: &Player, v: DVec3| quat * player.game.state.rot.apply_f64(v);
        let before = seen(&player, DVec3::X);
        assert!(before.y > 0.9);
        player.click(Action::RotateLeft);
        assert!(seen(&player, DVec3::X).distance(before) < 1e-9, "it turns about the way up");
        player.click(Action::RotateRight);
        player.click(Action::TiltForward);
        assert!(seen(&player, DVec3::X).z < -0.9, "the top goes away from the player");

        player.click(Action::Primary);
        assert_eq!(player.game.world.frame_len(Frame::Object(object.id)), 2);
        assert_eq!(player.game.world.frame_len(Frame::World), 0);
    }

    #[test]
    fn snp_10_snp_11_the_wheel_and_the_keys_set_the_distance_and_0_sets_it_back() {
        let mut player = player();
        // A brick 1 x 1: its middle is 12 LDU below its origin and 200 LDU away.
        player.look(0.0, 0.0);
        let eye = player.game.camera.pose().pos;
        player.script().pos = (eye + DVec3::new(0.0, 12.0, -200.0)).as_ivec3();
        player.frame();
        let manual = |distance_studs| SnapMode::Manual { distance_studs };
        player.wheel(Action::SnapFarther);
        assert_eq!(player.game.state.snap, manual(10.5));
        player.wheel(Action::SnapNearer);
        player.click(Action::SnapNearer);
        assert_eq!(player.game.state.snap, manual(9.75));
        assert_eq!(player.script().requests.last().unwrap().mode, manual(9.75));
        player.click(Action::SnapAuto);
        assert_eq!(player.game.state.snap, SnapMode::Auto);
    }

    #[test]
    fn prt_07_obj_11_g_20_a_right_click_deletes_only_the_brick_at_the_crosshair() {
        let mut player = player();
        let near = player.put(Frame::World);
        let far = player.put(Frame::World);
        let part = player.game.state.part.unwrap();
        let key = SceneryKey(3);
        let tree = player
            .game
            .world
            .add_scenery(key, part, ColorId::GRASS_GREEN, IVec3::ZERO, Rot::IDENTITY)
            .unwrap();
        let (object, parts) = player.spawn_object(DVec3::ZERO, DQuat::IDENTITY);
        let other = player.put(Frame::Object(object.id));
        for id in [near.id, tree.id, parts[0]] {
            player.script().hit = Some((id, 50.0));
            player.click(Action::Secondary);
        }
        let left: Vec<_> = player.game.world.bricks().map(|brick| brick.id).collect();
        assert_eq!(left, [far.id, other.id]);
        assert!(player.game.world.object(object.id).is_some());
        // WLD-05: the tree does not come back with its chunk.
        let world = &mut player.game.world;
        assert!(
            world
                .add_scenery(key, part, ColorId::GRASS_GREEN, IVec3::ZERO, Rot::IDENTITY)
                .is_none()
        );

        // The ground is in front of the brick.
        player.script().hit = Some((far.id, 2000.0));
        player.click(Action::Secondary);
        assert!(player.game.world.brick(far.id).is_some());
    }

    #[test]
    fn g_13_a_target_behind_the_edge_of_the_visible_world_is_too_far_away() {
        let mut player = player();
        player.game.state.settings.render_distance = 2;
        let brick = player.put(Frame::World);
        player.look(0.0, 0.5);
        let ray = player.game.camera.pose().aim_ray();
        for (distance, too_far) in [(1000.0, false), (1500.0, true)] {
            player.script().hit = Some((brick.id, distance));
            player.script().pos = ray.at(distance).round().as_ivec3();
            player.frame();
            assert_eq!(player.game.tool_status.out_of_reach, too_far);
            assert_eq!(player.ghost().is_none(), too_far);
            player.click(Action::Primary);
            assert_eq!(player.game.world.bricks().count(), 2);
        }
        // SNP-07: the brick stays at a near tower, and the crosshair is past its edge.
        player.script().pos = ray.at(400.0).round().as_ivec3();
        player.frame();
        assert!(!player.game.tool_status.out_of_reach && player.ghost().is_some());
        // The engine reports the reach of 140 studs.
        player.game.state.settings.render_distance = 8;
        player.script().status = SnapStatus::OutOfReach;
        player.frame();
        assert!(player.game.tool_status.out_of_reach && player.ghost().is_none());
        // With manual snap the brick is at its distance, so a far surface is no problem.
        player.script().status = SnapStatus::Ok;
        player.game.state.settings.render_distance = 2;
        player.game.state.snap = SnapMode::Manual { distance_studs: 5.0 };
        player.frame();
        assert!(!player.game.tool_status.out_of_reach && player.ghost().is_some());
    }

    #[test]
    fn prt_01_the_ghost_goes_away_with_the_tool() {
        let stop: [fn(&mut Player); 4] = [
            |player| player.click(Action::ToolTerrain),
            |player| player.click(Action::PickBrick),
            |player| player.game.state.pointer_locked = false,
            // B-06: a different tab has the world.
            |player| player.game.state.read_only = true,
        ];
        for stop in stop {
            let mut player = player();
            let brick = player.put(Frame::World);
            player.frame();
            assert!(player.ghost().is_some());
            stop(&mut player);
            player.script().hit = Some((brick.id, 50.0));
            player.click(Action::Primary);
            player.click(Action::Secondary);
            assert!(player.ghost().is_none());
            assert_eq!(player.game.world.bricks().count(), 1);
        }
    }

    #[test]
    fn obj_07_works_in_the_studio() {
        let mut player = player();
        player.game.state.toggle_studio();
        player.script().frame = Frame::Studio;
        player.click(Action::Primary);
        assert_eq!(player.script().requests.last().unwrap().space, SnapSpace::Studio);
        let brick = *player.game.world.bricks_in(Frame::Studio).next().unwrap();
        player.script().hit = Some((brick.id, 50.0));
        player.click(Action::Secondary);
        assert_eq!(player.game.world.frame_len(Frame::Studio), 0);
    }

    #[test]
    fn a_player_without_a_brick_sees_no_ghost() {
        let mut player = player();
        player.game.state.part = None;
        player.click(Action::Primary);
        player.wheel(Action::SnapFarther);
        assert!(player.ghost().is_none());
        assert_eq!(player.game.state.snap, SnapMode::Auto);
    }
}
