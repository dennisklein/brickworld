use super::*;
use crate::testing::house;
use brick_core::colors::ColorId;
use brick_core::game::Game;
use brick_core::glam::{DVec3, IVec3};
use brick_core::pack::PartIndex;
use brick_core::rot::Rot;
use brick_core::save::SAVE_VERSION;
use brick_core::state::ToolId;
use brick_core::terrain::{BlockEdit, BlockValue, TerrainChangeReason};
use brick_core::world::{BrickInit, Frame, ObjectId};
use brick_fixtures::{FlatTerrain, fixture_pack};
use std::collections::VecDeque;
use std::task::{Context, Poll, Waker};

/// The storage of a browser, and what the service did with it.
#[derive(Default)]
struct Disk {
    storage: Storage,
    preferences: Option<String>,
    aside: Option<Vec<u8>>,
    events: VecDeque<Event>,
    /// The browser refuses each save.
    full: bool,
    /// The browser does not finish a save.
    slow: bool,
    saves: usize,
    downloads: Vec<Vec<u8>>,
    file_dialogs: usize,
    question: Option<Question>,
    notice: Option<Notice>,
    keep: bool,
    warn: bool,
}

struct FakeBrowser(Rc<RefCell<Disk>>);

impl Browser for FakeBrowser {
    fn open(&mut self) -> LocalFuture<Storage> {
        Box::pin(std::future::ready(self.0.borrow().storage.clone()))
    }
    fn store(&mut self, slot: usize, file: Vec<u8>) {
        let mut disk = self.0.borrow_mut();
        if disk.slow {
            return;
        }
        let ok = !disk.full;
        if ok {
            disk.storage.slots[slot] = Some(file);
            disk.storage.latest = Some(slot);
            disk.saves += 1;
        }
        disk.events.push_back(Event::Stored(ok));
    }
    fn set_aside(&mut self, file: Vec<u8>) {
        self.0.borrow_mut().aside = Some(file);
    }
    fn read_preferences(&self) -> Option<String> {
        self.0.borrow().preferences.clone()
    }
    fn write_preferences(&mut self, text: &str) {
        self.0.borrow_mut().preferences = Some(text.into());
    }
    fn next_event(&mut self) -> Option<Event> {
        self.0.borrow_mut().events.pop_front()
    }
    fn download(&mut self, file: Vec<u8>) {
        self.0.borrow_mut().downloads.push(file);
    }
    fn choose_file(&mut self) {
        self.0.borrow_mut().file_dialogs += 1;
    }
    fn ask(&mut self, question: Question) {
        self.0.borrow_mut().question = Some(question);
    }
    fn notify(&mut self, notice: Option<Notice>) {
        self.0.borrow_mut().notice = notice;
    }
    fn keep_data(&mut self) {
        self.0.borrow_mut().keep = true;
    }
    fn warn_on_exit(&mut self, warn: bool) {
        self.0.borrow_mut().warn = warn;
    }
    fn random_seed(&mut self) -> u32 {
        777
    }
}

/// One open page.
struct Tab {
    game: Game,
    saver: Saver<FakeBrowser>,
    disk: Rc<RefCell<Disk>>,
}

impl Tab {
    /// Starts the game as `brickgame` does.
    fn open(disk: &Rc<RefCell<Disk>>) -> Self {
        Self::with_pack(disk, fixture_pack())
    }

