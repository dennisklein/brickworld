//! The start of the game without the browser: which parts it has and how a world
//! starts. `web.rs` adds the browser.

use brick_core::camera::CameraPose;
use brick_core::game::{Feature, Game, StartScreen};
use brick_core::pack::BrickPack;
use brick_core::render::RenderHost;
use brick_core::save::{SaveContext, SaveService, StoredData};
use brick_core::state::Place;
use brick_core::terrain::{Terrain, TerrainEdits};
use brick_core::tools::ToolHost;
use std::rc::Rc;

/// What dev mode replaces. All values are false in the release build.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DevOptions {
    /// `?fixtures`: the fixture bricks replace the brick pack.
    pub fixtures: bool,
    /// `?flat`: the flat terrain replaces the terrain.
    pub flat: bool,
}

impl DevOptions {
    /// Reads the options from the query part of the address, for example
    /// `"?fixtures&flat"`. Without the cargo feature `fixtures` there are no options.
    pub fn from_query(query: &str) -> Self {
        let has = |name: &str| {
            let names = query.trim_start_matches('?').split('&');
            cfg!(feature = "fixtures")
                && names.map(|part| part.split('=').next()).any(|n| n == Some(name))
        };
        Self { fixtures: has("fixtures"), flat: has("flat") }
    }
}

/// The game with all its parts.
pub struct App {
    pub game: Game,
    pub tools: ToolHost,
    pub features: Vec<Box<dyn Feature>>,
}

/// Makes the terrain of a world.
pub fn make_terrain(seed: u32, dev: DevOptions) -> Box<dyn Terrain> {
    #[cfg(feature = "fixtures")]
    if dev.flat {
        return Box::new(brick_fixtures::FlatTerrain::new(seed));
    }
    let _ = dev;
    brick_terrain::create_terrain(seed)
}

/// What the page loads before the game starts.
pub struct Loaded {
    pub pack: BrickPack,
    pub render: Box<dyn RenderHost>,
    pub save: Box<dyn SaveService>,
    pub start: Box<dyn StartScreen>,
    /// What `save` gave.
    pub stored: StoredData,
}

/// Makes the game from the loaded data. `seed` is for a new world: stored data has
/// its own seed (G-06).
pub fn build(loaded: Loaded, seed: u32, dev: DevOptions) -> App {
    let Loaded { pack, render, save, start, stored } = loaded;
    let pack = Rc::new(pack);
    let seed = stored.world.as_ref().map_or(seed, |world| world.seed);
    let terrain = make_terrain(seed, dev);
    let home = CameraPose { pos: terrain.start_point(), yaw: 0.0, pitch: 0.0 };
    let mut game = Game {
        terrain,
        snap: brick_snap::create_snap(),
        input_source: brick_input::create_input(),
        camera: brick_camera::create_camera(home),
        render,
        save,
        ui: brick_ui::create_ui(),
        ..Game::null(pack)
    };

    if let Some(preferences) = &stored.preferences {
        game.state.apply_preferences(preferences, &game.pack);
    }
    if let Some(world) = &stored.world {
        let mut ctx = SaveContext {
            state: &mut game.state,
            world: &mut game.world,
            pack: &game.pack,
            terrain: &mut *game.terrain,
            camera: &mut *game.camera,
        };
        // Data that is not correct does not stop the game: the world starts new.
        // The save module shows its own message for data that it cannot read (SAV-06).
        if world.apply(&mut ctx).is_err() {
            game.terrain.reset(seed, &TerrainEdits::default());
        }
        let place = match game.state.place {
            Place::Studio => brick_core::camera::CameraPlace::Studio,
            _ => brick_core::camera::CameraPlace::World,
        };
        let pose = game.camera.stored_pose(place);
        game.camera.set_pose(pose);
    }
    // A player without stored preferences holds the first brick of the catalog, so
    // the Brick tool works before the first visit to the brick picker.
    if game.state.part.is_none() {
        game.state.part = game.pack.parts().next();
    }
    #[cfg(feature = "fixtures")]
    if dev.fixtures {
        populate(&mut game);
    }

    let mut tools = ToolHost::new();
    tools.register(brick_terrain::terrain_tool());
    for tool in brick_tools::brick_tools() {
        tools.register(tool);
    }
    let mut features = vec![
        brick_studio::create_studio(),
        brick_remote::create_remote(),
        brick_audio::create_audio(),
    ];
    features.push(start.ready(&mut game));
    App { game, tools, features }
}

