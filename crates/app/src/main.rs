//! The page of Brickgame. It makes all modules, loads the stored data and runs the
//! game loop. [`brick_core::game`] has the list of the parts and the order of a frame.
//!
//! A module thread does not edit this crate: it replaces the body of the `create_*`
//! function in its own crate. Only a new part of the game needs a change here.
//!
//! The game runs only in the browser. On the developer PC this program explains that,
//! and [`setup`] has tests.

// Only the browser part and the tests use the setup.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod setup;

#[cfg(target_arch = "wasm32")]
mod web;

fn main() {
    #[cfg(target_arch = "wasm32")]
    web::start();
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("Brickgame runs in the browser. Use `trunk serve` (see README.md).");
}