    fn with_pack(disk: &Rc<RefCell<Disk>>, pack: BrickPack) -> Self {
        let mut saver = Saver::new(FakeBrowser(disk.clone()));
        let mut load = saver.load(&pack);
        let Poll::Ready(stored) = load.as_mut().poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("the fake browser does not wait")
        };
        let mut game = Game::null(Rc::new(pack));
        game.terrain = Box::new(FlatTerrain::new(5));
        if let Some(preferences) = &stored.preferences {
            game.state.apply_preferences(preferences, &game.pack);
        }
        let mut tab = Self { game, saver, disk: disk.clone() };
        if let Some(world) = &stored.world {
            tab.with(|_, ctx| world.apply(ctx).unwrap());
        }
        tab.frame(0.0);
        tab
    }

    fn with<T>(&mut self, act: impl FnOnce(&mut Saver<FakeBrowser>, &mut SaveContext) -> T) -> T {
        let game = &mut self.game;
        let mut ctx = SaveContext {
            state: &mut game.state,
            world: &mut game.world,
            pack: &game.pack,
            terrain: &mut *game.terrain,
            camera: &mut *game.camera,
        };
        act(&mut self.saver, &mut ctx)
    }

    fn frame(&mut self, dt: f64) {
        self.with(|saver, ctx| saver.update(ctx, dt));
    }

    /// Runs frames of 0.1 seconds.
    fn wait(&mut self, seconds: f64) {
        (0..(seconds * 10.0).round() as usize).for_each(|_| self.frame(0.1));
    }

    fn add_brick(&mut self) {
        let n = self.game.world.player_brick_count() as i32;
        let init = BrickInit {
            part: PartIndex(1),
            color: ColorId::RED,
            pos: IVec3::new(n * 100, 800, 0),
            rot: Rot::IDENTITY,
            frame: Frame::World,
        };
        self.game.world.add_brick(init).unwrap();
    }

    fn capture(&mut self) -> WorldSave {
        self.with(|_, ctx| WorldSave::capture(ctx))
    }

    fn saves(&self) -> usize {
        self.disk.borrow().saves
    }

    fn notice(&self) -> Option<Notice> {
        self.disk.borrow().notice
    }
}

fn disk() -> Rc<RefCell<Disk>> {
    let storage = Storage { first_tab: true, ..Storage::default() };
    Rc::new(RefCell::new(Disk { storage, ..Disk::default() }))
}

/// A disk with a world of `count` bricks, and no open page.
fn disk_with_bricks(count: usize) -> Rc<RefCell<Disk>> {
    let disk = disk();
    let mut tab = Tab::open(&disk);
    for _ in 0..count {
        tab.add_brick();
        tab.wait(2.2);
    }
    assert_eq!(tab.saver.status(), SaveStatus::Idle);
    disk
}

#[test]
fn sav_01_and_b_06_a_change_is_stored_2_seconds_later_and_is_there_after_a_restart() {
    let disk = disk();
    let mut tab = Tab::open(&disk);
    tab.wait(3.0);
    // G-06: also the seed of a new world without a change.
    assert_eq!((tab.saves(), tab.saver.status()), (1, SaveStatus::Idle));
    tab.wait(20.0);
    assert_eq!(tab.saves(), 1, "no change, no save");
    assert!(!disk.borrow().keep);

    tab.add_brick();
    let cell = IVec3::new(4, 95, 4);
    let edit = BlockEdit { cell, value: BlockValue::new(ColorId::RED, true) };
    tab.game.terrain.set_blocks(&[edit], TerrainChangeReason::Place);
    tab.wait(1.8);
    assert_eq!((tab.saves(), tab.saver.status()), (1, SaveStatus::Pending));
    assert!(disk.borrow().warn, "the browser asks before the page closes");
    tab.wait(0.4);
    assert_eq!((tab.saves(), tab.saver.status()), (2, SaveStatus::Idle));
    assert!(!disk.borrow().warn && disk.borrow().keep);

    let before = tab.capture();
    let mut again = Tab::open(&disk);
    assert_eq!(again.capture(), before);
    assert_eq!(again.game.terrain.block(cell), edit.value);
    again.wait(5.0);
    assert_eq!(again.saves(), 2, "a load is not a change");
}

#[test]
fn b_06_changes_without_a_pause_do_not_delay_the_save() {
    let disk = disk();
    let mut tab = Tab::open(&disk);
    for _ in 0..100 {
        tab.add_brick();
        tab.frame(0.1);
    }
    assert!((4..=5).contains(&tab.saves()), "{} saves in 10 seconds", tab.saves());
}

#[test]
fn g_07_the_game_saves_when_the_player_frees_the_mouse() {
    let disk = disk_with_bricks(1);
    let mut tab = Tab::open(&disk);
    let saves = tab.saves();
    tab.game.state.pointer_locked = true;
    tab.frame(0.1);
    tab.add_brick();
    tab.frame(0.1);
    assert_eq!(tab.saves(), saves);
    tab.game.state.pointer_locked = false;
    tab.frame(0.1);
    assert_eq!(tab.saves(), saves + 1);
}

