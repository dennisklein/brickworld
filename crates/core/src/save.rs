//! The save contract. The `brick-save` crate implements it.
//!
//! WORLD FILE. All data of one world (SAV-02): [`WorldSave`]. The game stores it in
//! the browser about 2 seconds after each change and keeps the last good copy (G-07,
//! B-06). "Download world" writes the same data as one file, `save.bin`.
//! PREFERENCES. [`Preferences`]. They are not in the world file (G-24).
//!
//! The save module gets its data from the owners with [`WorldSave::capture`], and it
//! sees changes in [`World::revision`] and [`Terrain::revision`]. Thus a new module
//! needs no save code if its data is in one of these stores.

use crate::camera::{CameraPlace, CameraPose, CameraRig};
use crate::pack::BrickPack;
use crate::state::{GameState, Place, Preferences};
use crate::terrain::{Terrain, TerrainEdits};
use crate::world::{World, WorldError, WorldSnapshot};
use std::future::Future;
use std::pin::Pin;

/// The name of the downloaded world file.
pub const SAVE_FILE_NAME: &str = "save.bin";
/// The first 4 bytes of `save.bin`.
pub const SAVE_MAGIC: [u8; 4] = *b"BRKW";
/// Increase it when the file layout changes, and keep code that reads the old versions.
pub const SAVE_VERSION: u16 = 1;
/// The key of the preferences in the storage of the browser.
pub const PREFERENCES_KEY: &str = "brickgame.preferences.v1";

/// All data of one world. In the file, each brick has its part id text.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldSave {
    /// G-06.
    pub seed: u32,
    /// The changed terrain cells.
    pub terrain: TerrainEdits,
    /// Bricks, objects and the studio build.
    pub world: WorldSnapshot,
    /// G-28: the fly camera of the world.
    pub camera_world: CameraPose,
    /// The fly camera of the studio.
    pub camera_studio: CameraPose,
    /// G-07: true if the player was in the studio.
    pub in_studio: bool,
}

/// The parts of the game that hold world data.
pub struct SaveContext<'a> {
    /// Place and settings.
    pub state: &'a mut GameState,
    /// Bricks and objects.
    pub world: &'a mut World,
    /// The catalog, for part id texts.
    pub pack: &'a BrickPack,
    /// Terrain.
    pub terrain: &'a mut dyn Terrain,
    /// Cameras.
    pub camera: &'a mut dyn CameraRig,
}

impl WorldSave {
    /// Collects the data of the running game.
    pub fn capture(ctx: &SaveContext) -> Self {
        Self {
            seed: ctx.terrain.seed(),
            terrain: ctx.terrain.export_edits(),
            world: ctx.world.snapshot(),
            camera_world: ctx.camera.stored_pose(CameraPlace::World),
            camera_studio: ctx.camera.stored_pose(CameraPlace::Studio),
            in_studio: ctx.state.place == Place::Studio,
        }
    }

    /// Puts this world into the running game. If the data is not consistent, the game
    /// does not change.
    pub fn apply(&self, ctx: &mut SaveContext) -> Result<(), WorldError> {
        ctx.world.load(&self.world)?;
        ctx.terrain.reset(self.seed, &self.terrain);
        ctx.camera.set_stored_pose(CameraPlace::World, self.camera_world);
        ctx.camera.set_stored_pose(CameraPlace::Studio, self.camera_studio);
        ctx.state.place = if self.in_studio { Place::Studio } else { Place::World };
        ctx.state.picker = None;
        Ok(())
    }
}

/// If the changes are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveStatus {
    /// All changes are stored.
    Idle,
    /// A change waits for the automatic save.
    Pending,
    /// A different tab has the world (B-06).
    ReadOnly,
    /// The browser refused to store the data.
    Error,
}

/// What the browser had in its storage at the start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoredData {
    /// The preferences, if there are any.
    pub preferences: Option<Preferences>,
    /// The world, if there is one.
    pub world: Option<WorldSave>,
}

/// A value that comes later. The browser storage is asynchronous.
pub type LocalFuture<T> = Pin<Box<dyn Future<Output = T>>>;

/// Stores the world and the preferences in the browser.
pub trait SaveService {
    /// If the changes are stored.
    fn status(&self) -> SaveStatus;
    /// Reads the storage of the browser. The start of the page calls it one time,
    /// applies the data and makes a new world with a random seed if there is none
    /// (G-06).
    fn load(&mut self, pack: &BrickPack) -> LocalFuture<StoredData>;
    /// Each frame: stores the world a short time after a change, stores changed
    /// preferences, and does the work of the three buttons.
    fn update(&mut self, ctx: &mut SaveContext, dt: f64);
    /// B-06: the button "Download world".
    fn request_download(&mut self);
    /// B-06: the button "Open world". The service shows the file dialog.
    fn request_open(&mut self);
    /// B-06: the button "New world".
    fn request_new_world(&mut self);
}
