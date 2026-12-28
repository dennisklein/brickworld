//! The Terrain tool: places and deletes boxes of terrain blocks (TER, C-09, C-10).
//!
//! | State       | Left button            | Right button          |
//! | ----------- | ---------------------- | --------------------- |
//! | No drag     | starts a place drag    | starts a delete drag  |
//! | Place drag  | release: makes blocks  | cancels               |
//! | Delete drag | cancels                | release: deletes      |
//!
//! Esc, a picker, a different tool and a loss of the mouse also cancel. They come here
//! as `Cancel` or through [`Tool::deactivate`].

use crate::area::{Area, Drag, reachable};
use crate::blocks::cells_between;
use brick_core::game::Game;
use brick_core::glam::IVec3;
use brick_core::input::{Action, ActionEvent, ActionPhase};
use brick_core::math::{Aabb, Ray};
use brick_core::render::{Overlay, OverlayBox};
use brick_core::rot::Axis;
use brick_core::snap::{AimHit, SnapContext};
use brick_core::state::ToolId;
use brick_core::terrain::{BlockEdit, BlockValue, CELL_SIZE, Cell, TerrainChangeReason};
use brick_core::terrain::{cell_box, cell_in_world, cell_of_point};
use brick_core::tools::{Tool, ToolStatus};
use brick_core::units::{CHUNK_STUDS, STUD};
use brick_core::world::Frame;
use std::collections::HashSet;

/// The name of the overlay.
const OWNER: &str = "terrain-tool";
/// The thin outline of the cell that a click fills (G-03), and of a place drag.
const PLACE_OUTLINE: [u8; 4] = [255, 255, 255, 200];
/// C-09: the thin red box of a delete drag.
const DELETE_OUTLINE: [u8; 4] = [230, 30, 30, 255];
/// G-03: a block on a brick that is off the grid can be this many cells away from it.
const GAP_CELLS: i32 = 4;

/// What the crosshair points at, for one mouse button.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    /// A click changes this cell. The axis points out of the surface.
    Cell(Cell, Axis),
    /// There is no free cell (G-02).
    Blocked,
    /// The target is too far away (TER-03).
    TooFar,
    /// Nothing, or something that this button does not change.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Place,
    Delete,
}

/// What the overlay shows. The tool sends the overlay only when this changes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Shown {
    #[default]
    Nothing,
    Cell(Cell),
    Place(Cell, Cell, BlockValue),
    Delete(Cell, Cell),
}

/// The Terrain tool.
#[derive(Default)]
pub struct TerrainTool {
    drag: Option<(Mode, Drag)>,
    bricks: BrickCells,
    shown: Shown,
    status: ToolStatus,
}

impl TerrainTool {
    fn show(&mut self, game: &mut Game, shown: Shown) {
        if shown == self.shown {
            return;
        }
        self.shown = shown;
        let outline = |min: Cell, max: Cell, rgba| OverlayBox {
            bounds: Aabb::new(cell_box(min).min, cell_box(max).max),
            rgba,
            outline: true,
        };
        let mut overlay = Overlay::default();
        match shown {
            Shown::Nothing => return game.render.set_overlay(OWNER, None),
            Shown::Cell(cell) => overlay.boxes.push(outline(cell, cell, PLACE_OUTLINE)),
            Shown::Delete(min, max) => overlay.boxes.push(outline(min, max, DELETE_OUTLINE)),
            Shown::Place(min, max, value) => {
                overlay.boxes.push(outline(min, max, PLACE_OUTLINE));
                let free = FreeCells::find(game, &mut self.bricks, min, max);
                overlay.blocks = free.outside().map(|cell| (cell, value)).collect();
            }
        }
        game.render.set_overlay(OWNER, Some(overlay));
    }

    /// Ends the drag and changes nothing. All blocks of a delete drag come back.
    fn cancel(&mut self, game: &mut Game) {
        if self.drag.take().is_some() {
            game.terrain.hide_box(None);
        }
        self.bricks = BrickCells::default();
        self.status = ToolStatus::default();
        self.show(game, Shown::Nothing);
    }