#[test]
fn g_07_a_damaged_save_opens_the_last_good_copy() {
    let disk = disk_with_bricks(3);
    let latest = disk.borrow().storage.latest.unwrap();
    disk.borrow_mut().storage.slots[latest].as_mut().unwrap().truncate(40);
    let mut tab = Tab::open(&disk);
    assert_eq!(tab.game.world.player_brick_count(), 2);
    assert_eq!(tab.notice(), Some(Notice::Restored));
    assert_eq!(disk.borrow().aside.as_ref().map(Vec::len), Some(40));
    // The next save does not write over the good copy.
    let good = disk.borrow().storage.slots[1 - latest].clone();
    tab.add_brick();
    tab.wait(2.2);
    assert_eq!(disk.borrow().storage.latest, Some(latest));
    assert_eq!(disk.borrow().storage.slots[1 - latest], good);
    assert_eq!(Tab::open(&disk).game.world.player_brick_count(), 3);

    // The two copies are damaged: a new world, and the file stays for an examination.
    disk.borrow_mut().storage.slots = [Some(b"BRKW".to_vec()), Some(Vec::new())];
    let tab = Tab::open(&disk);
    assert_eq!(tab.game.world.player_brick_count(), 0);
    assert_eq!(tab.notice(), Some(Notice::Lost));
}

#[test]
fn g_07_a_world_that_cannot_be_read_back_does_not_replace_a_good_copy() {
    let disk = disk_with_bricks(1);
    let mut tab = Tab::open(&disk);
    let slots = disk.borrow().storage.slots.clone();
    let pose = CameraPose { pos: DVec3::NAN, yaw: 0.0, pitch: 0.0 };
    tab.game.camera.set_stored_pose(CameraPlace::World, pose);
    tab.wait(30.0);
    assert_eq!(disk.borrow().storage.slots, slots);
    assert_eq!(tab.saver.status(), SaveStatus::Error);
}

#[test]
fn g_07_the_studio_build_and_a_flying_object_are_there_after_a_restart() {
    let disk = disk();
    let mut tab = Tab::open(&disk);
    let world = house(&tab.game.pack);
    tab.with(|_, ctx| world.apply(ctx).unwrap());
    let object = tab.game.world.objects().next().unwrap().id;
    tab.game.state.place = Place::Remote(object);
    for step in 0..30 {
        let pos = DVec3::new(f64::from(step) * 7.3, 900.0, 0.0);
        let quat = tab.game.world.object(object).unwrap().quat;
        tab.game.world.move_object(object, pos, quat).unwrap();
        tab.frame(0.1);
    }
    assert!(!disk.borrow().warn, "a flight does not stop the player at the exit");
    tab.wait(2.2);
    let mut again = Tab::open(&disk);
    assert_eq!(again.capture(), tab.capture());
    assert!(again.game.world.frame_len(Frame::Studio) > 0);
    // A restart ends remote control: the object stays at its place in the air.
    assert_eq!(again.game.state.place, Place::World);
    assert_eq!(again.game.world.object(object).unwrap().pos.x, 29.0 * 7.3);
}

#[test]
fn g_28_a_camera_that_moved_is_stored_later_and_is_not_an_unsaved_change() {
    let disk = disk_with_bricks(1);
    let mut tab = Tab::open(&disk);
    let saves = tab.saves();
    let pose = crate::testing::pose(3.0);
    tab.game.camera.set_stored_pose(CameraPlace::World, pose);
    tab.wait(9.0);
    assert_eq!((tab.saves(), tab.saver.status()), (saves, SaveStatus::Idle));
    tab.wait(1.5);
    assert_eq!(tab.saves(), saves + 1);
    assert_eq!(Tab::open(&disk).game.camera.stored_pose(CameraPlace::World), pose);
}

#[test]
fn g_24_preferences_are_stored_and_a_new_world_keeps_them() {
    let disk = disk();
    let mut tab = Tab::open(&disk);
    tab.game.state.settings.night_sky = true;
    tab.game.state.tool = ToolId::Paint;
    tab.game.state.color = ColorId::GRAY;
    tab.saver.request_new_world();
    tab.wait(1.0);
    let again = Tab::open(&disk);
    assert_eq!(again.game.state.color, ColorId::GRAY);
    assert_eq!(again.game.state.tool, ToolId::Paint);
    assert!(again.game.state.settings.night_sky);
}

