//! The Paint tool: gives blocks and bricks the selected color while the left button is
//! down (COL-04, COL-05). The right button does nothing (G-08).
//!
//! Between two frames, the crosshair can go across many blocks. The tool paints along
//! the full way, so a quick stroke has no holes.

use crate::aim::{cast, target_behind_reach};
use brick_core::camera::CameraPose;
use brick_core::game::Game;
use brick_core::glam::DVec3;
use brick_core::input::{Action, ActionEvent, ActionPhase};
use brick_core::math::Ray;
use brick_core::snap::AimHit;
use brick_core::state::ToolId;
use brick_core::terrain::{BlockEdit, BlockValue, TerrainChangeReason};
use brick_core::tools::{Tool, ToolStatus};
use brick_core::units::PLATE;
use std::collections::{HashSet, VecDeque};

/// The largest number of rays between two frames. It is sufficient for a stroke across
/// the full reach of the tool.
const MAX_RAYS: usize = 2048;
/// Two rays are close when their hits are not farther from each other than this, in LDU.
/// It is half of the smallest side of a block, so no block is between two close hits.
const CLOSE: f64 = PLATE as f64 / 2.0;
/// Two rays that hit different things, for example an edge and the ground behind it, are
/// not divided below this distance between the rays at the end of the reach.
const FINE: f64 = CLOSE / 8.0;

/// The Paint tool.
#[derive(Default)]
pub struct PaintTool {
    /// The camera at the last painted point, while the button is down.
    stroke: Option<CameraPose>,
    status: ToolStatus,
}

impl PaintTool {
    /// Paints from the last point of the stroke to the crosshair.
    fn paint(&mut self, game: &mut Game) {
        if !game.state.can_build() {
            self.stroke = None;
            return;
        }
        let to = game.camera.pose();
        let from = self.stroke.replace(to).unwrap_or(to);
        let color = game.state.color;
        let mut edits: Vec<BlockEdit> = Vec::new();
        let mut cells = HashSet::new();
        for hit in hits_between(game, &from.aim_ray(), &to.aim_ray()) {
            match hit {
                AimHit::Terrain(hit) => {
                    let old = game.terrain.block(hit.cell);
                    // COL-06: a tile stays a tile.
                    let value = BlockValue::new(color, old.is_tile());
                    if value != old && cells.insert(hit.cell) {
                        edits.push(BlockEdit { cell: hit.cell, value });
                    }
                }
                AimHit::Brick(hit) => {
                    // The hit comes from the bricks of the world, so the brick is there.
                    let _ = game.world.paint_brick(hit.brick.id, color);
                }
            }
        }
        if !edits.is_empty() {
            game.terrain.set_blocks(&edits, TerrainChangeReason::Paint);
        }
    }
}

/// What the crosshair crosses on its way from the ray `a` to the ray `b`.
///
/// The distance between two hits depends on the surface: on flat ground far away, a
/// small turn is a long way. So the function divides the way until the hits next to each
/// other are close. The first parts are the largest ones, so the rays are well spread if
/// their number is at its limit.
fn hits_between(game: &mut Game, a: &Ray, b: &Ray) -> Vec<AimHit> {
    let reach = game.reach();
    // How far the ray moves at the end of the reach.
    let way = a.origin.distance(b.origin) + a.dir.angle_between(b.dir) * reach;
    let mut hits = Vec::new();
    let mut hit_at = |part: f64| -> Option<DVec3> {
        let dir = a.dir.lerp(b.dir, part).try_normalize().unwrap_or(b.dir);
        let ray = Ray { origin: a.origin.lerp(b.origin, part), dir };
        let hit = cast(game, &ray, reach)?;
        hits.push(hit);
        Some(ray.at(hit.distance()))
    };
    let end = (1.0, hit_at(1.0));
    if a == b {
        return hits;
    }
    let mut parts = VecDeque::from([((0.0, hit_at(0.0)), end)]);
    let mut rays = 2;
    while let Some((from, to)) = parts.pop_front() {
        let limit = match (from.1, to.1) {
            (Some(p), Some(q)) if p.distance(q) <= CLOSE => continue,
            (None, None) => CLOSE,
            _ => FINE,
        };
        if (to.0 - from.0) * way <= limit || rays == MAX_RAYS {
            continue;
        }
        let middle = (from.0 + to.0) / 2.0;
        let middle = (middle, hit_at(middle));
        rays += 1;
        parts.extend([(from, middle), (middle, to)]);
    }
    hits
}

impl Tool for PaintTool {
    fn id(&self) -> ToolId {
        ToolId::Paint
    }

    fn deactivate(&mut self, _game: &mut Game) {
        *self = Self::default();
    }

    fn action(&mut self, game: &mut Game, event: &ActionEvent) {
        match (event.action, event.phase) {
            // A quick click can go down and up in one frame, so it paints here.
            (Action::Primary, ActionPhase::Press) => {
                self.stroke = None;
                self.paint(game);
            }
            (Action::Primary, ActionPhase::Release) => {
                // The last part of the stroke, up to the point of the release.
                if self.stroke.is_some() {
                    self.paint(game);
                }
                self.stroke = None;
            }
            _ => {}
        }
    }

