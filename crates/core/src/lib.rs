//! The contracts and shared rules of Brickgame.
//!
//! Each module of the game is a crate. Module crates do not depend on each other.
//! They depend on this crate, and the `brickgame` crate joins them. Thus the compiler
//! keeps the modules apart, and many threads can work at the same time.
//!
//! This crate has no browser code. It builds and tests on the developer PC.
//!
//! Start with [`units`] for lengths and axes, [`world`] for bricks and objects, and
//! [`game`] for the parts of the running game.

pub mod body;
pub mod camera;
pub mod colors;
pub mod flight;
pub mod game;
pub mod input;
pub mod math;
pub mod null;
pub mod pack;
pub mod render;
pub mod rot;
pub mod save;
pub mod snap;
pub mod state;
pub mod terrain;
pub mod tools;
pub mod ui;
pub mod units;
pub mod world;

pub use glam;
