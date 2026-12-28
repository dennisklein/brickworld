//! The brick list (G-18): which 80 LDraw parts are in the game.
//!
//! To add a brick, add its LDraw number to its family and change the number of bricks
//! of that family in `BrickFamily::catalog_count` of `brick-core`. Then run
//! `cargo run --release --package brickpack`. The build stops with a message if the
//! part has no connection data.

use brick_core::pack::BrickFamily;

/// The parts of each family in the order of the brick picker, from small to large.
pub const CATALOG: [(BrickFamily, &[&str]); 12] = [
    (
        BrickFamily::Brick,
        &[
            "3005", "3004", "3622", "3010", "3009", "3008", "2357", "3003", "3002", "3001", "2456",
            "3007",
        ],
    ),
    (
        BrickFamily::Plate,
        &[
            "3024", "3023", "3623", "3710", "3666", "3022", "3021", "3020", "3795", "3031", "3035",
            "3958",
        ],
    ),
    (
        BrickFamily::Slope,
        &["54200", "85984", "11477", "3040b", "3665a", "3039", "3660a", "4286", "3298", "3037"],
    ),
    (BrickFamily::Round, &["6141", "4589", "3062b", "4032a", "3941", "3942c", "60474", "3943b"]),
    (BrickFamily::Panel, &["4865b", "30413", "87552", "60581", "59349"]),
    (BrickFamily::Arch, &["4490", "3659", "6182", "3307"]),
    (
        BrickFamily::WindshieldWingDish,
        &["4740", "3960", "2437", "3823", "41770", "41769", "43719", "2413"],
    ),
    // Prints with a use in vehicles, stations and houses, and without a brand.
    (
        BrickFamily::PrintedTile,
        &["3070bp07", "3069bp08", "3069bp09", "3069bpa0", "3068bp12", "3068bp18"],
    ),
    (BrickFamily::Jumper, &["15573", "87580"]),
    (BrickFamily::SideStud, &["4070", "87087", "47905", "4733", "11211"]),
    (BrickFamily::JetEngine, &["3475b", "4229"]),
    (BrickFamily::Decorative, &["24866", "6255", "30385", "6064", "2435", "3470"]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn g_18_the_list_has_80_different_bricks_in_the_order_of_the_families() {
        let mut ids: HashSet<&str> = HashSet::new();
        for ((family, parts), expected) in CATALOG.iter().zip(BrickFamily::ALL) {
            assert_eq!(*family, expected);
            assert_eq!(parts.len(), family.catalog_count(), "{family:?}");
            ids.extend(*parts);
        }
        assert_eq!(ids.len(), 80);
    }
}
