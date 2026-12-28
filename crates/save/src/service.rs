//! When the game saves, and what the three world buttons do. This file has no browser
//! call: [`Browser`] is the part that needs one, and the tests have their own.
//!
//! STORAGE. The browser storage has two slots for world files. Each save writes the
//! slot that is not the latest, so the save before it stays as the last good copy
//! (G-07). A file that the game cannot read back is never stored.
//!
//! ACCESS. Only the first tab stores and builds (B-06). A tab that opened later looks
//! at the world. When the first tab closes, the next tab loads the world again and
//! continues with it.

use crate::format::{FormatError, PartIds, UnknownBricks, decode, encode};
use crate::preferences;
use brick_core::camera::{CameraPlace, CameraPose};
use brick_core::pack::BrickPack;
use brick_core::save::{LocalFuture, SaveContext, SaveService, SaveStatus, StoredData, WorldSave};
use brick_core::state::Place;
use brick_core::terrain::TerrainEdits;
use brick_core::units::AUTOSAVE_DELAY_SECONDS;
use brick_core::world::{EventCursor, Frame, RemoveReason, WorldEvent, WorldSnapshot};
use std::cell::RefCell;
use std::rc::Rc;

/// G-28: a camera that moved, without a different change, waits longer for its save.
/// The game also saves when the player frees the mouse, so a usual exit loses nothing.
const VIEW_DELAY_SECONDS: f64 = 10.0;
/// The time to the next try after the browser refused a save.
const RETRY_SECONDS: f64 = 10.0;
/// The time between two looks at the preferences.
const PREFERENCES_SECONDS: f64 = 0.5;

/// What the browser storage had.
#[derive(Clone, Debug, Default)]
pub struct Storage {
    /// This tab is the first tab.
    pub first_tab: bool,
    /// The browser could not read its storage.
    pub failed: bool,
    /// The slot of the last save.
    pub latest: Option<usize>,
    /// The two world files.
    pub slots: [Option<Vec<u8>>; 2],
}

/// Something that the browser finished.
#[derive(Debug)]
pub enum Event {
    /// The end of [`Browser::store`]. False: the browser refused.
    Stored(bool),
    /// The file that the player selected. `None`: the browser could not read it.
    File(Option<Vec<u8>>),
    /// The answer to [`Browser::ask`].
    Answer(bool),
    /// The tab before this one closed, and this tab is now the first tab.
    TakeOver(Storage),
}

/// A question with the answers "yes" and "cancel".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    /// The text.
    pub text: &'static str,
    /// The label of the button for "yes".
    pub yes: &'static str,
}

const ASK_NEW: Question = Question {
    text: "Start a new world? The world that you have now goes away. \
           To keep it, cancel and use \u{201c}Download world\u{201d} first.",
    yes: "Start a new world",
};
const ASK_OPEN: Question = Question {
    text: "Open this world? The world that you have now goes away. \
           To keep it, cancel and use \u{201c}Download world\u{201d} first.",
    yes: "Open the world",
};

/// A message to the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// B-06.
    OtherTab,
    /// The stored world is from a newer version of the game.
    Newer,
    /// The last save was damaged, and the copy before it is open.
    Restored,
    /// The two saves are damaged.
    Lost,
    /// The browser has no storage for the game.
    NoStorage,
    /// The browser refused a save.
    NotStored,
    /// The selected file is not a world that the game can open.
    BadFile(FormatError),
    /// The browser could not read the selected file.
    FileNotRead,
    /// GEN-02: this number of bricks is not in the brick pack.
    UnknownBricks(usize),
}

impl Notice {
    /// The text for the player.
    pub fn text(self) -> String {
        match self {
            Self::OtherTab => {
                "The game is open in a different tab. You can look around here, \
                but you can build only in the first tab."
            }
            Self::Newer => {
                "A newer version of the game saved your world. Load this page again \
                to get that version. Your world is safe."
            }
            Self::Restored => "The last save of your world is damaged. This is the copy before it.",
            Self::Lost => "The game cannot read your saved world. This is a new world.",
            Self::NoStorage => {
                "The browser does not let the game save your world. Use \
                \u{201c}Download world\u{201d} before you close the page."
            }
            Self::NotStored => {
                "The browser could not save your world. The game tries again. Use \
                \u{201c}Download world\u{201d} to keep your work."
            }
            Self::BadFile(FormatError::NotAWorld) => "This file is not a Brickgame world.",
            Self::BadFile(FormatError::Newer) => {
                "A newer version of the game made this world. \
                Load this page again to get that version."
            }
            Self::BadFile(FormatError::Damaged) => "This world file is damaged.",
            Self::FileNotRead => "The browser could not read this file.",
            Self::UnknownBricks(count) => {
                return format!(
                    "Bricks of this world that the game does not have: {count}. \
                     You cannot see them, but the save keeps them."
                );
            }
        }
        .to_string()
    }
}

