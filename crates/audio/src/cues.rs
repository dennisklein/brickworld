//! Which sound plays when (G-25).

use crate::synth::Sound;
use brick_core::game::{Feature, Game};
use brick_core::glam::DVec3;
use brick_core::terrain::TerrainChangeReason;
use brick_core::units::{FLY_FAST_SPEED_STUDS, STUD};
use brick_core::world::{EventCursor, RemoveReason, WorldEvent};

/// The same sound does not start again before this time. A drag of the mouse can change
/// blocks in each frame.
const REPEAT_SECONDS: f64 = 0.06;
/// A camera that is faster than this did not fly: it went to a different place.
const JUMP_SPEEDS: f64 = 2.0;
/// The flight speed is the mean of approximately this time. A frame can move the camera
/// by the time of the frame before, so the speed of one frame is not exact.
const SPEED_SECONDS: f64 = 0.1;
/// A flight that is slower than this makes no sound.
const SILENT_FLIGHT: f64 = 0.01;
/// The spawn of an object has a deeper sound than a brick.
const SPAWN_PITCH: f32 = 0.6;
/// Each start of a sound changes its pitch by at most this share, so a row of bricks
/// does not sound like a machine.
const PITCH_CHANGE: f32 = 0.06;

/// Plays sounds. The browser part implements it.
pub trait Speaker {
    /// Starts a sound. `pitch` 1 is the usual pitch and speed.
    fn play(&mut self, sound: Sound, pitch: f32);
    /// Each frame: the loudness of all sounds, and the flight speed from 0 to 1.
    fn set(&mut self, volume: f32, flight: f32);
}

/// Reads the changes of each frame and gives the sounds to the speaker.
pub struct Audio<S> {
    speaker: S,
    cursor: EventCursor,
    /// The time since the start of each sound.
    since: [f64; Sound::ALL.len()],
    /// The position of the camera in the frame before.
    camera: Option<DVec3>,
    /// The time of the frame before.
    last_dt: f64,
    /// The way and the time of the last frames. Older frames count less.
    way: f64,
    time: f64,
    starts: u32,
}

impl<S: Speaker> Audio<S> {
    pub fn new(speaker: S) -> Self {
        let since = [f64::INFINITY; Sound::ALL.len()];
        Self {
            speaker,
            cursor: EventCursor::default(),
            since,
            camera: None,
            last_dt: 0.0,
            way: 0.0,
            time: 0.0,
            starts: 0,
        }
    }

    fn play(&mut self, sound: Sound, pitch: f32) {
        let since = &mut self.since[sound as usize];
        if *since < REPEAT_SECONDS {
            return;
        }
        *since = 0.0;
        self.starts = self.starts.wrapping_add(1);
        // The golden ratio spreads the values from 0 to 1.
        let spread = (self.starts as f32 * 0.618_034).fract();
        self.speaker.play(sound, pitch * (1.0 + PITCH_CHANGE * (2.0 * spread - 1.0)));
    }

    /// The flight speed from 0 to 1 (the fast flight). The camera is on the controlled
    /// object during remote control, so this is also the speed of the object.
    fn flight(&mut self, pos: DVec3, dt: f64) -> f32 {
        let step = self.camera.replace(pos).map_or(0.0, |before| pos.distance(before));
        // The way in units of the fast flight in one second.
        let step = step / (FLY_FAST_SPEED_STUDS * f64::from(STUD));
        let longest = std::mem::replace(&mut self.last_dt, dt).max(dt);
        let keep = (-dt / SPEED_SECONDS).exp();
        self.time = self.time * keep + dt;
        self.way = self.way * keep + if step > JUMP_SPEEDS * longest { 0.0 } else { step };
        let share = if self.time > 0.0 { self.way / self.time } else { 0.0 };
        if share < SILENT_FLIGHT { 0.0 } else { share.min(1.0) as f32 }
    }
}

/// The sound of a change of the world, and its pitch.
fn sound_of(event: &WorldEvent) -> Option<(Sound, f32)> {
    match event {
        // Scenery comes and goes with the terrain, without an action of the player.
        WorldEvent::BrickAdded(brick) => brick.scenery.is_none().then_some((Sound::Snap, 1.0)),
        WorldEvent::BrickRemoved { reason, .. } => {
            (*reason != RemoveReason::Unload).then_some((Sound::Pop, 1.0))
        }
        WorldEvent::BrickPainted { .. } => Some((Sound::Paint, 1.0)),
        WorldEvent::ObjectSpawned { .. } => Some((Sound::Snap, SPAWN_PITCH)),
        WorldEvent::ObjectMoved(_)
        | WorldEvent::ObjectRemoved(_)
        | WorldEvent::StudioFrontChanged(_) => None,
    }
}

