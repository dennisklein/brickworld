//! A player for the tests of the tools: fixture bricks, the flat terrain, a snap engine
//! that gives the answers of the test, and a renderer that keeps the ghost.

use brick_core::camera::CameraPose;
use brick_core::colors::ColorId;
use brick_core::game::Game;
use brick_core::glam::{DQuat, DVec3, IVec3};
use brick_core::input::{Action, ActionEvent, ActionPhase, ActionSource};
use brick_core::math::{Aabb, Ray};
use brick_core::null::FixedCamera;
use brick_core::render::{GhostSpec, Overlay, RenderFrame, RenderHost, TerrainChunkMesh};
use brick_core::rot::{Axis, Rot};
use brick_core::snap::{BrickHit, SnapContext, SnapEngine, SnapPose, SnapRequest, SnapResult};
use brick_core::snap::{SnapSpace, SnapStatus};
use brick_core::state::ToolId;
use brick_core::terrain::ChunkPos;
use brick_core::tools::ToolHost;
use brick_core::units::PLATE;
use brick_core::world::{Brick, BrickId, BrickInit, Frame, GameObject};
use brick_fixtures::{FlatTerrain, fixture_pack};
use std::cell::{RefCell, RefMut};
use std::rc::Rc;

/// The height of the top of the ground.
pub const GROUND: f64 = (FlatTerrain::GROUND * PLATE) as f64;

/// The answers of the snap engine, and what the tool asked and showed.
pub struct Script {
    pub status: SnapStatus,
    /// The answer for a brick with its top not up, if it is different.
    pub status_tilted: Option<SnapStatus>,
    pub frame: Frame,
    pub pos: IVec3,
    /// The brick on each ray, and its distance.
    pub hit: Option<(BrickId, f64)>,
    pub requests: Vec<SnapRequest>,
    ghost: Option<GhostSpec>,
}

struct TestSnap(Rc<RefCell<Script>>);

impl SnapEngine for TestSnap {
    fn sync(&mut self, _ctx: &SnapContext) {}
    fn solve(&mut self, _ctx: &SnapContext, request: &SnapRequest) -> SnapResult {
        let mut script = self.0.borrow_mut();
        script.requests.push(*request);
        let pose = SnapPose { frame: script.frame, pos: script.pos, rot: request.rot };
        let tilted = request.rot.apply_axis(Axis::PY) != Axis::PY;
        let status = script.status_tilted.filter(|_| tilted).unwrap_or(script.status);
        SnapResult { status, pose, contacts: 1 }
    }
    fn raycast(
        &mut self,
        ctx: &SnapContext,
        ray: &Ray,
        max_distance: f64,
        space: SnapSpace,
    ) -> Option<BrickHit> {
        let (id, distance) = self.0.borrow().hit?;
        let brick = *ctx.world.brick(id)?;
        let same_space = (brick.frame == Frame::Studio) == (space == SnapSpace::Studio);
        let (point, normal) = (ray.at(distance), -ray.dir);
        (same_space && distance <= max_distance).then_some(BrickHit {
            brick,
            point,
            normal,
            distance,
        })
    }
    fn box_hits_brick(&mut self, _ctx: &SnapContext, _bounds: &Aabb) -> bool {
        unreachable!("only the Terrain tool asks this")
    }
}

struct TestRender(Rc<RefCell<Script>>);

impl RenderHost for TestRender {
    fn set_terrain_chunk(&mut self, _chunk: ChunkPos, _mesh: Option<TerrainChunkMesh>) {}
    fn set_ghost(&mut self, ghost: Option<GhostSpec>) {
        self.0.borrow_mut().ghost = ghost;
    }
    fn set_overlay(&mut self, _owner: &'static str, _overlay: Option<Overlay>) {}
    fn render(&mut self, _frame: &RenderFrame) {}
    fn fps(&self) -> f32 {
        0.0
    }
}

pub struct Player {
    pub game: Game,
    host: ToolHost,
    script: Rc<RefCell<Script>>,
}

impl Player {
    /// Stands 10 studs above the flat ground with a brick 1 x 1, and looks down at it.
    pub fn new(tool: ToolId) -> Self {
        let script = Rc::new(RefCell::new(Script {
            status: SnapStatus::Ok,
            status_tilted: None,
            frame: Frame::World,
            pos: IVec3::ZERO,
            hit: None,
            requests: Vec::new(),
            ghost: None,
        }));
        let mut game = Game::null(Rc::new(fixture_pack()));
        game.terrain = Box::new(FlatTerrain::new(1));
        game.snap = Box::new(TestSnap(script.clone()));
        game.render = Box::new(TestRender(script.clone()));
        game.state.pointer_locked = true;
        game.state.part = game.pack.find("fixture:brick-1x1");
        game.state.tool = tool;
        let mut host = ToolHost::new();
        crate::brick_tools().into_iter().for_each(|tool| host.register(tool));
        let mut player = Self { game, host, script };
        player.look(0.0, -0.4);
        player
    }

    pub fn script(&self) -> RefMut<'_, Script> {
        self.script.borrow_mut()
    }

    pub fn ghost(&self) -> Option<GhostSpec> {
        self.script.borrow().ghost
    }

    /// Turns the camera.
    pub fn look(&mut self, yaw: f64, pitch: f64) {
        let pos = DVec3::new(10.0, GROUND + 200.0, 10.0);
        self.game.camera = Box::new(FixedCamera::new(CameraPose { pos, yaw, pitch }));
    }

    pub fn frame(&mut self) {
        self.host.update(&mut self.game, 0.016);
        self.game.input.end_frame();
    }

    pub fn press(&mut self, action: Action) {
        self.game.input.press(action);
        self.frame();
    }

    pub fn release(&mut self, action: Action) {
        self.game.input.release(action);
        self.frame();
    }

    pub fn click(&mut self, action: Action) {
        self.press(action);
        self.release(action);
    }

    /// One step of the mouse wheel.
    pub fn wheel(&mut self, action: Action) {
        let (phase, source) = (ActionPhase::Press, ActionSource::Wheel);
        self.game.input.push(ActionEvent { action, phase, source });
        self.frame();
    }

    /// Adds a red brick 1 x 1.
    pub fn put(&mut self, frame: Frame) -> Brick {
        let part = self.game.pack.find("fixture:brick-1x1").unwrap();
        let (color, pos, rot) = (ColorId::RED, IVec3::ZERO, Rot::IDENTITY);
        self.game.world.add_brick(BrickInit { part, color, pos, rot, frame }).unwrap()
    }

    /// Adds an object with one brick.
    pub fn spawn_object(&mut self, pos: DVec3, quat: DQuat) -> (GameObject, Vec<BrickId>) {
        let brick = self.put(Frame::Studio);
        (self.game.world.spawn_studio(pos, quat).unwrap(), vec![brick.id])
    }
}