/// What the save module needs from the browser. No call waits: the results come later
/// from [`Browser::next_event`].
pub trait Browser {
    /// Reads the storage, one time at the start.
    fn open(&mut self) -> LocalFuture<Storage>;
    /// Writes a world file to a slot and makes it the latest, in one step.
    fn store(&mut self, slot: usize, file: Vec<u8>);
    /// Keeps a damaged file in a different place, for an examination.
    fn set_aside(&mut self, file: Vec<u8>);
    /// The stored text of the preferences.
    fn read_preferences(&self) -> Option<String>;
    /// Stores the text of the preferences.
    fn write_preferences(&mut self, text: &str);
    /// The next finished event.
    fn next_event(&mut self) -> Option<Event>;
    /// Gives the player a world file as a download.
    fn download(&mut self, file: Vec<u8>);
    /// Shows the file dialog of the browser.
    fn choose_file(&mut self);
    /// Shows a question.
    fn ask(&mut self, question: Question);
    /// Shows a message, or hides it.
    fn notify(&mut self, notice: Option<Notice>);
    /// Asks the browser not to delete the data when the disk is full.
    fn keep_data(&mut self);
    /// If the browser must ask before the page closes.
    fn warn_on_exit(&mut self, warn: bool);
    /// G-06.
    fn random_seed(&mut self) -> u32;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    /// `load` is not complete.
    Loading,
    /// The first tab.
    Owner,
    /// B-06: a different tab has the world.
    OtherTab,
    /// The stored world is from a newer version. To store would destroy it.
    Newer,
    /// The storage cannot be read. It can contain a world, so the game does not write.
    NoStorage,
}

/// The result of a look at the storage.
struct Loaded {
    access: Access,
    latest: Option<usize>,
    world: Option<WorldSave>,
    has_world: bool,
    unknown: UnknownBricks,
    damaged: Option<Vec<u8>>,
    notice: Option<Notice>,
}

fn examine(mut storage: Storage, parts: &PartIds) -> Loaded {
    let first = storage.latest.unwrap_or(0) % 2;
    let mut loaded = Loaded {
        access: match (storage.first_tab, storage.failed) {
            (false, _) => Access::OtherTab,
            (true, true) => Access::NoStorage,
            (true, false) => Access::Owner,
        },
        latest: None,
        world: None,
        has_world: false,
        unknown: UnknownBricks::default(),
        damaged: None,
        notice: None,
    };
    for slot in [first, 1 - first] {
        let Some(file) = storage.slots[slot].take() else { continue };
        match decode(&file, parts) {
            Ok((world, unknown)) => {
                loaded.latest = Some(slot);
                loaded.world = Some(world);
                loaded.has_world = true;
                loaded.unknown = unknown;
                break;
            }
            Err(FormatError::Newer) => {
                loaded.access = Access::Newer;
                break;
            }
            Err(_) => loaded.damaged = loaded.damaged.or(Some(file)),
        }
    }
    loaded.notice = match loaded.access {
        Access::OtherTab => Some(Notice::OtherTab),
        Access::Newer => Some(Notice::Newer),
        Access::NoStorage => Some(Notice::NoStorage),
        _ if loaded.damaged.is_some() && loaded.has_world => Some(Notice::Restored),
        _ if loaded.damaged.is_some() => Some(Notice::Lost),
        _ => unknown_notice(&loaded.unknown),
    };
    loaded
}

fn unknown_notice(unknown: &UnknownBricks) -> Option<Notice> {
    let count = unknown.bricks.len();
    (count > 0).then_some(Notice::UnknownBricks(count))
}

/// The state of the game at one moment, to find changes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Mark {
    /// The revisions of the world and the terrain.
    edits: (u64, u64),
    /// G-28: the cameras and the place.
    view: (CameraPose, CameraPose, bool),
}

impl Mark {
    fn of(ctx: &SaveContext) -> Self {
        let pose = |place| ctx.camera.stored_pose(place);
        Self {
            edits: (ctx.world.revision(), ctx.terrain.revision()),
            view: (
                pose(CameraPlace::World),
                pose(CameraPlace::Studio),
                ctx.state.place == Place::Studio,
            ),
        }
    }
}