impl<S: Speaker> Feature for Audio<S> {
    fn update(&mut self, game: &mut Game, dt: f64) {
        self.since.iter_mut().for_each(|since| *since += dt);
        // `None` is a different world: a load makes no sound.
        let events = game.world.events_since(&mut self.cursor).unwrap_or_default();
        for (sound, pitch) in events.iter().filter_map(sound_of) {
            self.play(sound, pitch);
        }
        for change in game.terrain.changes().iter().filter(|change| change.count > 0) {
            let sound = match change.reason {
                TerrainChangeReason::Place => Sound::Place,
                TerrainChangeReason::Dig => Sound::Dig,
                TerrainChangeReason::Paint => Sound::Paint,
            };
            self.play(sound, 1.0);
        }
        let flight = self.flight(game.camera.pose().pos, dt);
        self.speaker.set(game.state.settings.volume, flight);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::camera::CameraPose;
    use brick_core::colors::ColorId;
    use brick_core::glam::{DQuat, IVec3};
    use brick_core::pack::PartIndex;
    use brick_core::rot::Rot;
    use brick_core::terrain::{BlockEdit, BlockValue};
    use brick_core::world::{BrickInit, Frame, SceneryKey};
    use brick_fixtures::{FlatTerrain, fixture_pack};
    use std::rc::Rc;

    #[derive(Default)]
    struct Recorder {
        played: Vec<Sound>,
        pitches: Vec<f32>,
        volume: f32,
        flight: f32,
    }

    impl Speaker for Recorder {
        fn play(&mut self, sound: Sound, pitch: f32) {
            self.played.push(sound);
            self.pitches.push(pitch);
        }

        fn set(&mut self, volume: f32, flight: f32) {
            (self.volume, self.flight) = (volume, flight);
        }
    }

    struct Bench {
        game: Game,
        audio: Audio<Recorder>,
    }

    impl Bench {
        fn new() -> Self {
            let mut game = Game::null(Rc::new(fixture_pack()));
            game.terrain = Box::new(FlatTerrain::new(1));
            let mut bench = Self { game, audio: Audio::new(Recorder::default()) };
            assert_eq!(bench.frame(1.0), []);
            bench
        }

        /// The sounds of one frame with the changes since the last call.
        fn frame(&mut self, dt: f64) -> Vec<Sound> {
            self.audio.update(&mut self.game, dt);
            self.game.world.end_frame();
            self.game.terrain.end_frame();
            std::mem::take(&mut self.audio.speaker.played)
        }

        fn brick(x: i32, frame: Frame) -> BrickInit {
            let (color, rot) = (ColorId::RED, Rot::IDENTITY);
            BrickInit { part: PartIndex(0), color, pos: IVec3::new(x, 0, 0), rot, frame }
        }
    }

    #[test]
    fn g_25_a_new_brick_clicks_and_a_deleted_brick_pops() {
        let mut bench = Bench::new();
        let brick = bench.game.world.add_brick(Bench::brick(0, Frame::World)).unwrap();
        assert_eq!(bench.frame(1.0), [Sound::Snap]);
        bench.game.world.paint_brick(brick.id, ColorId::GRAY).unwrap();
        assert_eq!(bench.frame(1.0), [Sound::Paint]);
        bench.game.world.remove_brick(brick.id).unwrap();
        assert_eq!(bench.frame(1.0), [Sound::Pop]);
        assert_eq!(bench.frame(1.0), []);
    }

    #[test]
    fn g_25_scenery_and_a_loaded_world_make_no_sound() {
        let mut bench = Bench::new();
        let init = Bench::brick(0, Frame::World);
        let tree = bench
            .game
            .world
            .add_scenery(SceneryKey(1), init.part, init.color, init.pos, init.rot)
            .unwrap();
        assert_eq!(bench.frame(1.0), []);
        bench.game.world.unload_scenery(tree.id).unwrap();
        assert_eq!(bench.frame(1.0), []);
        bench.game.world.add_brick(init).unwrap();
        let snapshot = bench.game.world.snapshot();
        bench.game.world.load(&snapshot).unwrap();
        assert_eq!(bench.frame(1.0), []);
    }

    #[test]
    fn g_25_an_object_makes_one_sound_for_all_its_bricks() {
        let mut bench = Bench::new();
        for x in 0..5 {
            bench.game.world.add_brick(Bench::brick(x * 100, Frame::Studio)).unwrap();
        }
        assert_eq!(bench.frame(1.0), [Sound::Snap]);
        let object = bench.game.world.spawn_studio(DVec3::ZERO, DQuat::IDENTITY).unwrap();
        assert_eq!(bench.frame(1.0), [Sound::Snap]);
        let pitches = &bench.audio.speaker.pitches;
        assert!(pitches[1] < 0.8 * pitches[0], "a spawn is deeper than a brick");
        bench.game.world.remove_object(object.id).unwrap();
        assert_eq!(bench.frame(1.0), [Sound::Pop]);
    }

    #[test]
    fn g_25_terrain_has_a_sound_for_each_action() {
        let mut bench = Bench::new();
        let edit = |y, value| BlockEdit { cell: IVec3::new(0, y, 0), value };
        let block = BlockValue::new(ColorId::RED, false);
        let steps = [
            (block, TerrainChangeReason::Place, Sound::Place),
            (BlockValue::new(ColorId::GRAY, false), TerrainChangeReason::Paint, Sound::Paint),
            (BlockValue::EMPTY, TerrainChangeReason::Dig, Sound::Dig),
        ];
        for (value, reason, sound) in steps {
            bench.game.terrain.set_blocks(&[edit(200, value)], reason);
            assert_eq!(bench.frame(1.0), [sound]);
        }
    }

    #[test]
    fn g_25_a_fast_drag_does_not_start_a_sound_in_each_frame() {
        let mut bench = Bench::new();
        let mut count = 0;
        for x in 0..60 {
            bench.game.world.add_brick(Bench::brick(x * 100, Frame::World)).unwrap();
            count += bench.frame(1.0 / 60.0).len();
        }
        assert!((10..=17).contains(&count), "{count} sounds in one second");
    }

    /// Flies this number of studs in one frame and returns the flight speed.
    fn fly(bench: &mut Bench, studs: f64, dt: f64) -> f32 {
        let pos = bench.game.camera.pose().pos + DVec3::X * studs * f64::from(STUD);
        bench.game.camera.set_pose(CameraPose { pos, yaw: 0.0, pitch: 0.0 });
        bench.frame(dt);
        bench.audio.speaker.flight
    }

    #[test]
    fn g_25_the_wind_follows_the_flight_speed_but_not_a_jump() {
        let mut bench = Bench::new();
        let mut second = |studs_per_second: f64| {
            (0..60).map(|_| fly(&mut bench, studs_per_second / 60.0, 1.0 / 60.0)).last().unwrap()
        };
        assert_eq!(second(0.0), 0.0);
        let (slow, fast) = (second(20.0), second(80.0));
        assert!((slow - 0.25).abs() < 0.01 && (fast - 1.0).abs() < 0.01, "{slow} {fast}");
        assert_eq!(second(0.0), 0.0);
        assert_eq!(fly(&mut bench, 500.0, 1.0 / 60.0), 0.0);
    }

    #[test]
    fn g_25_a_slow_frame_does_not_change_the_wind_much() {
        let mut bench = Bench::new();
        // As in the game, the camera moves after the sound: by the time of the frame before.
        let mut last = 1.0 / 60.0;
        for frame in 0..200 {
            let dt = if frame % 20 == 19 { 0.05 } else { 1.0 / 60.0 };
            let flight = fly(&mut bench, 40.0 * last, dt);
            last = dt;
            assert!(frame < 60 || (0.33..0.67).contains(&flight), "{frame}: {flight}");
        }
    }

    #[test]
    fn g_25_the_volume_is_the_one_of_the_slider() {
        let mut bench = Bench::new();
        assert_eq!(bench.audio.speaker.volume, 0.8);
        bench.game.state.settings.volume = 0.0;
        bench.frame(0.1);
        assert_eq!(bench.audio.speaker.volume, 0.0);
    }
}
