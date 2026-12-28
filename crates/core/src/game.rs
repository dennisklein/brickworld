//! The parts of the running game and the order of one frame.
//!
//! [`Game`] owns all parts. Services are behind traits, so a module never needs the
//! crate of a different module. A service holds no reference to a different part:
//! the caller gives it what it needs for each call. Thus all fields of [`Game`] are
//! public and a caller can use some of them at the same time.
//!
//! Tools and feature modules are not in [`Game`]. They get `&mut Game` in each call.

use crate::camera::CameraRig;
use crate::input::{InputSource, InputState};
use crate::null;
use crate::pack::BrickPack;
use crate::render::{RenderFrame, RenderHost};
use crate::save::{SaveContext, SaveService};
use crate::snap::{AimHit, SnapContext, SnapEngine, SnapSpace};
use crate::state::{GameState, Place};
use crate::terrain::Terrain;
use crate::tools::{ToolHost, ToolStatus};
use crate::ui::{UiFrame, UiHost};
use crate::units::{CHUNK_STUDS, REACH_STUDS, STUD};
use crate::world::World;
use std::rc::Rc;

/// All parts of the running game.
pub struct Game {
    /// Tools, modes and settings.
    pub state: GameState,
    /// Bricks, objects and the studio build.
    pub world: World,
    /// The catalog.
    pub pack: Rc<BrickPack>,
    /// Terrain blocks.
    pub terrain: Box<dyn Terrain>,
    /// Connections and collisions.
    pub snap: Box<dyn SnapEngine>,
    /// The input of this frame.
    pub input: InputState,
    /// Keyboard and mouse of the browser.
    pub input_source: Box<dyn InputSource>,
    /// The cameras.
    pub camera: Box<dyn CameraRig>,
    /// Draws the game.
    pub render: Box<dyn RenderHost>,
    /// Stores the world.
    pub save: Box<dyn SaveService>,
    /// The HTML layer.
    pub ui: Box<dyn UiHost>,
    /// What the crosshair shows. The [`ToolHost`] sets it each frame.
    pub tool_status: ToolStatus,
}

/// A feature module: a part of the game that only adds behavior, such as the studio,
/// remote control or the sound.
pub trait Feature {
    /// Each frame, after the tools and before the camera. `dt` is in seconds.
    fn update(&mut self, _game: &mut Game, _dt: f64) {}
}

/// B-09: the start screen opens before all other parts, so the player sees it while
/// the brick pack loads.
pub trait StartScreen {
    /// The game runs. The start screen becomes a usual feature.
    fn ready(self: Box<Self>, game: &mut Game) -> Box<dyn Feature>;
}

impl Game {
    /// A game in which each service does nothing. Tests put the part that they
    /// examine into it. The module stubs use the same services.
    pub fn null(pack: Rc<BrickPack>) -> Self {
        Self {
            state: GameState::default(),
            world: World::new(),
            pack,
            terrain: Box::new(null::NullTerrain::default()),
            snap: Box::new(null::NullSnap),
            input: InputState::default(),
            input_source: Box::new(null::NullInput),
            camera: Box::new(null::FixedCamera::default()),
            render: Box::new(null::NullRender),
            save: Box::new(null::NullSave),
            ui: Box::new(null::NullUi),
            tool_status: ToolStatus::default(),
        }
    }