    fn start(&mut self, game: &mut Game, mode: Mode) {
        if !game.state.can_build() {
            return;
        }
        let ray = game.camera.pose().aim_ray();
        let target = match mode {
            Mode::Place => place_target(game),
            Mode::Delete => delete_target(game),
        };
        if let Target::Cell(cell, out) = target {
            self.drag = Some((mode, Drag::new(cell, out, mode == Mode::Place, ray)));
            self.show_drag(game);
        }
    }

    /// Changes the terrain as the player sees it in the preview.
    fn finish(&mut self, game: &mut Game) {
        let Some((mode, drag)) = self.drag else { return };
        let Area { min, max, .. } = drag.area();
        if game.state.can_build() {
            let (edits, reason): (Vec<_>, _) = match mode {
                Mode::Place => {
                    // Examine all bricks again: some can be new since the preview.
                    let free = FreeCells::find(game, &mut BrickCells::default(), min, max);
                    let value = new_block(game);
                    let edits = free.all().map(|cell| BlockEdit { cell, value }).collect();
                    (edits, TerrainChangeReason::Place)
                }
                Mode::Delete => {
                    let value = BlockValue::EMPTY;
                    let edits = cells_between(min, max).map(|cell| BlockEdit { cell, value });
                    (edits.collect(), TerrainChangeReason::Dig)
                }
            };
            game.terrain.set_blocks(&edits, reason);
        }
        self.cancel(game);
    }

    fn show_drag(&mut self, game: &mut Game) {
        let Some((mode, drag)) = self.drag else { return };
        let area = drag.area();
        self.status = ToolStatus {
            label: drag.is_moving().then(|| area.label()),
            at_limit: area.at_limit,
            out_of_reach: false,
        };
        match mode {
            Mode::Place => {
                let value = new_block(game);
                self.show(game, Shown::Place(area.min, area.max, value));
            }
            Mode::Delete => {
                game.terrain.hide_box(Some((area.min, area.max)));
                self.show(game, Shown::Delete(area.min, area.max));
            }
        }
    }
}

impl Tool for TerrainTool {
    fn id(&self) -> ToolId {
        ToolId::Terrain
    }

    fn deactivate(&mut self, game: &mut Game) {
        self.cancel(game);
    }

    fn action(&mut self, game: &mut Game, event: &ActionEvent) {
        let mode = self.drag.map(|(mode, _)| mode);
        match (event.action, event.phase, mode) {
            (Action::Primary, ActionPhase::Press, None) => self.start(game, Mode::Place),
            (Action::Secondary, ActionPhase::Press, None) => self.start(game, Mode::Delete),
            (Action::Primary, ActionPhase::Release, Some(Mode::Place))
            | (Action::Secondary, ActionPhase::Release, Some(Mode::Delete)) => self.finish(game),
            // C-10: the other button cancels. Esc also does (B-04).
            (Action::Primary, ActionPhase::Press, Some(Mode::Delete))
            | (Action::Secondary, ActionPhase::Press, Some(Mode::Place))
            | (Action::Cancel, ActionPhase::Press, Some(_)) => self.cancel(game),
            _ => {}
        }
    }

    fn update(&mut self, game: &mut Game, _dt: f64) {
        if !game.state.can_build() {
            return self.cancel(game);
        }
        if let Some((_, drag)) = &mut self.drag {
            let camera = game.camera.pose();
            let reach = reachable(camera.pos, game.reach());
            drag.update(&camera, game.input.held(Action::BoxHeight), reach);
            return self.show_drag(game);
        }
        let target = place_target(game);
        self.status = ToolStatus {
            label: (target == Target::Blocked).then(|| "Blocked".to_string()),
            at_limit: false,
            out_of_reach: target == Target::TooFar,
        };
        let shown = match target {
            Target::Cell(cell, _) => Shown::Cell(cell),
            _ => Shown::Nothing,
        };
        self.show(game, shown);
    }

