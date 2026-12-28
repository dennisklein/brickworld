//! Sound. Sound effects for build actions and flight (G-25).
//!
//! - `synth.rs` makes the waves of all sounds from numbers. There are no sound files, so
//!   there is no license for them. It has no browser calls.
//! - `cues.rs` reads the changes of each frame and says which sounds play. Thus a tool
//!   does not call this module: it changes the world, and the sound follows.
//! - `web.rs` plays the waves with the Web Audio API. The browser permits sound only
//!   after a click or a key, so it starts at the first one (B-09).

use brick_core::game::Feature;

// Only the browser part and the tests use these modules.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod cues;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod synth;
#[cfg(target_arch = "wasm32")]
mod web;

/// Makes the sound module. It reads the changes of each frame and plays sounds. On the
/// developer PC, it does nothing.
pub fn create_audio() -> Box<dyn Feature> {
    #[cfg(target_arch = "wasm32")]
    {
        Box::new(cues::Audio::new(web::WebSpeaker::new()))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Box::new(brick_core::null::NullFeature)
    }
}