#[test]
fn sav_04_a_new_world_asks_first_and_has_a_new_seed_and_no_changes() {
    let disk = disk_with_bricks(2);
    let mut tab = Tab::open(&disk);
    tab.game.state.toggle_studio();
    tab.saver.request_new_world();
    tab.frame(0.1);
    assert_eq!(disk.borrow_mut().question.take(), Some(ASK_NEW));
    // A second click during the question does nothing.
    tab.saver.request_new_world();
    disk.borrow_mut().events.push_back(Event::Answer(false));
    tab.frame(0.1);
    tab.frame(0.1);
    assert_eq!(tab.game.world.player_brick_count(), 2);

    disk.borrow_mut().question = None;
    tab.saver.request_new_world();
    tab.frame(0.1);
    disk.borrow_mut().events.push_back(Event::Answer(true));
    tab.frame(0.1);
    assert_eq!(tab.game.world.player_brick_count(), 0);
    assert_eq!((tab.game.terrain.seed(), tab.game.state.place), (777, Place::World));
    assert_eq!(tab.game.camera.pose().pos, tab.game.terrain.start_point());
    // It is stored immediately.
    assert_eq!(Tab::open(&disk).game.terrain.seed(), 777);
}

#[test]
fn sav_04_a_new_world_does_not_ask_when_there_is_nothing_to_lose() {
    let disk = disk();
    let mut tab = Tab::open(&disk);
    tab.saver.request_new_world();
    tab.frame(0.1);
    assert_eq!((disk.borrow().question, tab.game.terrain.seed()), (None, 777));
}

#[test]
fn b_06_a_downloaded_world_opens_again() {
    let disk = disk_with_bricks(2);
    let mut tab = Tab::open(&disk);
    let world = tab.capture();
    tab.saver.request_download();
    tab.frame(0.1);
    let file = disk.borrow_mut().downloads.pop().unwrap();

    // In a different browser, which has its own world.
    let other = disk_with_bricks(5);
    let mut tab = Tab::open(&other);
    tab.saver.request_open();
    assert_eq!(other.borrow().file_dialogs, 1, "the dialog opens in the same call");
    other.borrow_mut().events.push_back(Event::File(Some(file)));
    tab.frame(0.1);
    assert_eq!(tab.game.world.player_brick_count(), 5);
    assert_eq!(other.borrow().question, Some(ASK_OPEN));
    other.borrow_mut().events.push_back(Event::Answer(true));
    tab.frame(0.1);
    assert_eq!(tab.capture(), world);
    assert_eq!(Tab::open(&other).capture(), world);
}

#[test]
fn b_06_a_file_that_is_not_a_world_changes_nothing() {
    let disk = disk_with_bricks(1);
    let mut tab = Tab::open(&disk);
    let before = tab.capture();
    let files = [
        (Some(b"hello".to_vec()), Notice::BadFile(FormatError::NotAWorld)),
        (Some(b"BRKW\xFF\xFF".to_vec()), Notice::BadFile(FormatError::Damaged)),
        (None, Notice::FileNotRead),
    ];
    for (file, notice) in files {
        disk.borrow_mut().events.push_back(Event::File(file));
        tab.frame(0.1);
        assert_eq!(tab.notice(), Some(notice));
        assert!(!notice.text().is_empty());
    }
    assert_eq!((disk.borrow().question, tab.capture()), (None, before));
}

#[test]
fn b_06_only_the_first_tab_can_build_and_the_next_tab_takes_over() {
    let disk = disk_with_bricks(1);
    let mut first = Tab::open(&disk);
    disk.borrow_mut().storage.first_tab = false;
    let mut second = Tab::open(&disk);
    assert!(!first.game.state.read_only && second.game.state.read_only);
    assert_eq!(second.saver.status(), SaveStatus::ReadOnly);
    assert_eq!(second.notice(), Some(Notice::OtherTab));

    // The second tab stores nothing and does not replace its world.
    let (saves, preferences) = (disk.borrow().saves, disk.borrow().preferences.clone());
    second.game.state.color = ColorId::GRAY;
    second.saver.request_new_world();
    second.saver.request_open();
    second.wait(12.0);
    assert_eq!((second.saves(), second.game.world.player_brick_count()), (saves, 1));
    assert_eq!((disk.borrow().file_dialogs, disk.borrow().question), (0, None));
    assert_eq!(disk.borrow().preferences, preferences);

    // The first tab builds and closes. The second tab continues with that world.
    first.add_brick();
    first.wait(2.2);
    let storage = Storage { first_tab: true, ..disk.borrow().storage.clone() };
    disk.borrow_mut().events.push_back(Event::TakeOver(storage));
    second.frame(0.1);
    assert_eq!(second.game.world.player_brick_count(), 2);
    assert!(!second.game.state.read_only);
    assert_eq!((second.notice(), second.saver.status()), (None, SaveStatus::Idle));
    second.add_brick();
    second.wait(2.2);
    assert_eq!(Tab::open(&disk).game.world.player_brick_count(), 3);
}

