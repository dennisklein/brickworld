//! A player without a browser: the Brick tool, the snap engine and the brick pack of
//! the game, on the flat terrain of the fixtures or on the terrain of the game.
#![allow(dead_code)]

use brick_core::camera::CameraPose;
use brick_core::colors::ColorId;
use brick_core::game::Game;
use brick_core::glam::{DVec3, IVec3};
use brick_core::input::{Action, ActionEvent, ActionPhase, ActionSource};
use brick_core::null::FixedCamera;
use brick_core::render::TerrainChunkMesh;
use brick_core::render::{GhostSpec, GhostState, Overlay, RenderFrame, RenderHost};
use brick_core::rot::Rot;
use brick_core::snap::SnapMode;
use brick_core::state::ToolId;
use brick_core::terrain::{BlockEdit, BlockValue, Cell, ChunkPos, TerrainChangeReason};
use brick_core::tools::ToolHost;
use brick_core::units::{PLATE, STUD};
use brick_core::world::{Brick, BrickInit, Frame};
use brick_fixtures::FlatTerrain;
use std::cell::RefCell;
use std::rc::Rc;

/// The height of the top of the flat ground. A stud of the ground is at
/// (20 i + 10, GROUND, 20 k + 10).
pub const GROUND: i32 = FlatTerrain::GROUND * PLATE;

pub fn v(x: i32, y: i32, z: i32) -> IVec3 {
    IVec3::new(x, y, z)
}

struct Ghost(Rc<RefCell<Option<GhostSpec>>>);

impl RenderHost for Ghost {
    fn set_terrain_chunk(&mut self, _chunk: ChunkPos, _mesh: Option<TerrainChunkMesh>) {}
    fn set_ghost(&mut self, ghost: Option<GhostSpec>) {
        *self.0.borrow_mut() = ghost;
    }
    fn set_overlay(&mut self, _owner: &'static str, _overlay: Option<Overlay>) {}
    fn render(&mut self, _frame: &RenderFrame) {}
    fn fps(&self) -> f32 {
        0.0
    }
}

/// What the player sees of the held brick.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    /// The ghost: green or red, and its position. `None`: no ghost.
    pub ghost: Option<(bool, IVec3)>,
    pub frame: Option<Frame>,
    /// The text below the crosshair.
    pub label: Option<String>,
    pub pale: bool,
}

impl Seen {
    pub fn green(&self) -> bool {
        self.ghost.is_some_and(|(green, _)| green)
    }
    pub fn pos(&self) -> IVec3 {
        self.ghost.expect("a ghost").1
    }
    /// Short text for a table.
    pub fn short(&self) -> String {
        match (&self.ghost, &self.label) {
            (Some((true, p)), _) => format!("ok({},{},{})", p.x, p.y - GROUND, p.z),
            (Some((false, p)), l) => {
                format!("RED[{}]({},{},{})", l.clone().unwrap_or_default(), p.x, p.y - GROUND, p.z)
            }
            (None, _) => format!("NONE pale={}", self.pale),
        }
    }
}

pub struct Player {
    pub game: Game,
    host: ToolHost,
    ghost: Rc<RefCell<Option<GhostSpec>>>,
}

impl Player {
    /// A player with the Brick tool on the flat ground.
    pub fn flat() -> Self {
        let ghost = Rc::new(RefCell::new(None));
        let mut game = Game::null(Rc::new(e2e::worlds::pack()));
        game.terrain = Box::new(FlatTerrain::new(1));
        game.snap = brick_snap::create_snap();
        game.render = Box::new(Ghost(ghost.clone()));
        game.state.pointer_locked = true;
        game.state.tool = ToolId::Brick;
        let mut host = ToolHost::new();
        brick_tools::brick_tools().into_iter().for_each(|tool| host.register(tool));
        let mut player = Self { game, host, ghost };
        player.hold("3005");
        player
    }