    fn status(&self) -> ToolStatus {
        self.status.clone()
    }
}

/// The block that the tool places.
fn new_block(game: &Game) -> BlockValue {
    BlockValue::new(game.state.color, game.state.tile_mode)
}

/// What the crosshair points at, in the reach of the Terrain tool.
fn aim(game: &mut Game) -> Result<AimHit, Target> {
    let camera = game.camera.pose();
    let (low, high) = reachable(camera.pos, game.reach());
    let Some(hit) = game.aim() else {
        // G-13: a pale crosshair says that there is ground, but too far away.
        let Ray { origin, dir } = camera.aim_ray();
        let visible = game.state.settings.render_distance as i32 * CHUNK_STUDS * STUD;
        let ground = game.terrain.raycast(&Ray { origin, dir }, f64::from(visible));
        return Err(if ground.is_some() { Target::TooFar } else { Target::Nothing });
    };
    let point = match hit {
        AimHit::Terrain(hit) => hit.point,
        AimHit::Brick(hit) => hit.point,
    };
    let height = cell_of_point(point).y;
    // One cell more, because the point is on the border between two cells.
    if (low.y - 1..=high.y + 1).contains(&height) { Ok(hit) } else { Err(Target::TooFar) }
}

/// TER-02: the empty cell at the face that the player points at.
fn place_target(game: &mut Game) -> Target {
    let (mut cell, out) = match aim(game) {
        Err(target) => return target,
        Ok(AimHit::Terrain(hit)) => (hit.cell + hit.face.vector(), hit.face),
        // C-03: terrain blocks do not attach to objects.
        Ok(AimHit::Brick(hit)) if hit.brick.frame != Frame::World => return Target::Nothing,
        Ok(AimHit::Brick(hit)) => {
            let out = Axis::nearest(hit.normal);
            (cell_of_point(hit.point + out.vector().as_dvec3() * 0.01), out)
        }
    };
    // G-02 and G-03: the nearest cell on this side without a brick.
    for _ in 0..=GAP_CELLS {
        if !cell_in_world(cell) || !game.terrain.block(cell).is_empty() {
            break;
        }
        if !hits_brick(game, cell, cell) {
            return Target::Cell(cell, out);
        }
        cell += out.vector();
    }
    Target::Blocked
}

/// TER-05: the block that the player points at. This tool does not delete bricks.
fn delete_target(game: &mut Game) -> Target {
    match aim(game) {
        Ok(AimHit::Terrain(hit)) => Target::Cell(hit.cell, hit.face),
        Ok(AimHit::Brick(_)) => Target::Nothing,
        Err(target) => target,
    }
}

/// True if a brick of the world goes into the cells from `min` to `max`.
fn hits_brick(game: &mut Game, min: Cell, max: Cell) -> bool {
    let Game { snap, world, pack, terrain, .. } = game;
    let bounds = Aabb::new(cell_box(min).min, cell_box(max).max);
    snap.box_hits_brick(&SnapContext { world, pack, terrain: &**terrain }, &bounds)
}

fn cell_count(min: Cell, max: Cell) -> i64 {
    (max - min + IVec3::ONE).to_array().into_iter().map(i64::from).product()
}

/// The cells with bricks in the area of a drag. Bricks do not change during a drag, so a
/// larger box examines only its new cells.
#[derive(Default)]
struct BrickCells {
    examined: Option<(Cell, Cell)>,
    cells: HashSet<Cell>,
}