struct Write {
    mark: Mark,
    slot: usize,
    /// It started during remote control.
    flight: bool,
}

/// What replaces the world after the question.
enum Replacement {
    New,
    Open(Box<(WorldSave, UnknownBricks)>),
}

/// The save service. `B` is the browser.
pub struct Saver<B> {
    browser: B,
    access: Access,
    /// `load` puts its result here for the first frame.
    loaded: Rc<RefCell<Option<Loaded>>>,
    latest: Option<usize>,
    unknown: UnknownBricks,
    /// The reader of changes for `unknown`.
    changes: EventCursor,

    /// What the storage has. `None`: it has not this world.
    stored: Option<Mark>,
    writing: Option<Write>,
    edit_wait: f64,
    view_wait: f64,
    /// Save without a wait.
    flush: bool,
    failed: bool,
    retry_wait: f64,
    /// A change of bricks or terrain is not stored.
    pending: bool,
    /// `Mark::edits` when the world came into the game.
    start: (u64, u64),
    /// The player changed something in this session.
    edited: bool,
    /// Only the movement of the flying object is not stored.
    only_flight: bool,
    asked_to_keep: bool,
    had_mouse: bool,

    preferences: Option<String>,
    preferences_wait: f64,

    wants_download: bool,
    wants_new: bool,
    wants_open: bool,
    question: Option<Replacement>,
}

impl<B: Browser> Saver<B> {
    /// A service that did not load.
    pub fn new(browser: B) -> Self {
        Self {
            browser,
            access: Access::Loading,
            loaded: Rc::default(),
            latest: None,
            unknown: UnknownBricks::default(),
            changes: EventCursor::default(),
            stored: None,
            writing: None,
            edit_wait: 0.0,
            view_wait: 0.0,
            flush: false,
            failed: false,
            retry_wait: 0.0,
            pending: false,
            start: (0, 0),
            edited: false,
            only_flight: false,
            asked_to_keep: false,
            had_mouse: false,
            preferences: None,
            preferences_wait: 0.0,
            wants_download: false,
            wants_new: false,
            wants_open: false,
            question: None,
        }
    }

    fn can_replace(&self) -> bool {
        matches!(self.access, Access::Owner | Access::NoStorage) && self.question.is_none()
    }

    /// Continues with the data of the storage. The world of `loaded` is in the game.
    fn begin(&mut self, loaded: Loaded, ctx: &SaveContext) {
        self.access = loaded.access;
        self.latest = loaded.latest;
        self.unknown = loaded.unknown;
        let mark = Mark::of(ctx);
        self.start = mark.edits;
        // Without storage, `stored` is what the player has as a file, or the start.
        let known = loaded.has_world || loaded.access == Access::NoStorage;
        self.stored = known.then_some(mark);
        self.browser.notify(loaded.notice);
        if let (Access::Owner, Some(file)) = (loaded.access, loaded.damaged) {
            self.browser.set_aside(file);
        }
    }

    fn handle(&mut self, event: Event, ctx: &mut SaveContext) {
        match event {
            Event::Stored(ok) => {
                let Some(write) = self.writing.take() else { return };
                if ok {
                    self.stored = Some(write.mark);
                    self.latest = Some(write.slot);
                    self.only_flight |= write.flight;
                    if std::mem::take(&mut self.failed) {
                        self.browser.notify(None);
                    }
                } else {
                    self.refused();
                }
            }
            Event::File(None) => self.browser.notify(Some(Notice::FileNotRead)),
            Event::File(Some(file)) => {
                if !self.can_replace() {
                    return;
                }
                match decode(&file, &PartIds::new(ctx.pack)) {
                    Ok(world) => self.propose(Replacement::Open(Box::new(world)), ctx),
                    Err(error) => self.browser.notify(Some(Notice::BadFile(error))),
                }
            }
            Event::Answer(yes) => {
                if let (Some(replacement), true) = (self.question.take(), yes) {
                    self.replace(replacement, ctx);
                }
            }
            Event::TakeOver(storage) => {
                let mut loaded = examine(storage, &PartIds::new(ctx.pack));
                if let Some(world) = loaded.world.take() {
                    show(&world, ctx);
                }
                self.begin(loaded, ctx);
                // The first tab can have newer preferences than this tab.
                self.preferences = self.browser.read_preferences();
                if let Some(stored) = self.preferences.as_deref().and_then(preferences::from_json) {
                    ctx.state.apply_preferences(&stored, ctx.pack);
                }
            }
        }
    }