    /// The same on the terrain of the game.
    pub fn in_world(seed: u32) -> Self {
        let mut player = Self::flat();
        player.game.terrain = brick_terrain::create_terrain(seed);
        player
    }

    /// Takes a brick of the catalog by its LDraw number, upright.
    pub fn hold(&mut self, id: &str) {
        let part = self.game.pack.find(id).unwrap_or_else(|| panic!("no brick {id}"));
        self.game.state.part = Some(part);
        self.game.state.rot = Rot::IDENTITY;
    }

    pub fn frame(&mut self) -> Seen {
        self.host.update(&mut self.game, 0.016);
        self.game.input.end_frame();
        self.game.world.end_frame();
        self.seen()
    }

    pub fn seen(&self) -> Seen {
        let ghost = *self.ghost.borrow();
        Seen {
            ghost: ghost.map(|ghost| (ghost.state == GhostState::Valid, ghost.pose.pos)),
            frame: ghost.map(|ghost| ghost.pose.frame),
            label: self.game.tool_status.label.clone(),
            pale: self.game.tool_status.out_of_reach,
        }
    }

    /// Puts the camera at a place with a view direction, and shows one frame.
    pub fn stand(&mut self, pos: DVec3, yaw: f64, pitch: f64) -> Seen {
        self.game.camera = Box::new(FixedCamera::new(CameraPose { pos, yaw, pitch }));
        self.frame()
    }

    /// Looks at a point from a distance in studs. `yaw` and `pitch` are in degrees:
    /// a pitch of -90 looks down.
    pub fn look_at(&mut self, target: DVec3, yaw: f64, pitch: f64, studs: f64) -> Seen {
        let pose =
            CameraPose { pos: DVec3::ZERO, yaw: yaw.to_radians(), pitch: pitch.to_radians() };
        let pos = target - pose.direction() * studs * f64::from(STUD);
        self.stand(pos, pose.yaw, pose.pitch)
    }

    /// Looks from a point at a point.
    pub fn look_from(&mut self, eye: DVec3, target: DVec3) -> Seen {
        let dir = (target - eye).normalize();
        let pitch = dir.y.asin();
        let yaw = (-dir.x).atan2(-dir.z);
        self.stand(eye, yaw, pitch)
    }

    pub fn action(&mut self, action: Action) -> Seen {
        self.game.input.press(action);
        self.frame();
        self.game.input.release(action);
        self.frame()
    }

    /// A left click. Returns the new brick, if there is one.
    pub fn click(&mut self) -> Option<Brick> {
        let before: Vec<_> = self.game.world.bricks().map(|brick| brick.id).collect();
        self.action(Action::Primary);
        self.game.world.bricks().find(|brick| !before.contains(&brick.id)).copied()
    }

    /// Steps of the mouse wheel: positive is away from the player.
    pub fn wheel(&mut self, steps: i32) -> Seen {
        let action = if steps > 0 { Action::SnapFarther } else { Action::SnapNearer };
        for _ in 0..steps.abs() {
            let (phase, source) = (ActionPhase::Press, ActionSource::Wheel);
            self.game.input.push(ActionEvent { action, phase, source });
            self.frame();
        }
        self.seen()
    }

    pub fn snap_mode(&self) -> SnapMode {
        self.game.state.snap
    }

    /// Adds a brick without a click.
    pub fn put(&mut self, id: &str, pos: IVec3, rot: Rot) -> Brick {
        let part = self.game.pack.find(id).unwrap_or_else(|| panic!("no brick {id}"));
        let init = BrickInit { part, color: ColorId::RED, pos, rot, frame: Frame::World };
        self.game.world.add_brick(init).unwrap()
    }

    pub fn set_cells(&mut self, cells: impl IntoIterator<Item = Cell>, value: BlockValue) {
        let edits: Vec<BlockEdit> =
            cells.into_iter().map(|cell| BlockEdit { cell, value }).collect();
        self.game.terrain.set_blocks(&edits, TerrainChangeReason::Place);
    }
}