impl BrickCells {
    fn examine(&mut self, game: &mut Game, min: Cell, max: Cell) {
        let Some((old_min, old_max)) = self.examined else {
            self.examined = Some((min, max));
            return self.split(game, min, max);
        };
        let (mut low, mut high) = (min.min(old_min), max.max(old_max));
        // A box with a very different shape: the box around the two can be very large.
        if cell_count(low, high) > 4 * cell_count(min, max) {
            self.examined = Some((min, max));
            return self.split(game, min, max);
        }
        self.examined = Some((low, high));
        // Cut the new parts off, one side after the other.
        for i in 0..3 {
            let mut side = high;
            side[i] = old_min[i] - 1;
            self.split(game, low, side);
            low[i] = old_min[i];
            let mut side = low;
            side[i] = old_max[i] + 1;
            self.split(game, side, high);
            high[i] = old_max[i];
        }
    }

    /// Divides the box until each part has no brick or is one cell.
    fn split(&mut self, game: &mut Game, min: Cell, max: Cell) {
        if min.cmpgt(max).any() || !hits_brick(game, min, max) {
            return;
        }
        if min == max {
            self.cells.insert(min);
            return;
        }
        let size = (max - min) * CELL_SIZE;
        let axis = (0..3).max_by_key(|&i| size[i]).unwrap_or(0);
        let middle = min[axis] + (max[axis] - min[axis]) / 2;
        let (mut first, mut second) = (max, min);
        first[axis] = middle;
        second[axis] = middle + 1;
        self.split(game, min, first);
        self.split(game, second, max);
    }
}

/// The cells of a box that a fill changes: they have no block (TER-04) and no brick
/// (G-02).
struct FreeCells {
    min: Cell,
    size: IVec3,
    /// One value for each cell, in the order of [`cells_between`].
    free: Vec<bool>,
}

impl FreeCells {
    fn find(game: &mut Game, bricks: &mut BrickCells, min: Cell, max: Cell) -> Self {
        bricks.examine(game, min, max);
        let is_free =
            |cell: Cell| game.terrain.block(cell).is_empty() && !bricks.cells.contains(&cell);
        let free = cells_between(min, max).map(is_free).collect();
        Self { min, size: max - min + IVec3::ONE, free }
    }

