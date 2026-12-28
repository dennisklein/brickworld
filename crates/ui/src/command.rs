//! What a click in the UI does.

use brick_core::colors::ColorId;
use brick_core::pack::PartIndex;
use brick_core::state::{PickerId, Settings};
use brick_core::ui::UiFrame;

/// A click or a changed control, until the next frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// CAT-05.
    ChoosePart(PartIndex),
    /// COL-03.
    ChooseColor(ColorId),
    /// A control of the panel has a new value.
    Set(Setting),
    /// B-06.
    Download,
    /// B-06.
    Open,
    /// B-06.
    NewWorld,
}

/// The new value of one setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    /// UI-03, in chunks.
    RenderDistance(u32),
    /// UI-04.
    BlockSeams(bool),
    /// UI-05.
    AlternatingColors(bool),
    /// C-05.
    NightSky(bool),
    /// G-25, 0 to 1.
    Volume(f32),
    /// G-25, 1 is usual.
    MouseSensitivity(f32),
}

impl Setting {
    /// The settings with this value in them.
    pub fn put(self, settings: Settings) -> Settings {
        match self {
            Setting::RenderDistance(render_distance) => Settings { render_distance, ..settings },
            Setting::BlockSeams(block_seams) => Settings { block_seams, ..settings },
            Setting::AlternatingColors(on) => Settings { alternating_colors: on, ..settings },
            Setting::NightSky(night_sky) => Settings { night_sky, ..settings },
            Setting::Volume(volume) => Settings { volume, ..settings },
            Setting::MouseSensitivity(value) => Settings { mouse_sensitivity: value, ..settings },
        }
    }
}

impl Command {
    /// Does the command. A click on a picker that closed in the meantime does nothing.
    pub fn run(self, frame: &mut UiFrame) {
        match self {
            Command::ChoosePart(part) => {
                if frame.state.picker == Some(PickerId::Brick) && frame.pack.get(part).is_some() {
                    frame.state.choose_part(part);
                }
            }
            Command::ChooseColor(color) => {
                if frame.state.picker == Some(PickerId::Color) {
                    frame.state.choose_color(color);
                }
            }
            Command::Set(setting) => frame.state.set_settings(setting.put(frame.state.settings)),
            // The save module asks its questions itself.
            Command::Download => frame.save.request_download(),
            Command::Open => frame.save.request_open(),
            Command::NewWorld => frame.save.request_new_world(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::game::Game;
    use brick_core::state::ToolId;
    use std::rc::Rc;

    fn run(game: &mut Game, command: Command) {
        command.run(&mut UiFrame {
            state: &mut game.state,
            world: &game.world,
            pack: &game.pack,
            terrain: &*game.terrain,
            camera: &*game.camera,
            input: &mut *game.input_source,
            save: &mut *game.save,
            tool_status: &game.tool_status,
            fps: 60.0,
            dt: 0.016,
        });
    }

    #[test]
    fn cat_05_and_col_03_a_click_selects_and_closes_the_picker() {
        let mut game = Game::null(Rc::new(brick_fixtures::fixture_pack()));
        let part = game.pack.parts().nth(2).unwrap();
        run(&mut game, Command::ChoosePart(part));
        assert_eq!(game.state.part, None, "the picker is not open");
        game.state.picker = Some(PickerId::Brick);
        run(&mut game, Command::ChoosePart(part));
        assert_eq!((game.state.part, game.state.tool), (Some(part), ToolId::Brick));
        assert_eq!(game.state.picker, None);
        game.state.picker = Some(PickerId::Color);
        run(&mut game, Command::ChooseColor(ColorId::GRAY));
        assert_eq!((game.state.color, game.state.picker), (ColorId::GRAY, None));
    }

    #[test]
    fn ui_03_ui_04_ui_05_and_c_05_change_one_setting() {
        let mut game = Game::null(Rc::default());
        for setting in [
            Setting::RenderDistance(99),
            Setting::BlockSeams(true),
            Setting::AlternatingColors(true),
            Setting::NightSky(true),
            Setting::Volume(0.25),
            Setting::MouseSensitivity(2.0),
        ] {
            run(&mut game, Command::Set(setting));
        }
        let expected = Settings {
            render_distance: 16,
            block_seams: true,
            alternating_colors: true,
            night_sky: true,
            volume: 0.25,
            mouse_sensitivity: 2.0,
        };
        assert_eq!(game.state.settings, expected);
    }
}
