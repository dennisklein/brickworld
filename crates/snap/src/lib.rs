//! Snap engine. Finds where a brick connects, what a ray hits and what a brick
//! collides with (SNP-01 to SNP-10, C-01, C-03, G-14).
//!
//! The engine implements [`SnapEngine`] of `brick-core`. It needs nothing else from
//! the game: each call gets the world, the brick pack and the terrain as a parameter.
//!
//! RULES OF A CONNECTION
//!
//! - A stud and a socket connect when they are at the same position and look at each
//!   other. Positions are integers, so there is no tolerance and no gap (SNP-01).
//! - A tube connects when four studs are at the corners of the square around it
//!   (SNP-05).
//! - The engine never turns the held brick (SNP-01). A brick hangs below an overhang
//!   with its studs up (C-01), and the player tilts a brick for a side stud (SNP-03).
//! - A pose is valid when it has one or more contacts, when the body of the brick does
//!   not go into a brick or into terrain, and when no stud goes into a body that has
//!   no place for it. A stud has a place in a socket, next to a tube, and in the
//!   hollow side of a brick: on the grid of its sockets and one stud or more from
//!   each of them. Nearer than that it is below a wall, which gives G-14.
//! - Each frame is separate: a brick of the world collides with world bricks and
//!   terrain, a brick of an object only with the bricks of that object (C-03), and a
//!   brick of the studio only with the build (OBJ-06).
//!
//! FILES. `index.rs` keeps the bricks and connectors of one frame. `engine.rs` reads
//! the changes of the world and answers ray and box questions. `solve.rs` finds the
//! pose of the held brick. `shape.rs` has the geometry.

mod engine;
mod hash;
mod index;
mod shape;
mod solve;

use brick_core::snap::SnapEngine;

/// Makes the snap engine.
pub fn create_snap() -> Box<dyn SnapEngine> {
    Box::new(engine::Engine::default())
}
