//! The UI contract. The `brick-ui` crate implements it.
//!
//! `brick-ui` owns the HTML layer above the game: the main panel (UI-01), the
//! pickers, the crosshair and the shared style. Other modules get a container for
//! their own panels, for example the studio panel (OBJ-04), the Object Control box
//! (REM-02) and the start screen (B-09). Their HTML uses the CSS classes that the
//! `brick-ui` crate documents.

use crate::camera::CameraRig;
use crate::input::InputSource;
use crate::pack::BrickPack;
use crate::save::SaveService;
use crate::state::GameState;
use crate::terrain::Terrain;
use crate::tools::ToolStatus;
use crate::world::World;

/// The id of the `<canvas>` element in `web/index.html`. The renderer draws on it and
/// the input module captures the mouse on it.
pub const CANVAS_ID: &str = "game";
/// The id of the element in `web/index.html` that contains all HTML of the UI.
pub const UI_ROOT_ID: &str = "ui";
/// The id of the element that shows an error that stops the game. `brickgame` owns it.
pub const FATAL_ID: &str = "fatal";

/// Where a panel of a different module goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiSlot {
    /// At the left edge.
    Left,
    /// At the right edge.
    Right,
    /// At the screen center.
    Center,
    /// The full screen.
    Full,
}

/// What the UI reads and changes in one frame.
pub struct UiFrame<'a> {
    /// The UI changes the state for clicks in the pickers and in the panel.
    pub state: &'a mut GameState,
    /// Brick counts (UI-07).
    pub world: &'a World,
    /// Names and images of the bricks.
    pub pack: &'a BrickPack,
    /// Chunk count (UI-02).
    pub terrain: &'a dyn Terrain,
    /// Position (UI-02).
    pub camera: &'a dyn CameraRig,
    /// Key labels (UI-06), and the capture of the mouse after a picker (G-15).
    pub input: &'a mut dyn InputSource,
    /// The three world buttons of the panel (B-06).
    pub save: &'a mut dyn SaveService,
    /// The label below the crosshair (C-06, G-11).
    pub tool_status: &'a ToolStatus,
    /// UI-02.
    pub fps: f32,
    /// Seconds since the frame before.
    pub dt: f64,
}

/// The HTML layer above the game.
pub trait UiHost {
    /// Makes a container in the UI layer and returns the id of its HTML element.
    /// `name` must be unique, for example "studio".
    fn mount(&mut self, name: &str, slot: UiSlot) -> String;
    /// G-15, B-04: shows a text such as "Click to continue" at the screen center.
    /// `None` hides it.
    fn set_prompt(&mut self, text: Option<&str>);
    /// Each frame: handles clicks and updates live data (UI-02).
    fn update(&mut self, frame: &mut UiFrame);
}