    /// All free cells.
    fn all(&self) -> impl Iterator<Item = Cell> + '_ {
        let cells = cells_between(self.min, self.min + self.size - IVec3::ONE);
        cells.zip(&self.free).filter(|(_, free)| **free).map(|(cell, _)| cell)
    }

    /// The free cells that are not fully between other free cells. The player cannot see
    /// the other ones, so the preview does not need them.
    fn outside(&self) -> impl Iterator<Item = Cell> + '_ {
        let is_free = |cell: IVec3| {
            let inside = cell.cmpge(IVec3::ZERO).all() && cell.cmplt(self.size).all();
            let index = cell.x + self.size.x * (cell.z + self.size.z * cell.y);
            inside && self.free[index as usize]
        };
        self.all().filter(move |cell| {
            Axis::ALL.iter().any(|side| !is_free(*cell - self.min + side.vector()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::BlockTerrain;
    use brick_core::camera::CameraPose;
    use brick_core::colors::ColorId;
    use brick_core::glam::DVec3;
    use brick_core::null::{FixedCamera, NullRender};
    use brick_core::pack::BrickPack;
    use brick_core::render::{GhostSpec, RenderFrame, RenderHost, TerrainChunkMesh};
    use brick_core::rot::Rot;
    use brick_core::snap::{BrickHit, SnapEngine, SnapRequest, SnapResult, SnapSpace};
    use brick_core::state::{PickerId, Place};
    use brick_core::terrain::ChunkPos;
    use brick_core::tools::ToolHost;
    use brick_core::units::{GROUND_LEVEL_PLATES, PLATE};
    use brick_core::world::{Brick, BrickId, ObjectId};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The top layer of the flat start area.
    const TOP: i32 = GROUND_LEVEL_PLATES - 1;
    const GROUND: f64 = (GROUND_LEVEL_PLATES * PLATE) as f64;

    /// Keeps the overlay of the tool and counts how often the tool sent it.
    #[derive(Default)]
    struct Screen {
        overlay: Option<Overlay>,
        sent: usize,
    }

    struct TestRender(Rc<RefCell<Screen>>);

    impl RenderHost for TestRender {
        fn set_terrain_chunk(&mut self, _chunk: ChunkPos, _mesh: Option<TerrainChunkMesh>) {}
        fn set_ghost(&mut self, _ghost: Option<GhostSpec>) {}
        fn set_overlay(&mut self, owner: &'static str, overlay: Option<Overlay>) {
            assert_eq!(owner, OWNER);
            let mut screen = self.0.borrow_mut();
            screen.overlay = overlay;
            screen.sent += 1;
        }
        fn render(&mut self, frame: &RenderFrame) {
            NullRender.render(frame);
        }
        fn fps(&self) -> f32 {
            0.0
        }
    }

    /// Bricks that are boxes in a frame. A ray hits the top of the first one.
    struct TestSnap(Vec<(Frame, Aabb)>);

    impl SnapEngine for TestSnap {
        fn sync(&mut self, _ctx: &SnapContext) {}
        fn solve(&mut self, _ctx: &SnapContext, _request: &SnapRequest) -> SnapResult {
            unreachable!("the Terrain tool places no bricks")
        }
        fn raycast(
            &mut self,
            _ctx: &SnapContext,
            ray: &Ray,
            max_distance: f64,
            _space: SnapSpace,
        ) -> Option<BrickHit> {
            let (frame, bounds) = *self.0.first()?;
            let distance = (bounds.max.y - ray.origin.y) / ray.dir.y;
            let point = ray.at(distance);
            let brick = Brick {
                id: BrickId(1),
                part: brick_core::pack::PartIndex(0),
                color: ColorId::RED,
                pos: IVec3::ZERO,
                rot: Rot::IDENTITY,
                frame,
                scenery: None,
            };
            let hit = distance > 0.0 && distance < max_distance && bounds.contains(point);
            hit.then_some(BrickHit { brick, point, normal: DVec3::Y, distance })
        }
        fn box_hits_brick(&mut self, _ctx: &SnapContext, bounds: &Aabb) -> bool {
            self.0.iter().any(|(frame, brick)| *frame == Frame::World && brick.overlaps(bounds))
        }
    }

    struct Player {
        game: Game,
        host: ToolHost,
        screen: Rc<RefCell<Screen>>,
        eye: DVec3,
    }

    impl Player {
        /// Stands 10 studs above the flat start area.
        fn new() -> Self {
            let screen = Rc::new(RefCell::new(Screen::default()));
            let mut game = Game::null(Rc::new(BrickPack::default()));
            game.terrain = Box::new(BlockTerrain::new(42));
            game.render = Box::new(TestRender(screen.clone()));
            game.state.pointer_locked = true;
            let mut host = ToolHost::new();
            host.register(Box::new(TerrainTool::default()));
            let eye = DVec3::new(10.0, GROUND + 200.0, 10.0);
            Self { game, host, screen, eye }
        }

        /// Turns the camera to a point.
        fn look_at(&mut self, point: DVec3) {
            let d = (point - self.eye).normalize();
            let pose = CameraPose { pos: self.eye, yaw: (-d.x).atan2(-d.z), pitch: d.y.asin() };
            self.game.camera = Box::new(FixedCamera::new(pose));
        }

        /// Looks at the center of the top of a cell on the ground level.
        fn look_at_ground(&mut self, x: i32, z: i32) {
            self.look_at(DVec3::new(f64::from(x * STUD + 10), GROUND, f64::from(z * STUD + 10)));
        }

        fn frame(&mut self) {
            self.host.update(&mut self.game, 0.016);
            self.game.input.end_frame();
        }

        fn press(&mut self, action: Action) {
            self.game.input.press(action);
            self.frame();
        }

        fn release(&mut self, action: Action) {
            self.game.input.release(action);
            self.frame();
        }

        fn block(&self, x: i32, y: i32, z: i32) -> BlockValue {
            self.game.terrain.block(IVec3::new(x, y, z))
        }

        /// The blocks above the ground in the start area.
        fn built(&self) -> Vec<Cell> {
            let area = (IVec3::new(-20, TOP + 1, -20), IVec3::new(20, TOP + 20, 20));
            let built = |cell: &Cell| !self.game.terrain.block(*cell).is_empty();
            cells_between(area.0, area.1).filter(built).collect()
        }

        fn preview(&self) -> Vec<Cell> {
            let screen = self.screen.borrow();
            let blocks = screen.overlay.iter().flat_map(|overlay| &overlay.blocks);
            blocks.map(|(cell, _)| *cell).collect()
        }

        fn label(&self) -> Option<String> {
            self.game.tool_status.label.clone()
        }

        fn is_as_new(&self) -> bool {
            self.game.terrain.revision() == 0
        }
    }

    #[test]
    fn ter_01_ter_02_a_click_puts_one_block_or_tile_on_the_face() {
        let mut player = Player::new();
        player.look_at_ground(2, -5);
        player.frame();
        assert_eq!(player.screen.borrow().overlay.as_ref().unwrap().boxes.len(), 1);
        player.press(Action::Primary);
        assert!(player.is_as_new(), "the block comes when the button goes up");
        assert_eq!(player.label(), None, "a click has no size label");
        player.release(Action::Primary);
        assert_eq!(player.built(), [IVec3::new(2, TOP + 1, -5)]);
        assert_eq!(player.block(2, TOP + 1, -5), BlockValue::new(ColorId::RED, false));

        // T again sets tile mode, and the next block is a tile on the first one.
        player.press(Action::ToolTerrain);
        player.look_at(DVec3::new(50.0, GROUND + 8.0, -90.0));
        player.press(Action::Primary);
        player.release(Action::Primary);
        assert_eq!(player.block(2, TOP + 2, -5), BlockValue::new(ColorId::RED, true));
        assert_eq!(player.game.terrain.changes().len(), 2);
        assert_eq!(player.game.terrain.changes()[0].reason, TerrainChangeReason::Place);

        // The side of the first block.
        player.look_at(DVec3::new(50.0, GROUND + 4.0, -80.0));
        player.press(Action::Primary);
        player.release(Action::Primary);
        assert!(!player.block(2, TOP + 1, -4).is_empty());
    }

    #[test]
    fn ter_04_ter_09_a_left_drag_fills_only_empty_cells_and_shows_them_before() {
        let mut player = Player::new();
        let old = BlockValue::new(ColorId::GRAY, true);
        let edit = BlockEdit { cell: IVec3::new(3, TOP + 1, -4), value: old };
        player.game.terrain.set_blocks(&[edit], TerrainChangeReason::Place);
        player.look_at_ground(5, -7);
        player.press(Action::Primary);
        player.look_at_ground(2, -3);
        player.frame();
        assert_eq!(player.label().as_deref(), Some("4 × 5 × 1, 20 blocks"));
        assert_eq!(player.preview().len(), 19);
        let sent = player.screen.borrow().sent;
        player.frame();
        assert_eq!(player.screen.borrow().sent, sent, "no change, no new preview");
        player.release(Action::Primary);
        assert_eq!(player.built().len(), 20);
        assert_eq!(player.block(3, TOP + 1, -4), old);
        assert_eq!(player.preview().len(), 0);
        assert_eq!(player.label(), None);
    }

    #[test]
    fn ter_05_c_09_a_right_drag_deletes_when_the_button_goes_up() {
        let mut player = Player::new();
        player.look_at_ground(0, -4);
        player.press(Action::Secondary);
        player.look_at_ground(3, -6);
        player.frame();
        // The blocks are still there. The terrain only hides them.
        assert!(player.is_as_new());
        {
            let screen = player.screen.borrow();
            let overlay = screen.overlay.as_ref().unwrap();
            assert!(overlay.blocks.is_empty());
            assert_eq!((overlay.boxes[0].rgba, overlay.boxes[0].outline), (DELETE_OUTLINE, true));
        }
        player.release(Action::Secondary);
        assert!(player.block(0, TOP, -4).is_empty() && player.block(3, TOP, -6).is_empty());
        assert!(!player.block(0, TOP - 1, -4).is_empty() && !player.block(4, TOP, -4).is_empty());
        let change = player.game.terrain.changes()[0];
        assert_eq!((change.count, change.reason), (12, TerrainChangeReason::Dig));
    }

    #[test]
    fn ter_06_ter_07_c_10_the_other_button_esc_and_a_lost_mouse_cancel_a_drag() {
        for (button, other) in
            [(Action::Primary, Action::Secondary), (Action::Secondary, Action::Primary)]
        {
            for how in 0..4 {
                let mut player = Player::new();
                player.look_at_ground(0, -4);
                player.press(button);
                player.look_at_ground(5, -8);
                player.frame();
                match how {
                    0 => player.press(other),
                    1 => player.press(Action::Cancel),
                    2 => {
                        // Alt+Tab: the releases and the free mouse come in one frame.
                        player.game.state.pointer_locked = false;
                        player.game.input.release_all();
                        player.frame();
                        player.game.state.pointer_locked = true;
                    }
                    _ => player.press(Action::PickColor),
                }
                player.game.state.picker = None::<PickerId>;
                player.release(button);
                player.release(other);
                player.frame();
                assert!(player.is_as_new(), "{button:?} {how}");
                assert!(player.preview().is_empty());
                assert_eq!(player.label(), None);
                // The next click works as usual.
                player.press(Action::Primary);
                player.release(Action::Primary);
                assert_eq!(player.built().len(), 1);
            }
        }
    }

    #[test]
    fn ter_08_shift_sets_the_height_with_the_pitch_and_then_the_base_changes_again() {
        let mut player = Player::new();
        player.look_at_ground(0, -8);
        player.press(Action::Primary);
        player.look_at_ground(2, -10);
        player.frame();
        player.press(Action::BoxHeight);
        // The crosshair goes up along the far edge of the box.
        player.look_at(DVec3::new(50.0, GROUND + 28.0, -190.0));
        player.frame();
        let label = player.label().unwrap();
        assert!(label.starts_with("3 × 3 × 4,") || label.starts_with("3 × 3 × 5,"), "{label}");
        // The box stays as it is when the key goes up.
        player.release(Action::BoxHeight);
        assert_eq!(player.label().as_ref(), Some(&label));
        player.release(Action::Primary);
        assert!(label.ends_with(&format!(" {} blocks", player.built().len())), "{label}");
    }

    #[test]
    fn g_02_a_fill_goes_around_world_bricks_and_ignores_objects() {
        let mut player = Player::new();
        let brick =
            Aabb::new(DVec3::new(20.0, GROUND, -120.0), DVec3::new(60.0, GROUND + 24.0, -80.0));
        let object = brick.translated(DVec3::X * 60.0);
        let snap = TestSnap(vec![(Frame::World, brick), (Frame::Object(ObjectId(9)), object)]);
        player.game.snap = Box::new(snap);
        player.look_at_ground(-2, -9);
        player.press(Action::Primary);
        player.look_at_ground(9, -1);
        player.frame();
        // 12 x 9 cells without the 2 x 2 cells of the brick.
        assert_eq!(player.preview().len(), 104);
        player.release(Action::Primary);
        assert_eq!(player.built().len(), 104);
        assert!(
            player.block(1, TOP + 1, -5).is_empty() && !player.block(4, TOP + 1, -5).is_empty()
        );
    }

    #[test]
    fn g_02_a_drag_that_changes_its_shape_examines_each_new_cell() {
        let mut player = Player::new();
        let brick = |x: i32, y: i32, z: i32| {
            let cell = cell_box(IVec3::new(x, y, z));
            (Frame::World, Aabb::new(cell.min + 1.0, cell.max - 1.0))
        };
        let bricks = [(2, 100, 3), (9, 100, 9), (0, 140, 0), (-3, 101, 2), (1, 99, 30)];
        player.game.snap =
            Box::new(TestSnap(bricks.iter().map(|&(x, y, z)| brick(x, y, z)).collect()));
        let start = IVec3::new(0, 100, 0);
        let mut kept = BrickCells::default();
        for end in [(9, 100, 9), (0, 150, 0), (3, 100, 3), (-4, 102, 5), (2, 98, 40), (9, 100, 9)] {
            let end = IVec3::from(end);
            let (min, max) = (start.min(end), start.max(end));
            let cells = FreeCells::find(&mut player.game, &mut kept, min, max);
            let fresh = FreeCells::find(&mut player.game, &mut BrickCells::default(), min, max);
            assert_eq!(cells.free, fresh.free, "{end}");
        }
    }

    #[test]
    fn g_03_a_block_on_a_brick_off_the_grid_goes_into_the_next_free_cell() {
        let mut player = Player::new();
        // The top of this brick is in the middle of a cell.
        let brick =
            Aabb::new(DVec3::new(20.0, GROUND, -120.0), DVec3::new(60.0, GROUND + 20.0, -80.0));
        player.game.snap = Box::new(TestSnap(vec![(Frame::World, brick)]));
        player.look_at(DVec3::new(30.0, GROUND + 20.0, -90.0));
        player.frame();
        let cell = IVec3::new(1, TOP + 4, -5);
        let shown = player.screen.borrow().overlay.as_ref().unwrap().boxes[0];
        assert_eq!((shown.bounds, shown.outline), (cell_box(cell), true));
        player.press(Action::Primary);
        player.release(Action::Primary);
        assert_eq!(player.built(), [cell]);

        // C-03: a terrain block does not attach to an object.
        let mut player = Player::new();
        player.game.snap = Box::new(TestSnap(vec![(Frame::Object(ObjectId(9)), brick)]));
        player.look_at(DVec3::new(30.0, GROUND + 20.0, -90.0));
        player.press(Action::Primary);
        player.release(Action::Primary);
        assert!(player.is_as_new());
    }

    #[test]
    fn ter_03_the_tool_does_nothing_above_its_vertical_reach() {
        let mut player = Player::new();
        player.eye.y = GROUND + f64::from(150 * PLATE);
        player.look_at_ground(0, -1);
        player.press(Action::Primary);
        player.release(Action::Primary);
        player.press(Action::Secondary);
        player.release(Action::Secondary);
        assert!(player.is_as_new());
        assert!(player.game.tool_status.out_of_reach);
        player.eye.y = GROUND + f64::from(140 * PLATE);
        player.look_at_ground(0, -1);
        player.press(Action::Primary);
        player.release(Action::Primary);
        assert_eq!(player.built().len(), 1);
        assert!(!player.game.tool_status.out_of_reach);
    }

    #[test]
    fn b_06_a_second_tab_cannot_change_the_terrain() {
        let mut player = Player::new();
        player.game.state.read_only = true;
        player.look_at_ground(0, -4);
        player.press(Action::Primary);
        player.release(Action::Primary);
        assert!(player.is_as_new());
        assert_eq!(player.screen.borrow().sent, 0);
        // The studio has no Terrain tool.
        player.game.state.read_only = false;
        player.game.state.place = Place::Studio;
        player.press(Action::Primary);
        player.release(Action::Primary);
        assert!(player.is_as_new());
    }

    #[test]
    fn the_preview_leaves_out_blocks_that_the_player_cannot_see() {
        let mut player = Player::new();
        let (min, max) = (IVec3::new(0, TOP + 1, 0), IVec3::new(4, TOP + 5, 4));
        let free = FreeCells::find(&mut player.game, &mut BrickCells::default(), min, max);
        assert_eq!(free.all().count(), 125);
        assert_eq!(free.outside().count(), 125 - 27);
    }
}
