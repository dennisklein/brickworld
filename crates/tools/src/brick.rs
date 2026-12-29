//! The Brick tool: shows the held brick as a ghost, turns it and places it.
//!
//! Each frame the tool asks the snap engine for the pose of the held brick and shows the
//! answer. A click asks again, because the world and the camera can be different from
//! the frame before. It gives the engine the pose that the player sees, so the engine
//! stays on it (SNP-09).

use crate::aim::{cast, delete_brick, target_behind_reach};
use brick_core::game::Game;
use brick_core::glam::{DQuat, DVec3};
use brick_core::input::{Action, ActionEvent, ActionPhase, ActionSource};
use brick_core::math::{Aabb, Ray};
use brick_core::pack::PartIndex;
use brick_core::render::{GhostSpec, GhostState};
use brick_core::rot::Axis;
use brick_core::snap::{SnapContext, SnapMode, SnapPose, SnapRequest, SnapResult};
use brick_core::snap::{SnapSpace, SnapStatus};
use brick_core::state::{Place, ToolId};
use brick_core::tools::{Tool, ToolStatus};
use brick_core::units::{REACH_STUDS, SNAP_KEY_STEP_STUDS, SNAP_WHEEL_STEP_STUDS, STUD};
use brick_core::world::{BrickInit, Frame};

/// SNP-10: the manual snap distance ends when the camera is this far from the place
/// where the player set it, in studs.
const MANUAL_LEAVE_STUDS: f64 = 4.0;
/// SNP-10: one step of the wheel alone does not start the manual snap distance, because
/// a hand on the mouse moves the wheel by accident. A second step within this time, in
/// seconds, starts it.
const WHEEL_START_SECONDS: f64 = 1.0;
/// SNP-10: for this time after a step, in seconds, the ghost stays at the manual
/// distance also when it has no connection there, so the player sees the step.
const MANUAL_STEP_SECONDS: f64 = 2.0;
/// The label after one step of the wheel.
const WHEEL_HINT: &str = "Wheel: one more step sets the distance";
/// PRT-06: the label of a red ghost when the tilt of the brick is the cause. The keys
/// that put the brick upright follow.
const TILT_HINT: &str = "No connection. The brick is tilted: push ";
/// PRT-06: the keys that can put a tilted brick upright again. The first entry that
/// does it is the shortest way.
const UPRIGHT_KEYS: [&[Action]; 14] = {
    use Action::{
        RotateLeft as Left, RotateRight as Right, TiltBack as Back, TiltForward as Forward,
    };
    [
        &[Back],
        &[Forward],
        &[Right],
        &[Left],
        &[Forward, Forward],
        &[Right, Back],
        &[Right, Forward],
        &[Left, Back],
        &[Left, Forward],
        &[Back, Right],
        &[Back, Left],
        &[Forward, Right],
        &[Forward, Left],
        &[Right, Right],
    ]
};

/// The Brick tool.
#[derive(Default)]
pub struct BrickTool {
    /// The pose that the ghost has now.
    pose: Option<SnapPose>,
    status: ToolStatus,
    /// SNP-10: where the camera was when the player set the manual distance.
    manual_at: Option<DVec3>,
    /// SNP-10: the manual distance has no effect now, and the ghost is where automatic
    /// snap puts it.
    suspended: bool,
    /// SNP-10: the first step of the wheel, which only makes the tool ready for the
    /// next one.
    wheel: Option<FirstStep>,
    /// SNP-10: the time for which the ghost stays at the manual distance after a step.
    stepped: f64,
}

/// SNP-10: one step of the wheel while automatic snap is on.
#[derive(Clone, Copy)]
struct FirstStep {
    action: Action,
    /// The time in which the next step in this direction starts the manual distance.
    seconds: f64,
    /// The step came in this frame. A wheel can give two steps for one movement, and
    /// they come in the same frame.
    new: bool,
}

