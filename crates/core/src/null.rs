//! Services that do nothing. [`Game::null`](crate::game::Game::null) uses them, the
//! module stubs return them until the real module exists, and tests use them for the
//! parts that they do not examine.

use crate::camera::{CameraPlace, CameraPose, CameraRig};
use crate::game::{Feature, Game, StartScreen};
use crate::input::{Action, InputSource, InputState};
use crate::math::{Aabb, Ray};
use crate::pack::{BrickPack, Connector};
use crate::render::{GhostSpec, Overlay, RenderFrame, RenderHost, TerrainChunkMesh};
use crate::save::{LocalFuture, SaveContext, SaveService, SaveStatus, StoredData};
use crate::snap::{BrickHit, SnapContext, SnapEngine, SnapPose, SnapRequest, SnapResult};
use crate::snap::{SnapSpace, SnapStatus};
use crate::state::{GameState, ToolId};
use crate::terrain::{BlockEdit, BlockValue, Cell, ChunkMeshUpdate, ChunkPos, Terrain};
use crate::terrain::{TerrainChange, TerrainChangeReason, TerrainEdits, TerrainHit};
use crate::tools::Tool;
use crate::ui::{UiFrame, UiHost, UiSlot};
use crate::units::{GROUND_LEVEL_PLATES, PLATE};
use crate::world::{Frame, World};
use glam::DVec3;

/// A world without blocks.
#[derive(Default)]
pub struct NullTerrain {
    seed: u32,
}

impl NullTerrain {
    /// An empty world with this seed.
    pub fn new(seed: u32) -> Self {
        Self { seed }
    }
}

impl Terrain for NullTerrain {
    fn seed(&self) -> u32 {
        self.seed
    }
    fn chunk_count(&self) -> usize {
        0
    }
    fn start_point(&self) -> DVec3 {
        DVec3::new(0.0, ((GROUND_LEVEL_PLATES + 12) * PLATE) as f64, 0.0)
    }
    fn block(&self, _cell: Cell) -> BlockValue {
        BlockValue::EMPTY
    }
    fn set_blocks(&mut self, _edits: &[BlockEdit], _reason: TerrainChangeReason) {}
    fn hide_box(&mut self, _hidden: Option<(Cell, Cell)>) {}
    fn raycast(&self, _ray: &Ray, _max_distance: f64) -> Option<TerrainHit> {
        None
    }
    fn box_hits_terrain(&self, _bounds: &Aabb) -> bool {
        false
    }
    fn connectors(&self, _bounds: &Aabb, _out: &mut Vec<Connector>) {}
    fn update(&mut self, _center: DVec3, _distance: u32, _world: &mut World, _pack: &BrickPack) {}
    fn take_chunk_meshes(&mut self) -> Vec<ChunkMeshUpdate> {
        Vec::new()
    }
    fn changes(&self) -> &[TerrainChange] {
        &[]
    }
    fn revision(&self) -> u64 {
        0
    }
    fn end_frame(&mut self) {}
    fn export_edits(&self) -> TerrainEdits {
        TerrainEdits::default()
    }
    fn reset(&mut self, seed: u32, _edits: &TerrainEdits) {
        self.seed = seed;
    }
}

/// Finds no connection and hits nothing.
pub struct NullSnap;

impl SnapEngine for NullSnap {
    fn sync(&mut self, _ctx: &SnapContext) {}
    fn solve(&mut self, _ctx: &SnapContext, request: &SnapRequest) -> SnapResult {
        let frame = if request.space == SnapSpace::Studio { Frame::Studio } else { Frame::World };
        let pose = SnapPose { frame, pos: request.ray.origin.round().as_ivec3(), rot: request.rot };
        SnapResult { status: SnapStatus::NoConnection, pose, contacts: 0 }
    }
    fn raycast(
        &mut self,
        _ctx: &SnapContext,
        _ray: &Ray,
        _max_distance: f64,
        _space: SnapSpace,
    ) -> Option<BrickHit> {
        None
    }
    fn box_hits_brick(&mut self, _ctx: &SnapContext, _bounds: &Aabb) -> bool {
        false
    }
}

/// Sends no actions. A test puts its actions directly into the `InputState`.
pub struct NullInput;

impl InputSource for NullInput {
    fn poll(&mut self, _state: &mut GameState, _input: &mut InputState) {}
    fn capture_pointer(&mut self) {}
    fn release_pointer(&mut self) {}
    fn key_label(&self, action: Action) -> String {
        action.bindings()[0].to_string()
    }
}

/// A camera that stays where it is put.
pub struct FixedCamera {
    pose: CameraPose,
    stored: [CameraPose; 2],
}

impl FixedCamera {
    /// A camera at this pose, in the world and in the studio.
    pub fn new(pose: CameraPose) -> Self {
        Self { pose, stored: [pose; 2] }
    }
}

impl Default for FixedCamera {
    fn default() -> Self {
        Self::new(CameraPose { pos: DVec3::ZERO, yaw: 0.0, pitch: 0.0 })
    }
}

impl CameraRig for FixedCamera {
    fn pose(&self) -> CameraPose {
        self.pose
    }
    fn set_pose(&mut self, pose: CameraPose) {
        self.pose = pose;
    }
    fn stored_pose(&self, place: CameraPlace) -> CameraPose {
        self.stored[place as usize]
    }
    fn set_stored_pose(&mut self, place: CameraPlace, pose: CameraPose) {
        self.stored[place as usize] = pose;
    }
    fn update(&mut self, _dt: f64, _input: &InputState, _state: &GameState, _t: &dyn Terrain) {}
}

/// Draws nothing.
pub struct NullRender;

impl RenderHost for NullRender {
    fn set_terrain_chunk(&mut self, _chunk: ChunkPos, _mesh: Option<TerrainChunkMesh>) {}
    fn set_ghost(&mut self, _ghost: Option<GhostSpec>) {}
    fn set_overlay(&mut self, _owner: &'static str, _overlay: Option<Overlay>) {}
    fn render(&mut self, _frame: &RenderFrame) {}
    fn fps(&self) -> f32 {
        0.0
    }
}

/// Stores nothing.
pub struct NullSave;

impl SaveService for NullSave {
    fn status(&self) -> SaveStatus {
        SaveStatus::Idle
    }
    fn load(&mut self, _pack: &BrickPack) -> LocalFuture<StoredData> {
        Box::pin(std::future::ready(StoredData::default()))
    }
    fn update(&mut self, _ctx: &mut SaveContext, _dt: f64) {}
    fn request_download(&mut self) {}
    fn request_open(&mut self) {}
    fn request_new_world(&mut self) {}
}

/// Shows nothing.
pub struct NullUi;

impl UiHost for NullUi {
    fn mount(&mut self, name: &str, _slot: UiSlot) -> String {
        format!("ui-{name}")
    }
    fn set_prompt(&mut self, _text: Option<&str>) {}
    fn update(&mut self, _frame: &mut UiFrame) {}
}

/// A tool that does nothing. The tool key works and the panel shows the tool.
pub struct NullTool(pub ToolId);

impl Tool for NullTool {
    fn id(&self) -> ToolId {
        self.0
    }
}

/// A part of the game that does nothing.
pub struct NullFeature;

impl Feature for NullFeature {}

/// A start screen that shows nothing.
pub struct NullStart;

impl StartScreen for NullStart {
    fn ready(self: Box<Self>, _game: &mut Game) -> Box<dyn Feature> {
        Box::new(NullFeature)
    }
}
