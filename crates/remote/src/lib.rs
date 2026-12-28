//! Remote control. Remote control of an object in the world (REM).
//!
//! - [`control`] takes, flies, parks, removes and releases an object.
//! - [`chase`] puts the camera behind it.
//! - `help.rs` has the texts of the box "Object Control", and `web.rs` makes its HTML.
//!
//! The flight itself (speed, soft start, limits) is in [`brick_core::flight`], because
//! the camera uses it too. The state [`Place::Remote`](brick_core::state::Place) turns
//! off the tools, the pickers and the studio key (REM-04).

mod chase;
mod control;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod help;
#[cfg(target_arch = "wasm32")]
mod web;

use brick_core::game::{Feature, Game};

/// Makes the remote control.
pub fn create_remote() -> Box<dyn Feature> {
    Box::new(Remote::default())
}

#[derive(Default)]
struct Remote {
    control: control::Control,
    #[cfg(target_arch = "wasm32")]
    help_box: Option<web::HelpBox>,
}

impl Feature for Remote {
    fn update(&mut self, game: &mut Game, dt: f64) {
        self.control.update(game, dt);
        #[cfg(target_arch = "wasm32")]
        self.help_box
            .get_or_insert_with(|| web::HelpBox::new(&mut *game.ui))
            .update(game, self.control.remove_progress());
    }
}