impl BrickTool {
    /// Asks the snap engine where the held brick goes, and tells the snap mode of the
    /// answer. `None`: the player holds no brick or cannot build.
    fn solve(&self, game: &mut Game) -> Option<(PartIndex, SnapMode, SnapResult)> {
        let part = game.state.part.filter(|part| game.pack.get(*part).is_some())?;
        if !game.state.can_build() {
            return None;
        }
        let ray = game.camera.pose().aim_ray();
        let mut request = SnapRequest {
            part,
            rot: game.state.rot,
            ray,
            mode: snap_mode(game, &ray),
            space: space(game),
            previous: self.pose,
        };
        let mut result = ask(game, &request);
        // SNP-10: the manual distance only selects a connection. When it gives none and
        // the crosshair is on a block or a brick, the brick goes there, as with
        // automatic snap. Thus the distance never makes a ghost red where the player
        // can build. Immediately after a step, the ghost stays at the distance. The
        // distance stays also: it has its effect again at the next connection.
        if request.mode != SnapMode::Auto
            && result.status != SnapStatus::Ok
            && self.stepped <= 0.0
            && cast(game, &ray, game.reach()).is_some()
        {
            request.mode = SnapMode::Auto;
            result = ask(game, &request);
        }
        if request.mode == SnapMode::Auto && behind_edge(game, &ray, &result.pose) {
            result.status = SnapStatus::OutOfReach;
        }
        Some((part, request.mode, result))
    }

    /// SNP-10: the manual distance is a distance from the camera, so it is for the
    /// place where the player set it. Automatic snap comes back when the camera leaves
    /// that place. Thus a wheel step that the player did not see has no effect at the
    /// next place.
    fn leave_manual(&mut self, game: &mut Game) {
        let camera = game.camera.pose().pos;
        match (game.state.snap, self.manual_at) {
            (SnapMode::Auto, _) => self.manual_at = None,
            (SnapMode::Manual { .. }, None) => self.manual_at = Some(camera),
            (SnapMode::Manual { .. }, Some(at)) => {
                if at.distance(camera) > MANUAL_LEAVE_STUDS * f64::from(STUD) {
                    game.state.snap_auto();
                    self.manual_at = None;
                }
            }
        }
    }

    /// Shows the ghost and the reason why it is red.
    fn show(&mut self, game: &mut Game) {
        self.leave_manual(game);
        let Some((part, mode, SnapResult { status, pose, .. })) = self.solve(game) else {
            return self.hide(game);
        };
        self.pose = Some(pose);
        self.suspended = mode == SnapMode::Auto && game.state.snap != SnapMode::Auto;
        let out_of_reach = status == SnapStatus::OutOfReach;
        // G-13: the pale crosshair and the label say "too far away", because no ghost
        // shows then. The label is only for a target that the player can see.
        let label = match status {
            SnapStatus::OutOfReach => target_behind_reach(game).map(|_| "Too far away".to_string()),
            SnapStatus::NoConnection if mode == SnapMode::Auto => {
                self.tilt_hint(game, part).or_else(|| label(status, mode))
            }
            _ => label(status, mode),
        };
        // SNP-10: one step of the wheel has no effect, so the label tells what the
        // wheel does.
        let label = label.or_else(|| self.wheel.map(|_| WHEEL_HINT.to_string()));
        self.status = ToolStatus { label, at_limit: false, out_of_reach };
        let state = if status == SnapStatus::Ok { GhostState::Valid } else { GhostState::Invalid };
        // C-06: a red ghost always has one of the two labels.
        let ghost = GhostSpec { part, color: game.state.color, pose, state };
        game.render.set_ghost((!out_of_reach).then_some(ghost));
    }

    /// PRT-06: the label of a red ghost when the tilt of the brick is the cause: the
    /// brick has no connection, but the same brick upright connects at the crosshair.
    /// A tilted brick has its studs at the side or below, so it connects in almost no
    /// place. The tilt stays for the next bricks, and one push of an arrow key starts
    /// it. Thus the label tells the tilt and the keys that end it.
    ///
    /// "Upright" is the way up that the player sees. On an object that lies on its
    /// side (C-03), that is not the +Y axis of the object, where its studs point, so
    /// +Y is the second direction to try.
    fn tilt_hint(&self, game: &mut Game, part: PartIndex) -> Option<String> {
        let (up, right) = self.turn_axes(game);
        let rot = game.state.rot;
        let ray = game.camera.pose().aim_ray();
        for top in [Some(up), (up != Axis::PY).then_some(Axis::PY)].into_iter().flatten() {
            if rot.apply_axis(Axis::PY) == top {
                continue;
            }
            let Some((keys, upright)) = UPRIGHT_KEYS.iter().find_map(|keys| {
                let turned = keys.iter().fold(rot, |rot, key| match turn_of(*key, up, right) {
                    Some((axis, quarter_turns)) => rot.turned(axis, quarter_turns),
                    None => rot,
                });
                (turned.apply_axis(Axis::PY) == top).then_some((keys, turned))
            }) else {
                continue;
            };
            let (mode, space) = (SnapMode::Auto, space(game));
            let request = SnapRequest { part, rot: upright, ray, mode, space, previous: None };
            let result = ask(game, &request);
            if result.status == SnapStatus::Ok && !behind_edge(game, &ray, &result.pose) {
                // B-08: the text on the keys of the keyboard of the player.
                let keys: Vec<String> =
                    keys.iter().map(|key| game.input_source.key_label(*key)).collect();
                return Some(format!("{TILT_HINT}{}", keys.join(" ")));
            }
        }
        None
    }

