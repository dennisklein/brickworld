//! The color palette (COL-01, G-19).
//!
//! A [`ColorId`] is the index in [`COLORS`]. Save files store it, so the order of the
//! list never changes.

/// Index of a color in [`COLORS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColorId(u8);

/// One color of the palette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrickColor {
    /// The name that the color picker shows (COL-03).
    pub name: &'static str,
    /// LDraw color code.
    pub ldraw: u16,
    /// sRGB color.
    pub rgb: [u8; 3],
    /// 1 is opaque. COL-02: only Trans Neon Orange is less than 1.
    pub alpha: f32,
}

const fn color(name: &'static str, ldraw: u16, rgb: u32, alpha: f32) -> BrickColor {
    BrickColor { name, ldraw, rgb: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8], alpha }
}

/// The 11 colors, in the order of the color picker.
pub const COLORS: [BrickColor; 11] = [
    color("Red", 4, 0xB40000, 1.0),
    color("Blue", 1, 0x1E5AA8, 1.0),
    color("Green", 2, 0x00852B, 1.0),
    color("Yellow", 14, 0xFAC80A, 1.0),
    color("White", 15, 0xF4F4F4, 1.0),
    color("Gray", 71, 0x969696, 1.0),
    color("Brown", 70, 0x5F3109, 1.0),
    color("Grass green", 10, 0x58AB41, 1.0),
    color("Dark Gray", 72, 0x646464, 1.0),
    color("Black", 0, 0x1B2A34, 1.0),
    color("Trans Neon Orange", 38, 0xFF800D, 0.5),
];

impl ColorId {
    /// Red.
    pub const RED: ColorId = ColorId(0);
    /// Gray.
    pub const GRAY: ColorId = ColorId(5);
    /// Brown.
    pub const BROWN: ColorId = ColorId(6);
    /// Grass green.
    pub const GRASS_GREEN: ColorId = ColorId(7);
    /// Dark Gray.
    pub const DARK_GRAY: ColorId = ColorId(8);
    /// Trans Neon Orange, the only transparent color.
    pub const TRANS_NEON_ORANGE: ColorId = ColorId(10);

    /// The color with this index. `None` if the index is not in the palette.
    pub const fn new(index: u8) -> Option<ColorId> {
        if (index as usize) < COLORS.len() { Some(ColorId(index)) } else { None }
    }

    /// The index in [`COLORS`].
    pub const fn index(self) -> u8 {
        self.0
    }

    /// The data of the color.
    pub const fn info(self) -> &'static BrickColor {
        &COLORS[self.0 as usize]
    }

    /// COL-02: true for a semi-transparent color.
    pub fn is_transparent(self) -> bool {
        self.info().alpha < 1.0
    }

    /// All colors in the order of the palette.
    pub fn all() -> impl Iterator<Item = ColorId> {
        (0..COLORS.len() as u8).map(ColorId)
    }
}

/// G-19: the layers of generated terrain, from the top down.
pub const TERRAIN_LAYER_COLORS: [ColorId; 4] =
    [ColorId::GRASS_GREEN, ColorId::BROWN, ColorId::GRAY, ColorId::DARK_GRAY];
/// G-19: rare spots deep in the ground.
pub const TERRAIN_DEEP_SPOT_COLOR: ColorId = ColorId::TRANS_NEON_ORANGE;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn col_01_has_11_colors_and_one_is_transparent() {
        assert_eq!(ColorId::all().count(), 11);
        assert_eq!(ColorId::new(11), None);
        let transparent: Vec<_> = ColorId::all().filter(|c| c.is_transparent()).collect();
        assert_eq!(transparent, [ColorId::TRANS_NEON_ORANGE]);
        assert_eq!(ColorId::RED.info().rgb, [0xB4, 0, 0]);
        assert_eq!(ColorId::GRASS_GREEN.info().ldraw, 10);
    }
}