    /// Asks first if the player has something to lose.
    fn propose(&mut self, replacement: Replacement, ctx: &mut SaveContext) {
        let now = WorldSave::capture(ctx);
        let scenery = now.world.scenery_removed.len() + now.world.scenery_painted.len();
        let bricks = now.world.bricks.len() + self.unknown.bricks.len();
        if bricks + scenery + now.terrain.chunks.len() == 0 {
            return self.replace(replacement, ctx);
        }
        self.browser.ask(match replacement {
            Replacement::New => ASK_NEW,
            Replacement::Open(_) => ASK_OPEN,
        });
        self.question = Some(replacement);
    }

    fn replace(&mut self, replacement: Replacement, ctx: &mut SaveContext) {
        let (world, unknown) = match replacement {
            Replacement::Open(world) => *world,
            Replacement::New => {
                // SAV-04, G-06. The settings are not in the world, so they stay (G-24).
                let seed = self.browser.random_seed();
                let mut world = WorldSave {
                    seed,
                    terrain: TerrainEdits::default(),
                    world: WorldSnapshot::default(),
                    in_studio: false,
                    ..WorldSave::capture(ctx)
                };
                // The terrain knows the start point after it has the seed.
                ctx.terrain.reset(seed, &world.terrain);
                world.camera_world =
                    CameraPose { pos: ctx.terrain.start_point(), yaw: 0.0, pitch: 0.0 };
                (world, UnknownBricks::default())
            }
        };
        show(&world, ctx);
        self.unknown = unknown;
        self.browser.notify(unknown_notice(&self.unknown));
        self.edited = true;
        self.flush = true;
        if self.access == Access::Owner {
            self.stored = None;
        }
    }

    fn file(&self, ctx: &SaveContext) -> Vec<u8> {
        encode(&WorldSave::capture(ctx), &self.unknown, ctx.pack)
    }

    /// Unknown bricks are not in the store, so this does with them what the store does
    /// with the other bricks of their frame.
    fn follow_changes(&mut self, ctx: &SaveContext) {
        let UnknownBricks { bricks, objects } = &mut self.unknown;
        for event in ctx.world.events_since(&mut self.changes).unwrap_or_default() {
            match event {
                WorldEvent::ObjectSpawned { object, .. } => {
                    let studio = bricks.iter_mut().filter(|(_, b)| b.frame == Frame::Studio);
                    studio.for_each(|(_, brick)| brick.frame = Frame::Object(object.id));
                }
                WorldEvent::BrickRemoved {
                    brick: gone,
                    reason: RemoveReason::Object | RemoveReason::Discard,
                } => bricks.retain(|(_, brick)| brick.frame != gone.frame),
                // The player deleted the last brick that the game shows.
                WorldEvent::ObjectRemoved(object)
                    if bricks.iter().any(|(_, b)| b.frame == Frame::Object(object.id)) =>
                {
                    objects.push(*object);
                }
                _ => {}
            }
        }
    }

    fn refused(&mut self) {
        self.failed = true;
        self.retry_wait = RETRY_SECONDS;
        self.flush = true;
        self.browser.notify(Some(Notice::NotStored));
    }

    fn autosave(&mut self, ctx: &SaveContext, dt: f64) {
        let mark = Mark::of(ctx);
        let edits = self.stored.is_none_or(|stored| stored.edits != mark.edits);
        let view = self.stored.is_none_or(|stored| stored.view != mark.view);
        self.pending = edits;
        self.edited |= mark.edits != self.start;
        self.edit_wait = if edits { self.edit_wait + dt } else { 0.0 };
        self.view_wait = if view { self.view_wait + dt } else { 0.0 };
        self.retry_wait -= dt;

        let flight = matches!(ctx.state.place, Place::Remote(_));
        if !flight {
            self.only_flight = !edits;
        }

        // The player frees the mouse before a change of the tab or a close of the page.
        let freed = self.had_mouse && !ctx.state.pointer_locked;
        self.had_mouse = ctx.state.pointer_locked;
        self.flush = (self.flush || freed) && (edits || view);

        let due = self.flush
            || self.edit_wait >= AUTOSAVE_DELAY_SECONDS
            || self.view_wait >= VIEW_DELAY_SECONDS;
        let free = self.access == Access::Owner && self.writing.is_none();
        if !(due && free && (!self.failed || self.retry_wait <= 0.0)) {
            return;
        }
        self.edit_wait = 0.0;
        self.view_wait = 0.0;
        self.flush = false;
        let file = self.file(ctx);
        // A file that cannot be read back must not replace a good copy.
        if decode(&file, &PartIds::new(ctx.pack)).is_err() {
            return self.refused();
        }
        let slot = self.latest.map_or(0, |latest| 1 - latest);
        self.writing = Some(Write { mark, slot, flight });
        self.browser.store(slot, file);
    }