    fn update(&mut self, game: &mut Game, _dt: f64) {
        if self.stroke.is_some() {
            self.paint(game);
        }
        if game.input.pressed(Action::Home) {
            // G-28: the camera jumps in this frame. That is not a stroke.
            self.stroke = None;
        }
        let out_of_reach = target_behind_reach(game).is_some();
        self.status = ToolStatus { out_of_reach, ..ToolStatus::default() };
    }

    fn status(&self) -> ToolStatus {
        self.status.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{GROUND, Player};
    use brick_core::colors::ColorId;
    use brick_core::glam::{DQuat, IVec3};
    use brick_core::rot::Rot;
    use brick_core::terrain::Cell;
    use brick_core::units::STUD;
    use brick_core::world::{Frame, SceneryKey};
    use brick_fixtures::FlatTerrain;

    const TOP: i32 = FlatTerrain::GROUND - 1;

    fn player() -> Player {
        let mut player = Player::new(ToolId::Paint);
        player.game.state.color = ColorId::GRAY;
        player
    }

    /// Looks at the center of a block of the ground.
    fn look_at(player: &mut Player, x: i32, z: i32) {
        let eye = player.game.camera.pose().pos;
        let center = DVec3::new(f64::from(x * STUD + 10), GROUND, f64::from(z * STUD + 10));
        let d = (center - eye).normalize();
        player.look((-d.x).atan2(-d.z), d.y.asin());
    }

    fn color(player: &Player, x: i32, z: i32) -> Option<ColorId> {
        player.game.terrain.block(IVec3::new(x, TOP, z)).color()
    }

    #[test]
    fn col_05_paints_each_block_on_the_way_while_the_button_is_down() {
        let mut player = player();
        look_at(&mut player, -8, -12);
        player.frame();
        assert_eq!(player.game.terrain.revision(), 0);
        player.press(Action::Primary);
        assert_eq!(color(&player, -8, -12), Some(ColorId::GRAY));
        // 16 blocks in one frame.
        look_at(&mut player, 8, -12);
        player.frame();
        assert!((-8..=8).all(|x| color(&player, x, -12) == Some(ColorId::GRAY)));
        assert_eq!(color(&player, 0, -11), Some(FlatTerrain::COLOR));
        let revision = player.game.terrain.revision();
        player.frame();
        assert_eq!(player.game.terrain.revision(), revision, "the same color is no change");
        player.release(Action::Primary);
        look_at(&mut player, 0, -5);
        player.frame();
        assert_eq!(color(&player, 0, -5), Some(FlatTerrain::COLOR));
        // The next stroke does not start at the end of this one.
        player.press(Action::Primary);
        assert_eq!(color(&player, 0, -5), Some(ColorId::GRAY));
        assert_eq!(color(&player, 0, -8), Some(FlatTerrain::COLOR));
    }

    #[test]
    fn col_05_a_click_in_one_frame_paints_and_the_key_h_ends_the_stroke() {
        let mut player = player();
        look_at(&mut player, 0, -5);
        player.game.input.press(Action::Primary);
        player.game.input.release(Action::Primary);
        player.frame();
        assert_eq!(color(&player, 0, -5), Some(ColorId::GRAY));

        player.press(Action::Primary);
        let revision = player.game.terrain.revision();
        player.press(Action::Home);
        look_at(&mut player, 9, -5);
        player.frame();
        assert_eq!(player.game.terrain.revision(), revision);
    }

    #[test]
    fn col_05_a_quick_stroke_has_no_holes_on_ground_far_away() {
        let gray = Some(ColorId::GRAY);
        // Away from the player at a flat angle: 90 blocks in one frame.
        let mut away = player();
        look_at(&mut away, 0, -10);
        away.press(Action::Primary);
        look_at(&mut away, 0, -100);
        away.frame();
        assert!((-100..=-10).all(|z| color(&away, 0, z) == gray));
        // Across at 100 studs: 160 blocks.
        let mut across = player();
        look_at(&mut across, -80, -100);
        across.press(Action::Primary);
        look_at(&mut across, 80, -100);
        across.frame();
        assert!((-80..=80).all(|x| color(&across, x, -100) == gray));
    }

    #[test]
    fn col_05_a_quick_stroke_up_a_wall_paints_each_plate() {
        let mut player = player();
        let cell = |y: i32| IVec3::new(0, TOP + y, -30);
        let value = BlockValue::new(ColorId::RED, false);
        let blocks: Vec<_> = (1..80).map(|y| BlockEdit { cell: cell(y), value }).collect();
        player.game.terrain.set_blocks(&blocks, TerrainChangeReason::Place);
        let eye = player.game.camera.pose().pos;
        // To the middle of the front of a block.
        let pitch = |y: i32| {
            let height = GROUND + f64::from(PLATE) * (f64::from(y) - 0.5);
            ((height - eye.y) / (eye.z + 580.0)).atan()
        };
        player.look(0.0, pitch(3));
        player.press(Action::Primary);
        player.look(0.0, pitch(70));
        player.frame();
        let gray = |y: i32| player.game.terrain.block(cell(y)).color() == Some(ColorId::GRAY);
        assert_eq!((1..80).filter(|y| gray(*y)).collect::<Vec<_>>(), Vec::from_iter(3..=70));
    }

    #[test]
    fn col_05_a_stroke_from_sky_to_sky_paints_the_tower_between() {
        let mut player = player();
        let tower = |y: i32| IVec3::new(0, TOP + y, -60);
        let value = BlockValue::new(ColorId::RED, false);
        let blocks: Vec<_> = (1..80).map(|y| BlockEdit { cell: tower(y), value }).collect();
        player.game.terrain.set_blocks(&blocks, TerrainChangeReason::Place);
        player.look(0.9, 0.05);
        player.press(Action::Primary);
        player.look(-0.8, 0.05);
        player.frame();
        let gray = |y: &i32| player.game.terrain.block(tower(*y)).color() == Some(ColorId::GRAY);
        assert_eq!((1..80).filter(gray).count(), 1);
    }

    #[test]
    fn col_06_a_tile_stays_a_tile_and_a_plate_stays_a_plate() {
        let mut player = player();
        let cell: Cell = IVec3::new(0, TOP, -5);
        look_at(&mut player, 0, -5);
        for tile in [true, false] {
            let value = BlockValue::new(ColorId::RED, tile);
            player
                .game
                .terrain
                .set_blocks(&[BlockEdit { cell, value }], TerrainChangeReason::Place);
            player.game.terrain.end_frame();
            player.click(Action::Primary);
            assert_eq!(player.game.terrain.block(cell), BlockValue::new(ColorId::GRAY, tile));
            let changes = player.game.terrain.changes();
            assert_eq!((changes.len(), changes[0].reason), (1, TerrainChangeReason::Paint));
        }
    }

    #[test]
    fn obj_11_g_20_paints_one_brick_of_the_world_of_an_object_and_of_the_scenery() {
        let mut player = player();
        let brick = player.put(Frame::World);
        let (object, bricks) = player.spawn_object(DVec3::ZERO, DQuat::from_rotation_y(0.4));
        let other = player.put(Frame::Object(object.id));
        let part = brick.part;
        let add = |player: &mut Player| {
            let (key, color) = (SceneryKey(3), ColorId::GRASS_GREEN);
            let world = &mut player.game.world;
            world.add_scenery(key, part, color, IVec3::ZERO, Rot::IDENTITY).unwrap()
        };
        let tree = add(&mut player);
        for id in [brick.id, bricks[0], tree.id] {
            player.script().hit = Some((id, 50.0));
            player.click(Action::Primary);
            assert_eq!(player.game.world.brick(id).unwrap().color, ColorId::GRAY);
        }
        assert_eq!(player.game.world.brick(other.id).unwrap().color, ColorId::RED);
        assert_eq!(player.game.terrain.revision(), 0);
        // WLD-05: the tree keeps its paint when its chunk loads again.
        player.game.world.unload_scenery(tree.id).unwrap();
        assert_eq!(add(&mut player).color, ColorId::GRAY);
    }

    #[test]
    fn g_08_the_right_button_does_nothing_and_a_picker_or_a_second_tab_stops_the_paint() {
        let mut player = player();
        look_at(&mut player, 0, -5);
        player.click(Action::Secondary);
        assert_eq!(player.game.terrain.revision(), 0);
        player.press(Action::Primary);
        let revision = player.game.terrain.revision();
        player.click(Action::PickColor);
        player.click(Action::PickColor);
        look_at(&mut player, 0, -8);
        player.frame();
        assert_eq!(player.game.terrain.revision(), revision, "the picker ended the stroke");
        player.release(Action::Primary);
        player.game.state.read_only = true;
        player.click(Action::Primary);
        assert_eq!(player.game.terrain.revision(), revision);
    }

    #[test]
    fn g_13_a_block_behind_140_studs_is_too_far_away() {
        let mut player = player();
        // The ground is 200 LDU below the camera.
        for (distance, too_far) in [(2700.0f64, false), (2900.0, true)] {
            player.look(0.0, -(200.0 / distance).asin());
            player.click(Action::Primary);
            assert_eq!(player.game.tool_status.out_of_reach, too_far);
            assert_eq!(player.game.terrain.revision(), 1);
        }
        player.look(0.0, 0.5);
        player.frame();
        assert!(!player.game.tool_status.out_of_reach, "the sky is not a target");
        // The camera is high above the ground, and the visible world is small.
        player.game.state.settings.render_distance = 2;
        let pos = DVec3::new(0.0, GROUND + 2000.0, 0.0);
        player.game.camera.set_pose(CameraPose { pos, yaw: 0.0, pitch: -1.5 });
        player.frame();
        assert!(player.game.tool_status.out_of_reach);
        // This ground is behind the edge of the visible world.
        player.look(0.0, -0.1);
        player.frame();
        assert!(!player.game.tool_status.out_of_reach);
    }
}