#[test]
fn b_06_a_refused_save_keeps_the_change_and_tries_again() {
    let disk = disk_with_bricks(1);
    let mut tab = Tab::open(&disk);
    disk.borrow_mut().full = true;
    tab.add_brick();
    tab.wait(2.2);
    assert_eq!((tab.saver.status(), tab.notice()), (SaveStatus::Error, Some(Notice::NotStored)));
    assert!(disk.borrow().warn);
    disk.borrow_mut().full = false;
    tab.wait(10.5);
    assert_eq!((tab.saver.status(), tab.notice()), (SaveStatus::Idle, None));
    assert_eq!(Tab::open(&disk).game.world.player_brick_count(), 2);
}

#[test]
fn a_change_during_a_save_is_not_lost() {
    let disk = disk_with_bricks(1);
    let mut tab = Tab::open(&disk);
    disk.borrow_mut().slow = true;
    tab.add_brick();
    tab.wait(2.2);
    tab.add_brick();
    tab.wait(5.0);
    disk.borrow_mut().slow = false;
    disk.borrow_mut().events.push_back(Event::Stored(true));
    tab.frame(0.1);
    tab.frame(0.1);
    assert_eq!(Tab::open(&disk).game.world.player_brick_count(), 3);
}

#[test]
fn a_storage_that_cannot_be_read_is_not_written() {
    let disk = disk_with_bricks(1);
    disk.borrow_mut().storage.failed = true;
    let slots = std::mem::take(&mut disk.borrow_mut().storage.slots);
    let mut tab = Tab::open(&disk);
    let saves = tab.saves();
    assert_eq!((tab.saver.status(), tab.notice()), (SaveStatus::Error, Some(Notice::NoStorage)));
    tab.add_brick();
    tab.wait(12.0);
    assert_eq!(tab.saves(), saves);
    assert!(disk.borrow().warn && !tab.game.state.read_only);
    // The player can keep the work as a file.
    tab.saver.request_download();
    tab.wait(0.2);
    assert!(!disk.borrow().warn);
    disk.borrow_mut().storage = Storage { first_tab: true, slots, ..Storage::default() };
    assert_eq!(Tab::open(&disk).game.world.player_brick_count(), 1);
}

#[test]
fn a_world_of_a_newer_version_stays_in_the_storage() {
    let disk = disk_with_bricks(1);
    let latest = disk.borrow().storage.latest.unwrap();
    disk.borrow_mut().storage.slots[latest].as_mut().unwrap()[4..6]
        .copy_from_slice(&(SAVE_VERSION + 1).to_le_bytes());
    let slots = disk.borrow().storage.slots.clone();
    let mut tab = Tab::open(&disk);
    assert_eq!((tab.saver.status(), tab.notice()), (SaveStatus::ReadOnly, Some(Notice::Newer)));
    tab.wait(12.0);
    assert!(tab.game.state.read_only);
    assert_eq!(disk.borrow().storage.slots, slots);
}

#[test]
fn gen_02_unknown_bricks_stay_in_the_save_until_a_pack_has_them() {
    let disk = disk_with_bricks(2);
    let mut tab = Tab::with_pack(&disk, BrickPack::default());
    assert_eq!(tab.notice(), Some(Notice::UnknownBricks(2)));
    assert!(tab.game.world.object(ObjectId(1)).is_none());
    tab.game.camera.set_stored_pose(CameraPlace::World, crate::testing::pose(1.0));
    tab.wait(12.0);
    assert_eq!(Tab::open(&disk).game.world.player_brick_count(), 2);
}

#[test]
fn b_06_unsaved_work_warns_also_in_a_new_world_and_during_a_flight() {
    let disk = disk();
    disk.borrow_mut().full = true;
    let mut tab = Tab::open(&disk);
    tab.wait(3.0);
    assert!(!disk.borrow().warn, "a new world without a change is not work");
    tab.add_brick();
    tab.wait(3.0);
    assert!(disk.borrow().warn);
    // During a flight, the save is refused also.
    tab.game.state.place = Place::Remote(ObjectId(9));
    tab.wait(3.0);
    assert!(disk.borrow().warn);

    // A brick just before the flight: warn until a save has it.
    let disk = disk_with_bricks(1);
    let mut tab = Tab::open(&disk);
    tab.add_brick();
    tab.frame(0.1);
    tab.game.state.place = Place::Remote(ObjectId(9));
    tab.frame(0.1);
    assert!(disk.borrow().warn);
    tab.wait(2.2);
    // The object moves.
    tab.add_brick();
    tab.frame(0.1);
    assert_eq!(tab.saver.status(), SaveStatus::Pending);
    assert!(!disk.borrow().warn);
}