/// Dev mode: puts one of each fixture brick in front of the camera, if the world
/// has no brick. So a world that the save module loaded stays as it is.
#[cfg(feature = "fixtures")]
fn populate(game: &mut Game) {
    use brick_core::camera::CameraPlace;
    use brick_core::colors::ColorId;
    use brick_core::glam::{DVec3, IVec3};
    use brick_core::rot::Rot;
    use brick_core::units::{BRICK, HALF_STUD, PLATE, STUD};
    use brick_core::world::{BrickInit, Frame};

    if game.world.player_brick_count() > 0 {
        return;
    }
    let ground = (game.terrain.start_point().y as i32 / PLATE - 12) * PLATE;
    let colors: Vec<ColorId> = ColorId::all().collect();
    for (i, part) in game.pack.parts().enumerate() {
        let (column, row) = ((i % 4) as i32, (i / 4) as i32);
        // The LDraw origin of a brick is in the center of the top of its body. A brick
        // with an odd number of cells is on the studs of the terrain only if its
        // origin is half a stud off the cell borders.
        let size = game.pack.brick(part).size;
        let height = (size.height * PLATE as f32) as i32;
        let odd = |cells: f32| if cells as i32 % 2 == 1 { HALF_STUD } else { 0 };
        let x = (column * 5 - 8) * STUD + odd(size.width);
        let z = -(row * 4 + 10) * STUD + odd(size.depth);
        let pos = IVec3::new(x, ground + height, z);
        let init = BrickInit {
            part,
            color: colors[i % colors.len()],
            pos,
            rot: Rot::IDENTITY,
            frame: Frame::World,
        };
        // The position is free in a world without bricks, so this cannot fail.
        let _ = game.world.add_brick(init);
    }
    let mut pose = game.camera.pose();
    pose.pos = DVec3::new(0.0, (ground + 6 * BRICK) as f64, 0.0);
    pose.pitch = -0.25;
    // The fly camera of the world is the stored pose. The save data has it too.
    game.camera.set_stored_pose(CameraPlace::World, pose);
    game.camera.set_pose(pose);
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::camera::CameraPlace;
    use brick_core::colors::ColorId;
    use brick_core::glam::DVec3;
    use brick_core::null::{NullRender, NullSave, NullStart};
    use brick_core::save::WorldSave;
    use brick_core::state::{Preferences, ToolId};
    use brick_core::world::WorldSnapshot;

    fn loaded(pack: BrickPack, stored: StoredData) -> Loaded {
        let (render, save, start) = (Box::new(NullRender), Box::new(NullSave), Box::new(NullStart));
        Loaded { pack, render, save, start, stored }
    }

    fn app(stored: StoredData, dev: DevOptions) -> App {
        build(loaded(BrickPack::default(), stored), 42, dev)
    }

    #[test]
    fn g_06_a_new_world_starts_with_the_given_seed_and_all_parts() {
        let mut app = app(StoredData::default(), DevOptions::default());
        assert_eq!(app.game.terrain.seed(), 42);
        assert_eq!(app.game.state.part, None, "an empty pack has no brick to hold");
        assert_eq!(app.game.camera.pose().pos, app.game.terrain.start_point());
        assert_eq!(app.features.len(), 4);
        // All four tools are there: each tool key gives an active tool.
        app.game.state.pointer_locked = true;
        for tool in ToolId::ALL {
            app.game.state.tool = tool;
            app.game.frame(&mut app.tools, &mut app.features, 0.016);
            assert_eq!(app.tools.active(), Some(tool));
        }
    }

    #[test]
    fn g_24_stored_data_sets_the_seed_the_camera_and_the_preferences() {
        let pose = CameraPose { pos: DVec3::new(1.0, 2.0, 3.0), yaw: 0.5, pitch: -0.2 };
        let world = WorldSave {
            seed: 7,
            terrain: TerrainEdits::default(),
            world: WorldSnapshot::default(),
            camera_world: pose,
            camera_studio: CameraPose { pos: DVec3::ZERO, yaw: 0.0, pitch: 0.0 },
            in_studio: false,
        };
        let mut preferences =
            brick_core::state::GameState::default().preferences(&BrickPack::default());
        preferences = Preferences { color: ColorId::GRAY, ..preferences };
        let stored = StoredData { preferences: Some(preferences), world: Some(world) };
        let app = app(stored, DevOptions::default());
        assert_eq!(app.game.terrain.seed(), 7);
        assert_eq!(app.game.camera.pose(), pose);
        assert_eq!(app.game.camera.stored_pose(CameraPlace::World), pose);
        assert_eq!(app.game.state.color, ColorId::GRAY);
    }

    #[test]
    fn gen_02_dev_options_exist_only_with_the_fixtures_feature() {
        let options = DevOptions::from_query("?fixtures&flat=1");
        let on = cfg!(feature = "fixtures");
        assert_eq!(options, DevOptions { fixtures: on, flat: on });
        assert_eq!(DevOptions::from_query("?other"), DevOptions::default());
        assert_eq!(DevOptions::from_query(""), DevOptions::default());
    }

    #[cfg(feature = "fixtures")]
    #[test]
    fn dev_mode_shows_each_fixture_brick_one_time_and_keeps_a_stored_world() {
        use brick_core::glam::IVec3;
        use brick_core::math::Aabb;
        use brick_core::pack::ConnectorKind;
        use brick_core::rot::{Axis, brick_point_to_frame};
        use brick_core::units::STUD;

        let dev = DevOptions { fixtures: true, flat: true };
        let pack = brick_fixtures::fixture_pack();
        let count = pack.bricks().len();
        let first = build(loaded(pack.clone(), StoredData::default()), 1, dev);
        assert_eq!(first.game.world.player_brick_count(), count);
        assert!(first.game.terrain.block(IVec3::new(0, 10, 0)).color().is_some());
        assert_eq!(first.game.state.part, pack.parts().next());
        assert_eq!(first.game.camera.stored_pose(CameraPlace::World), first.game.camera.pose());

        // Each socket below a brick is on a stud of the terrain, or in the center
        // between four studs (the hole of an underside tube).
        for brick in first.game.world.bricks() {
            let def = pack.brick(brick.part);
            let below = def.connectors.iter().filter(|c| c.dir == Axis::NY);
            for socket in below.filter(|c| c.kind == ConnectorKind::Socket) {
                let at = brick_point_to_frame(brick.pos, brick.rot, socket.pos);
                let near = Aabb::from_ints(at - IVec3::ONE, at + IVec3::ONE);
                let mut studs = Vec::new();
                first.game.terrain.connectors(&near, &mut studs);
                let on_stud = studs.iter().any(|stud| stud.pos == at);
                let between = at.x.rem_euclid(STUD) == 0 && at.z.rem_euclid(STUD) == 0;
                assert!(on_stud || between, "{}: a socket at {at} is not on the stud grid", def.id);
            }
        }

        // The world of the first start, stored and loaded: no brick is added again.
        let mut game = first.game;
        let ctx = SaveContext {
            state: &mut game.state,
            world: &mut game.world,
            pack: &game.pack,
            terrain: &mut *game.terrain,
            camera: &mut *game.camera,
        };
        let stored = StoredData { preferences: None, world: Some(WorldSave::capture(&ctx)) };
        let second = build(loaded(pack, stored), 2, dev);
        assert_eq!(second.game.world.player_brick_count(), count);
        assert_eq!(second.game.terrain.seed(), 1);
    }
}
