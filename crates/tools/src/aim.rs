//! What the crosshair points at, and the deletion of a brick there.

use brick_core::game::Game;
use brick_core::math::Ray;
use brick_core::snap::{AimHit, SnapContext, SnapSpace};
use brick_core::state::Place;

/// The first block or brick that a ray hits within `distance` LDU. `Game::aim` gives
/// the same for the crosshair and the reach of the tools (G-13).
pub fn cast(game: &mut Game, ray: &Ray, distance: f64) -> Option<AimHit> {
    let Game { snap, world, pack, terrain, state, .. } = game;
    let ctx = SnapContext { world, pack, terrain: &**terrain };
    if state.place == Place::Studio {
        return snap.raycast(&ctx, ray, distance, SnapSpace::Studio).map(AimHit::Brick);
    }
    let brick = snap.raycast(&ctx, ray, distance, SnapSpace::World);
    AimHit::nearest(terrain.raycast(ray, distance), brick)
}

/// PRT-07, PRT-08: deletes the brick that the crosshair points at. It can be a brick of
/// an object (OBJ-11), of the studio build or of the scenery (G-20). A terrain block
/// stays, and it protects the bricks behind it.
pub fn delete_brick(game: &mut Game) {
    if !game.state.can_build() {
        return;
    }
    if let Some(AimHit::Brick(hit)) = game.aim() {
        // The hit comes from the bricks of the world, so the brick is there.
        let _ = game.world.remove_brick(hit.brick.id);
    }
}