#[test]
fn b_06_a_second_tab_without_storage_cannot_build_until_the_first_tab_closes() {
    let disk = disk();
    disk.borrow_mut().storage = Storage { failed: true, ..Storage::default() };
    let mut tab = Tab::open(&disk);
    assert!(tab.game.state.read_only);
    let storage = Storage { first_tab: true, failed: true, ..Storage::default() };
    disk.borrow_mut().events.push_back(Event::TakeOver(storage));
    tab.frame(0.1);
    assert!(!tab.game.state.read_only);
    assert_eq!(tab.notice(), Some(Notice::NoStorage));
}

#[test]
fn g_24_the_next_tab_continues_with_the_preferences_of_the_first_tab() {
    let disk = disk_with_bricks(1);
    let mut first = Tab::open(&disk);
    disk.borrow_mut().storage.first_tab = false;
    let mut second = Tab::open(&disk);
    first.game.state.settings.night_sky = true;
    first.wait(1.0);
    let storage = Storage { first_tab: true, ..disk.borrow().storage.clone() };
    disk.borrow_mut().events.push_back(Event::TakeOver(storage));
    second.frame(0.1);
    second.game.state.color = ColorId::GRAY;
    second.wait(1.0);
    let again = Tab::open(&disk);
    assert!(again.game.state.settings.night_sky);
    assert_eq!(again.game.state.color, ColorId::GRAY);
}

/// A tab with a pack that has only the first brick of `house`, and the disk of it.
fn tab_with_unknown_bricks() -> (Rc<RefCell<Disk>>, Tab) {
    let disk = disk();
    let mut tab = Tab::open(&disk);
    let mut world = house(&tab.game.pack);
    // The studio build has a known brick (id 10) and an unknown brick.
    let extra = brick_core::world::Brick {
        id: brick_core::world::BrickId(world.world.next_id),
        part: PartIndex(1),
        ..*world.world.bricks.last().unwrap()
    };
    world.world.bricks.push(extra);
    world.world.next_id += 1;
    tab.with(|_, ctx| world.apply(ctx).unwrap());
    tab.wait(2.2);
    let small = BrickPack::new(vec![fixture_pack().bricks()[0].clone()]);
    let tab = Tab::with_pack(&disk, small);
    (disk, tab)
}

#[test]
fn gen_02_unknown_bricks_follow_the_studio_build_and_their_object() {
    let bricks = |disk: &Rc<RefCell<Disk>>, frame| {
        Tab::open(disk).game.world.bricks_in(frame).map(|b| b.part.0).collect::<Vec<_>>()
    };
    // A spawn takes the unknown brick along.
    let (disk, mut tab) = tab_with_unknown_bricks();
    let object = tab.game.world.spawn_studio(DVec3::ZERO, Default::default()).unwrap();
    tab.wait(2.2);
    assert_eq!(bricks(&disk, Frame::Object(object.id)), [0, 1]);
    assert_eq!(bricks(&disk, Frame::Studio), [0u16; 0]);

    // Discard empties the full studio.
    let (disk, mut tab) = tab_with_unknown_bricks();
    tab.game.world.discard_studio();
    tab.wait(2.2);
    assert_eq!(bricks(&disk, Frame::Studio), [0u16; 0]);

    // The object of `house` has a known and an unknown brick. If the player deletes the
    // known brick, the unknown brick stays.
    let (disk, mut tab) = tab_with_unknown_bricks();
    let object = *tab.game.world.objects().next().unwrap();
    let frame = Frame::Object(object.id);
    let shown = tab.game.world.bricks_in(frame).next().unwrap().id;
    tab.game.world.remove_brick(shown).unwrap();
    tab.wait(2.2);
    assert_eq!(bricks(&disk, frame), [1]);

    // G-26: the player deletes the full object.
    let (disk, mut tab) = tab_with_unknown_bricks();
    tab.game.world.remove_object(object.id).unwrap();
    tab.wait(2.2);
    assert_eq!(bricks(&disk, frame), [0u16; 0]);
}