    fn save_preferences(&mut self, ctx: &SaveContext, dt: f64) {
        self.preferences_wait -= dt;
        if self.preferences_wait > 0.0 || ctx.state.read_only {
            return;
        }
        self.preferences_wait = PREFERENCES_SECONDS;
        let text = preferences::to_json(&ctx.state.preferences(ctx.pack));
        if self.preferences.as_ref() != Some(&text) {
            self.browser.write_preferences(&text);
            self.preferences = Some(text);
        }
    }
}

/// Puts a world from [`decode`] into the game, with its camera.
fn show(world: &WorldSave, ctx: &mut SaveContext) {
    world.apply(ctx).expect("decode returns only consistent worlds");
    let place = if world.in_studio { CameraPlace::Studio } else { CameraPlace::World };
    ctx.camera.set_pose(ctx.camera.stored_pose(place));
}

impl<B: Browser> SaveService for Saver<B> {
    fn status(&self) -> SaveStatus {
        match self.access {
            Access::OtherTab | Access::Newer => SaveStatus::ReadOnly,
            Access::NoStorage => SaveStatus::Error,
            _ if self.failed => SaveStatus::Error,
            _ if self.pending => SaveStatus::Pending,
            _ => SaveStatus::Idle,
        }
    }

    fn load(&mut self, pack: &BrickPack) -> LocalFuture<StoredData> {
        let parts = PartIds::new(pack);
        self.preferences = self.browser.read_preferences();
        let preferences = self.preferences.as_deref().and_then(preferences::from_json);
        let storage = self.browser.open();
        let result = self.loaded.clone();
        Box::pin(async move {
            let mut loaded = examine(storage.await, &parts);
            let world = loaded.world.take();
            *result.borrow_mut() = Some(loaded);
            StoredData { preferences, world }
        })
    }

    fn update(&mut self, ctx: &mut SaveContext, dt: f64) {
        let loaded = self.loaded.borrow_mut().take();
        if let Some(loaded) = loaded {
            self.begin(loaded, ctx);
        }
        if self.access == Access::Loading {
            return;
        }
        self.follow_changes(ctx);
        while let Some(event) = self.browser.next_event() {
            self.handle(event, ctx);
        }
        if std::mem::take(&mut self.wants_download) {
            let file = self.file(ctx);
            self.browser.download(file);
            if self.access == Access::NoStorage {
                self.stored = Some(Mark::of(ctx));
            }
        }
        let wants_new = std::mem::take(&mut self.wants_new);
        if std::mem::take(&mut self.wants_open) || (wants_new && !self.can_replace()) {
            // The button did nothing. The notice says why, also after the player closed it.
            match self.access {
                Access::OtherTab => self.browser.notify(Some(Notice::OtherTab)),
                Access::Newer => self.browser.notify(Some(Notice::Newer)),
                _ => {}
            }
        } else if wants_new {
            self.propose(Replacement::New, ctx);
        }
        ctx.state.read_only = matches!(self.access, Access::OtherTab | Access::Newer);

        self.autosave(ctx, dt);
        self.save_preferences(ctx, dt);
        // Some browsers show a question for this, so it waits for a change of the player
        // and for a free mouse.
        if self.edited
            && self.access == Access::Owner
            && !self.asked_to_keep
            && !ctx.state.pointer_locked
        {
            self.asked_to_keep = true;
            self.browser.keep_data();
        }
        // A flight changes the world in each frame. Its last 2 seconds are not work.
        let only_flight = self.only_flight
            && matches!(ctx.state.place, Place::Remote(_))
            && self.status() != SaveStatus::Error;
        self.browser
            .warn_on_exit(self.pending && self.edited && !ctx.state.read_only && !only_flight);
    }

    fn request_download(&mut self) {
        self.wants_download = true;
    }

    fn request_open(&mut self) {
        // The browser shows the dialog only a short time after a click: do not wait.
        if self.can_replace() {
            self.browser.choose_file();
        } else {
            self.wants_open = true;
        }
    }

    fn request_new_world(&mut self) {
        self.wants_new = true;
    }
}

#[cfg(test)]
mod tests;