    fn hide(&mut self, game: &mut Game) {
        (self.pose, self.status, self.suspended) = (None, ToolStatus::default(), false);
        game.render.set_ghost(None);
    }

    /// PRT-02: a click places the brick when the ghost is green.
    fn place(&mut self, game: &mut Game) {
        let Some((part, _, result)) = self.solve(game) else { return };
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

    /// SNP-10: the manual distance starts where the ghost is. That is also so while
    /// the distance has no effect and the ghost is where automatic snap puts it, so the
    /// distance does not change where the player cannot see it.
    fn step_snap(&mut self, game: &mut Game, studs: f64) {
        if let Some(distance) = self.distance(game) {
            if self.suspended {
                game.state.snap_auto();
            }
            game.state.step_snap(studs, distance);
            self.manual_at = Some(game.camera.pose().pos);
            self.stepped = MANUAL_STEP_SECONDS;
            self.suspended = false;
        }
    }

    /// SNP-10: a step of the wheel. While the ghost is where automatic snap puts it, the
    /// first step only makes the tool ready, and a step in the same direction in a
    /// later frame sets the distance. Thus a wheel that moves one step by accident, or
    /// one step and back, changes nothing.
    fn wheel_step(&mut self, game: &mut Game, action: Action, studs: f64) {
        match self.wheel {
            _ if game.state.snap != SnapMode::Auto && !self.suspended => {
                self.step_snap(game, studs);
            }
            Some(first) if first.action == action && first.new => {}
            Some(first) if first.action == action => {
                self.wheel = None;
                self.step_snap(game, studs);
            }
            _ => {
                let (seconds, new) = (WHEEL_START_SECONDS, true);
                self.wheel = Some(FirstStep { action, seconds, new });
            }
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

/// PRT-05, PRT-06: the turn that a key gives to the held brick: the axis and the
/// quarter turns. `up` and `right` are the axes of `BrickTool::turn_axes`.
fn turn_of(action: Action, up: Axis, right: Axis) -> Option<(Axis, i32)> {
    match action {
        // To the left is counter-clockwise from above.
        Action::RotateLeft => Some((up, 1)),
        Action::RotateRight => Some((up, -1)),
        // Forward: the top of the brick goes away from the player.
        Action::TiltForward => Some((right, -1)),
        Action::TiltBack => Some((right, 1)),
        _ => None,
    }
}

/// G-13: true when the pose is behind the edge of the visible world. The engine knows
/// the reach of 140 studs, but not that edge, which can be nearer. The pose can be
/// nearer than the thing behind the crosshair: a brick that goes past the edge of a
/// tower stays at the tower (SNP-07).
fn behind_edge(game: &mut Game, ray: &Ray, pose: &SnapPose) -> bool {
    let (reach, full) = (game.reach(), f64::from(REACH_STUDS * STUD));
    if reach >= full || cast(game, ray, full).is_none_or(|hit| hit.distance() <= reach) {
        return false;
    }
    let local = pose.pos.as_dvec3();
    let pos = match pose.frame {
        Frame::Object(id) => game.world.object(id).map_or(local, |o| o.to_world(local)),
        Frame::World | Frame::Studio => local,
    };
    pos.distance(ray.origin) > reach
}

/// The space of the place where the player builds.
fn space(game: &Game) -> SnapSpace {
    if game.state.place == Place::Studio { SnapSpace::Studio } else { SnapSpace::World }
}

/// Asks the snap engine.
fn ask(game: &mut Game, request: &SnapRequest) -> SnapResult {
    let Game { snap, world, pack, terrain, .. } = game;
    snap.solve(&SnapContext { world, pack, terrain: &**terrain }, request)
}

/// SNP-10: the snap mode that the engine gets first. The manual distance has an effect only
/// while nothing is in front of it. A block or a brick that the ray hits before that
/// distance is the target, as with automatic snap: the brick cannot go behind the
/// thing that the player points at. Thus a player who flies nearer to the target does
/// not lose the connection.
fn snap_mode(game: &mut Game, ray: &Ray) -> SnapMode {
    let mode = game.state.snap;
    match mode {
        SnapMode::Manual { distance_studs }
            if cast(game, ray, distance_studs * f64::from(STUD)).is_some() =>
        {
            SnapMode::Auto
        }
        _ => mode,
    }
}

/// The text below the crosshair. C-06: a red ghost always has its reason. A ghost at
/// the manual distance also shows that distance and the way back to automatic snap
/// (SNP-11).
fn label(status: SnapStatus, mode: SnapMode) -> Option<String> {
    let reason = match status {
        SnapStatus::Blocked => Some("Blocked"),
        SnapStatus::NoConnection => Some("No connection"),
        SnapStatus::Ok | SnapStatus::OutOfReach => None,
    };
    match (reason, mode) {
        (Some(reason), SnapMode::Manual { distance_studs }) => {
            Some(format!("{reason} at {distance_studs} studs. Middle click: automatic"))
        }
        (None, SnapMode::Manual { distance_studs }) if status == SnapStatus::Ok => {
            Some(format!("Distance {distance_studs} studs"))
        }
        (reason, _) => reason.map(str::to_string),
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
        *self = Self::default();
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
            Action::RotateLeft | Action::RotateRight | Action::TiltForward | Action::TiltBack => {
                if let Some((axis, quarter_turns)) = turn_of(event.action, up, right) {
                    game.state.turn_held(axis, quarter_turns);
                }
            }
            Action::SnapNearer | Action::SnapFarther => {
                let studs = if event.action == Action::SnapNearer { -step } else { step };
                match event.source {
                    ActionSource::Wheel => self.wheel_step(game, event.action, studs),
                    ActionSource::Key | ActionSource::Mouse => self.step_snap(game, studs),
                }
            }
            Action::SnapAuto => game.state.snap_auto(),
            _ => {}
        }
    }

    fn update(&mut self, game: &mut Game, dt: f64) {
        self.stepped = (self.stepped - dt).max(0.0);
        self.wheel = self.wheel.and_then(|first| {
            let seconds = first.seconds - dt;
            (seconds > 0.0).then_some(FirstStep { seconds, new: false, ..first })
        });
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
    use brick_core::camera::CameraPose;
    use brick_core::colors::ColorId;
    use brick_core::glam::IVec3;
    use brick_core::null::FixedCamera;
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

    /// PRT-06: the keys that the label of the tilt names, as actions.
    fn upright_keys(player: &Player) -> Option<Vec<Action>> {
        let keys = player.game.tool_status.label.as_deref()?.strip_prefix(TILT_HINT)?;
        let turns =
            [Action::TiltForward, Action::TiltBack, Action::RotateLeft, Action::RotateRight];
        let action = |key: &str| {
            turns.into_iter().find(|turn| player.game.input_source.key_label(*turn) == key)
        };
        Some(keys.split(' ').map(|key| action(key).expect(key)).collect())
    }

    #[test]
    fn prt_06_c_06_a_red_ghost_of_a_tilted_brick_tells_the_tilt_and_its_keys() {
        use Action::{RotateLeft, RotateRight, TiltBack, TiltForward};
        let mut player = player();
        // The brick connects here when its top is up.
        player.script().status_tilted = Some(SnapStatus::NoConnection);
        player.click(RotateLeft);
        assert_eq!(player.game.tool_status.label, None, "a turn is not a tilt");
        for (tilt, back) in [(TiltForward, TiltBack), (TiltBack, TiltForward)] {
            player.click(tilt);
            assert_eq!(upright_keys(&player), Some(vec![back]));
            // The brick with its top down.
            player.click(tilt);
            assert_eq!(upright_keys(&player), Some(vec![TiltForward, TiltForward]));
            player.click(back);
            // The top points to the side now: an arrow key alone cannot put it up.
            player.click(RotateLeft);
            assert_eq!(upright_keys(&player), Some(vec![RotateRight, back]));
            player.click(RotateRight);
            player.click(back);
            assert_eq!(player.game.tool_status.label, None);
            assert_eq!(player.game.state.rot.apply_axis(Axis::PY), Axis::PY);
        }
        // B-08: the label has the text on the keys of the keyboard of the player.
        player.click(TiltForward);
        let key = player.game.input_source.key_label(TiltBack);
        let label = format!("No connection. The brick is tilted: push {key}");
        assert_eq!(player.game.tool_status.label, Some(label));
        // The keys of the label put the brick upright from each of the 24 directions.
        for rot in Rot::all() {
            player.game.state.rot = rot;
            player.frame();
            let Some(keys) = upright_keys(&player) else {
                assert_eq!(rot.apply_axis(Axis::PY), Axis::PY);
                continue;
            };
            for key in keys {
                player.click(key);
            }
            assert_eq!(player.game.state.rot.apply_axis(Axis::PY), Axis::PY, "{rot:?}");
            assert_eq!(player.game.tool_status.label, None);
        }
    }

    #[test]
    fn prt_06_c_06_the_label_tells_the_tilt_only_where_the_upright_brick_connects() {
        let mut player = player();
        player.click(Action::TiltForward);
        // No connection for each direction of the brick, for example in the air.
        player.script().status = SnapStatus::NoConnection;
        player.frame();
        assert_eq!(player.game.tool_status.label.as_deref(), Some("No connection"));
        // The other labels do not change.
        player.script().status = SnapStatus::Blocked;
        player.frame();
        assert_eq!(player.game.tool_status.label.as_deref(), Some("Blocked"));
        player.script().status = SnapStatus::Ok;
        player.script().status_tilted = Some(SnapStatus::NoConnection);
        player.click(Action::SnapNearer);
        let label = player.game.tool_status.label.clone().unwrap();
        assert!(label.starts_with("No connection at "), "{label}");
    }

    #[test]
    fn prt_06_c_03_on_an_object_the_label_tells_the_keys_for_each_way_up() {
        // The object lies on its side: its +X axis is up for the player.
        let quat = DQuat::from_rotation_y(0.3) * DQuat::from_rotation_z(FRAC_PI_2 + 0.2);
        let on_object = || {
            let mut player = player();
            let (object, _) = player.spawn_object(DVec3::new(0.0, 900.0, -200.0), quat);
            player.script().frame = Frame::Object(object.id);
            player.frame();
            player.frame();
            player
        };
        let seen_up = |player: &Player| (quat * player.game.state.rot.apply_f64(DVec3::Y)).y;

        // A place where only a brick with its top along +Y of the object connects, as
        // on the studs of the object. The player tilts the brick from each direction.
        for start in Rot::all().filter(|rot| rot.apply_axis(Axis::PY) != Axis::PY) {
            let mut player = on_object();
            player.script().status = SnapStatus::Ok;
            player.script().status_tilted = Some(SnapStatus::NoConnection);
            player.game.state.rot = start;
            player.frame();
            for key in upright_keys(&player).unwrap_or_else(|| panic!("{start:?}")) {
                player.click(key);
            }
            assert_eq!(player.game.state.rot.apply_axis(Axis::PY), Axis::PY, "{start:?}");
            assert_eq!(player.game.tool_status.label, None);
        }

        // A place where a brick with its top not along +Y connects. The top of the
        // brick is +Y of the object, which is at the side for the player.
        let mut player = on_object();
        player.script().status = SnapStatus::NoConnection;
        player.script().status_tilted = Some(SnapStatus::Ok);
        player.frame();
        for key in upright_keys(&player).unwrap() {
            player.click(key);
        }
        // The top of the brick is up for the player now.
        assert!(seen_up(&player) > 0.9);
        assert_eq!(player.game.tool_status.label, None);
        player.script().status_tilted = None;
        player.frame();
        assert_eq!(player.game.tool_status.label.as_deref(), Some("No connection"));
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
        // One step of the wheel alone has no effect: a hand moves the wheel by accident.
        // The label tells what the wheel does.
        player.wheel(Action::SnapFarther);
        assert_eq!(player.game.tool_status.label.as_deref(), Some(WHEEL_HINT));
        (0..70).for_each(|_| player.frame());
        assert_eq!(player.game.tool_status.label, None);
        player.wheel(Action::SnapFarther);
        assert_eq!(player.game.state.snap, SnapMode::Auto);
        // The same for a wheel that goes one step and back,
        player.wheel(Action::SnapNearer);
        assert_eq!(player.game.state.snap, SnapMode::Auto);
        (0..70).for_each(|_| player.frame());
        // and for a wheel that gives two steps for one movement.
        let (phase, source) = (ActionPhase::Press, ActionSource::Wheel);
        let step = ActionEvent { action: Action::SnapFarther, phase, source };
        player.game.input.push(step);
        player.game.input.push(step);
        player.frame();
        assert_eq!(player.game.state.snap, SnapMode::Auto);
        // The next step in the same direction counts.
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
    fn snp_10_a_surface_in_front_of_the_manual_distance_is_the_target() {
        let mut player = player();
        // The crosshair is on the ground, 200 LDU below the camera.
        let ground_studs = 200.0 / 0.4_f64.sin() / f64::from(STUD);
        let manual = |distance_studs| SnapMode::Manual { distance_studs };
        // The distance is behind the ground: the brick goes on the ground, as with
        // automatic snap, also when the player flies nearer.
        player.game.state.snap = manual(ground_studs.ceil());
        player.frame();
        assert_eq!(player.script().requests.last().unwrap().mode, SnapMode::Auto);
        assert_eq!(player.game.tool_status, ToolStatus::default());
        player.click(Action::Primary);
        assert_eq!(player.game.world.bricks().count(), 1);
        // A step of the wheel starts at the ghost, not at the distance behind the ground.
        let (pos, pose) = (player.ghost().unwrap().pose.pos.as_dvec3(), player.game.camera.pose());
        let ghost_studs = (pos - DVec3::Y * 12.0 - pose.pos).dot(pose.direction()) / 20.0;
        player.wheel(Action::SnapNearer);
        player.wheel(Action::SnapNearer);
        let stepped = ((ghost_studs - 0.5) * 4.0).round() / 4.0;
        assert_eq!(player.game.state.snap, manual(stepped));
        // The mode stays, and the distance has its effect in front of the ground.
        let near = ground_studs.floor() - 5.0;
        player.game.state.snap = manual(near);
        player.frame();
        assert_eq!(player.script().requests.last().unwrap().mode, manual(near));
        // A brick in front of the distance is a surface also.
        let brick = player.put(Frame::World);
        player.script().hit = Some((brick.id, 100.0));
        player.frame();
        assert_eq!(player.script().requests.last().unwrap().mode, SnapMode::Auto);
    }

    #[test]
    fn snp_10_the_ghost_stays_at_the_distance_for_a_moment_after_a_step() {
        let mut player = player();
        let label = |player: &Player| player.game.tool_status.label.clone().unwrap_or_default();
        let mode = |player: &Player| player.script().requests.last().unwrap().mode;
        player.frame();
        // The crosshair is on the ground. The player brings the brick nearer with the
        // keys, and no connection is there.
        player.script().status = SnapStatus::NoConnection;
        player.click(Action::SnapNearer);
        let SnapMode::Manual { distance_studs: first } = player.game.state.snap else {
            panic!("the key starts the distance");
        };
        // The ghost is at the distance with its label, so the player sees the step.
        assert_eq!(mode(&player), player.game.state.snap);
        assert!(label(&player).starts_with("No connection at "), "{}", label(&player));
        // The next step continues from there.
        player.click(Action::SnapNearer);
        let second = SnapMode::Manual { distance_studs: first - 0.25 };
        assert_eq!((player.game.state.snap, mode(&player)), (second, second));
        // Two seconds later the brick goes to the ground. The distance stays.
        (0..130).for_each(|_| player.frame());
        assert_eq!((player.game.state.snap, mode(&player)), (second, SnapMode::Auto));
        assert_eq!(label(&player), "No connection");
        // One step of the wheel alone has no effect then, as with automatic snap.
        player.wheel(Action::SnapNearer);
        assert_eq!(player.game.state.snap, second);
        // A step starts at the ghost, not at a distance that the player cannot see.
        player.click(Action::SnapNearer);
        assert_eq!(player.game.state.snap, SnapMode::Manual { distance_studs: first });
    }

    #[test]
    fn snp_10_a_distance_with_no_connection_gives_the_pose_of_automatic_snap() {
        let mut player = player();
        // The crosshair is on the ground, 200 LDU below the camera. The distance is in
        // the air in front of the ground.
        let near = (200.0 / 0.4_f64.sin() / f64::from(STUD)).floor() - 5.0;
        let manual = SnapMode::Manual { distance_studs: near };
        let modes = |player: &mut Player, status| {
            player.game.state.snap = manual;
            player.script().status = status;
            player.script().requests.clear();
            player.frame();
            player.script().requests.iter().map(|r| r.mode).collect::<Vec<_>>()
        };
        player.frame();
        // A connection at the distance: the engine gets no second question.
        assert_eq!(modes(&mut player, SnapStatus::Ok), [manual]);
        let label = format!("Distance {near} studs");
        assert_eq!(player.game.tool_status.label.as_deref(), Some(&*label));
        assert_eq!(player.game.state.snap, manual);
        // No connection there: the brick goes to the ground behind it, and the label
        // is that of automatic snap. The distance stays for the next connection.
        for (status, label) in
            [(SnapStatus::NoConnection, "No connection"), (SnapStatus::Blocked, "Blocked")]
        {
            assert_eq!(modes(&mut player, status), [manual, SnapMode::Auto]);
            assert_eq!(player.game.tool_status.label.as_deref(), Some(label));
            assert_eq!(player.game.state.snap, manual);
        }
        // The crosshair is on nothing: the ghost stays at the distance.
        player.look(0.0, 0.0);
        assert_eq!(modes(&mut player, SnapStatus::NoConnection), [manual]);
        assert_eq!(player.game.state.snap, manual);
    }

    #[test]
    fn snp_10_automatic_snap_returns_when_the_camera_leaves_the_place() {
        let mut player = player();
        player.look(0.0, 0.0);
        let start = player.game.camera.pose();
        let fly = |player: &mut Player, studs: f64| {
            let pos = start.pos + DVec3::new(0.6, 0.0, 0.8) * studs * f64::from(STUD);
            player.game.camera = Box::new(FixedCamera::new(CameraPose { pos, ..start }));
            player.frame();
            player.game.state.snap
        };
        player.wheel(Action::SnapNearer);
        player.wheel(Action::SnapNearer);
        let manual = player.game.state.snap;
        assert!(matches!(manual, SnapMode::Manual { .. }));
        // A small movement and a turn of the view keep the distance.
        assert_eq!(fly(&mut player, 3.5), manual);
        player.look(1.0, 0.3);
        player.frame();
        assert_eq!(player.game.state.snap, manual);
        // Farther away, the distance is not for this place.
        assert_eq!(fly(&mut player, 4.5), SnapMode::Auto);
        // A new step counts from the new place.
        (0..40).for_each(|_| player.frame());
        player.wheel(Action::SnapNearer);
        player.wheel(Action::SnapNearer);
        assert!(matches!(fly(&mut player, 8.0), SnapMode::Manual { .. }));
        assert_eq!(fly(&mut player, 9.0), SnapMode::Auto);
    }

    #[test]
    fn snp_10_snp_11_c_06_the_label_tells_the_manual_distance_and_the_way_back() {
        let mut player = player();
        player.look(0.0, 0.0);
        player.game.state.snap = SnapMode::Manual { distance_studs: 13.75 };
        for (status, label) in [
            (SnapStatus::Ok, "Distance 13.75 studs"),
            (SnapStatus::NoConnection, "No connection at 13.75 studs. Middle click: automatic"),
            (SnapStatus::Blocked, "Blocked at 13.75 studs. Middle click: automatic"),
        ] {
            player.script().status = status;
            player.frame();
            assert_eq!(player.game.tool_status.label.as_deref(), Some(label));
        }
        player.click(Action::SnapAuto);
        assert_eq!(player.game.tool_status.label.as_deref(), Some("Blocked"));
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
            // The player cannot see a target behind the edge, so no label tells of it.
            assert_eq!(player.game.tool_status.label, None);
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
        assert_eq!(player.game.tool_status.label, None);
        // The player sees the target behind the reach: the brick is not there, and the
        // label tells why.
        player.script().hit = Some((brick.id, 3000.0));
        player.frame();
        assert!(player.game.tool_status.out_of_reach && player.ghost().is_none());
        assert_eq!(player.game.tool_status.label.as_deref(), Some("Too far away"));
        player.script().hit = Some((brick.id, 1500.0));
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
