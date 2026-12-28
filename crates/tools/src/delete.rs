//! The Delete tool: a left click deletes the brick at the crosshair (PRT-08). It does
//! not change terrain, and the right button does nothing.

use crate::aim::{delete_brick, target_behind_reach};
use brick_core::game::Game;
use brick_core::input::{Action, ActionEvent, ActionPhase};
use brick_core::snap::AimHit;
use brick_core::state::ToolId;
use brick_core::tools::{Tool, ToolStatus};

/// The Delete tool.
#[derive(Default)]
pub struct DeleteTool {
    status: ToolStatus,
}

impl Tool for DeleteTool {
    fn id(&self) -> ToolId {
        ToolId::Delete
    }

    fn deactivate(&mut self, _game: &mut Game) {
        *self = Self::default();
    }

    fn action(&mut self, game: &mut Game, event: &ActionEvent) {
        if (event.action, event.phase) == (Action::Primary, ActionPhase::Press) {
            delete_brick(game);
        }
    }

    fn update(&mut self, game: &mut Game, _dt: f64) {
        // Terrain is not a target of this tool.
        let too_far = matches!(target_behind_reach(game), Some(AimHit::Brick(_)));
        self.status = ToolStatus { out_of_reach: too_far, ..ToolStatus::default() };
    }

    fn status(&self) -> ToolStatus {
        self.status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Player;
    use brick_core::glam::{DQuat, DVec3};
    use brick_core::state::Place;
    use brick_core::world::Frame;

    #[test]
    fn prt_08_a_left_click_deletes_one_brick_and_never_terrain() {
        let mut player = Player::new(ToolId::Delete);
        let (near, far) = (player.put(Frame::World), player.put(Frame::World));
        player.script().hit = Some((near.id, 50.0));
        player.press(Action::Primary);
        player.script().hit = Some((far.id, 50.0));
        player.frame();
        assert!(player.game.world.brick(near.id).is_none());
        assert!(player.game.world.brick(far.id).is_some(), "one click, one brick");
        player.release(Action::Primary);
        player.click(Action::Secondary);
        assert!(player.game.world.brick(far.id).is_some());
        // The crosshair is on the ground.
        player.script().hit = None;
        player.click(Action::Primary);
        assert_eq!(player.game.terrain.revision(), 0);
        // B-06: a different tab has the world.
        player.script().hit = Some((far.id, 50.0));
        player.game.state.read_only = true;
        player.click(Action::Primary);
        assert!(player.game.world.brick(far.id).is_some());
    }

    #[test]
    fn obj_11_obj_07_deletes_one_brick_of_an_object_and_of_the_studio() {
        let mut player = Player::new(ToolId::Delete);
        let (object, bricks) = player.spawn_object(DVec3::ZERO, DQuat::from_rotation_y(0.4));
        let other = player.put(Frame::Object(object.id));
        player.script().hit = Some((bricks[0], 50.0));
        player.click(Action::Primary);
        assert_eq!(player.game.world.bricks().map(|b| b.id).collect::<Vec<_>>(), [other.id]);

        let brick = player.put(Frame::Studio);
        player.game.state.place = Place::Studio;
        player.game.state.studio_tool = ToolId::Delete;
        player.script().hit = Some((brick.id, 50.0));
        player.click(Action::Primary);
        assert_eq!(player.game.world.frame_len(Frame::Studio), 0);
    }

    #[test]
    fn g_13_the_crosshair_is_pale_only_for_a_brick_that_is_too_far_away() {
        let mut player = Player::new(ToolId::Delete);
        player.look(0.0, 0.5);
        let brick = player.put(Frame::World);
        for (distance, too_far) in [(2790.0, false), (2810.0, true)] {
            player.script().hit = Some((brick.id, distance));
            player.frame();
            assert_eq!(player.game.tool_status.out_of_reach, too_far);
        }
        player.click(Action::Primary);
        assert!(player.game.world.brick(brick.id).is_some());
        // The ground is 200 LDU below the camera, so this ray hits it after 4,000 LDU.
        player.look(0.0, -0.05);
        player.script().hit = None;
        player.frame();
        assert!(!player.game.tool_status.out_of_reach);
    }
}