    /// The data for a call of the snap engine: `game.snap.solve(&ctx, ..)` does not
    /// compile, because `ctx` borrows the game. Write it with the fields:
    /// `SnapContext { world: &game.world, pack: &game.pack, terrain: &*game.terrain }`.
    pub fn snap_context(&self) -> SnapContext<'_> {
        SnapContext { world: &self.world, pack: &self.pack, terrain: &*self.terrain }
    }

    /// G-13: how far the tools reach, in LDU. It is 140 studs, or the edge of the
    /// visible world if that is nearer. The studio has no such edge.
    pub fn reach(&self) -> f64 {
        let visible = self.state.settings.render_distance as i32 * CHUNK_STUDS;
        let studs =
            if self.state.place == Place::Studio { REACH_STUDS } else { REACH_STUDS.min(visible) };
        (studs * STUD) as f64
    }

    /// What the crosshair points at within the reach of the tools (G-13).
    /// In the studio there is no terrain.
    pub fn aim(&mut self) -> Option<AimHit> {
        let ray = self.camera.pose().aim_ray();
        let reach = self.reach();
        let ctx = SnapContext { world: &self.world, pack: &self.pack, terrain: &*self.terrain };
        if self.state.place == Place::Studio {
            return self.snap.raycast(&ctx, &ray, reach, SnapSpace::Studio).map(AimHit::Brick);
        }
        let terrain = self.terrain.raycast(&ray, reach);
        let brick = self.snap.raycast(&ctx, &ray, reach, SnapSpace::World);
        AimHit::nearest(terrain, brick)
    }

    /// One frame. This is the only place that defines the order of the parts.
    /// `dt` is the time since the frame before, in seconds.
    pub fn frame(&mut self, tools: &mut ToolHost, features: &mut [Box<dyn Feature>], dt: f64) {
        // 1. Input.
        self.input_source.poll(&mut self.state, &mut self.input);
        // 2. Tools and features change the state, the world and the terrain.
        tools.update(self, dt);
        for feature in features.iter_mut() {
            feature.update(self, dt);
        }
        // 3. Camera. It does nothing during remote control.
        self.camera.update(dt, &self.input, &self.state, &*self.terrain);
        let camera = self.camera.pose();
        // 4. Terrain. OBJ-02: world generation stops in the studio.
        if self.state.place != Place::Studio {
            let distance = self.state.settings.render_distance;
            self.terrain.update(camera.pos, distance, &mut self.world, &self.pack);
        }
        for update in self.terrain.take_chunk_meshes() {
            self.render.set_terrain_chunk(update.chunk, update.mesh);
        }
        // 5. Readers of the changes of this frame.
        self.snap.sync(&SnapContext {
            world: &self.world,
            pack: &self.pack,
            terrain: &*self.terrain,
        });
        self.save.update(
            &mut SaveContext {
                state: &mut self.state,
                world: &mut self.world,
                pack: &self.pack,
                terrain: &mut *self.terrain,
                camera: &mut *self.camera,
            },
            dt,
        );
        self.ui.update(&mut UiFrame {
            state: &mut self.state,
            world: &self.world,
            pack: &self.pack,
            terrain: &*self.terrain,
            camera: &*self.camera,
            input: &mut *self.input_source,
            save: &mut *self.save,
            tool_status: &self.tool_status,
            fps: self.render.fps(),
            dt,
        });
        self.render.render(&RenderFrame {
            world: &self.world,
            pack: &self.pack,
            state: &self.state,
            camera: self.camera.pose(),
            dt,
        });
        // 6. The frame ends for the logs. The world keeps its events for one more
        //    frame, so the tools and features also get the events of steps 4 and 5.
        self.world.end_frame();
        self.terrain.end_frame();
        self.input.end_frame();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colors::ColorId;
    use crate::pack::PartIndex;
    use crate::rot::Rot;
    use crate::world::{BrickInit, EventCursor, Frame};
    use glam::IVec3;

    /// Adds one brick in each frame.
    struct Builder;

    impl Feature for Builder {
        fn update(&mut self, game: &mut Game, _dt: f64) {
            let part = PartIndex(0);
            let init = BrickInit {
                part,
                color: ColorId::RED,
                pos: IVec3::ZERO,
                rot: Rot::IDENTITY,
                frame: Frame::World,
            };
            game.world.add_brick(init).unwrap();
        }
    }

    #[test]
    fn a_frame_runs_the_features_and_empties_the_logs() {
        let mut game = Game::null(Rc::new(BrickPack::default()));
        let mut tools = ToolHost::new();
        let mut features: Vec<Box<dyn Feature>> = vec![Box::new(Builder)];
        let mut cursor = EventCursor::default();
        game.world.events_since(&mut cursor);
        game.input.press(crate::input::Action::Primary);
        game.frame(&mut tools, &mut features, 0.016);
        assert_eq!(game.world.bricks().count(), 1);
        assert!(game.input.events.is_empty());
        // The events stay for one frame, for readers that have their turn early.
        assert_eq!(game.world.events_since(&mut cursor).map(<[_]>::len), Some(1));
        game.frame(&mut tools, &mut features, 0.016);
        game.frame(&mut tools, &mut features, 0.016);
        // A reader that did not read for two frames must build its data again.
        assert!(game.world.events_since(&mut cursor).is_none());
        assert!(game.aim().is_none());
    }

    #[test]
    fn g_13_the_reach_is_140_studs_or_the_edge_of_the_visible_world() {
        let mut game = Game::null(Rc::new(BrickPack::default()));
        assert_eq!(game.reach(), (REACH_STUDS * STUD) as f64);
        game.state.settings.render_distance = 2;
        assert_eq!(game.reach(), (2 * CHUNK_STUDS * STUD) as f64);
        game.state.place = Place::Studio;
        assert_eq!(game.reach(), (REACH_STUDS * STUD) as f64);
    }
}
