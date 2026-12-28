//! Studio. The studio: build an object, set its front, put it into the world (OBJ).
//!
//! - [`flow`] enters and leaves the studio, discards the build and does the clicks of
//!   the panel.
//! - [`spawn`] finds the place of a new object in the world (G-05).
//! - `model.rs` has the texts of the panel, and `web/` makes its HTML.
//!
//! Other modules do the rest: the Brick and Delete tools build in the studio (OBJ-05 to
//! OBJ-07), the renderer draws the star sky, the floor and the front arrow (G-04), and
//! the camera module has the studio camera (OBJ-03).

mod flow;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod model;
mod spawn;
#[cfg(target_arch = "wasm32")]
mod web;

use brick_core::game::{Feature, Game};

/// Makes the studio.
pub fn create_studio() -> Box<dyn Feature> {
    Box::new(Studio::default())
}

#[derive(Default)]
struct Studio {
    flow: flow::Flow,
    #[cfg(target_arch = "wasm32")]
    panel: Option<web::Panel>,
}

impl Feature for Studio {
    fn update(&mut self, game: &mut Game, dt: f64) {
        #[cfg(target_arch = "wasm32")]
        let clicks = self.panel.get_or_insert_with(|| web::Panel::new(&mut *game.ui)).clicks();
        #[cfg(not(target_arch = "wasm32"))]
        let clicks = flow::Clicks::default();
        self.flow.update(game, clicks, dt);
        #[cfg(target_arch = "wasm32")]
        if let Some(panel) = &mut self.panel {
            panel.update(game, self.flow.discard_progress());
        }
    }
}
