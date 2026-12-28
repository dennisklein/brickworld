//! The two skies and their light (VIS-05, C-05).
//!
//! All colors are linear, not sRGB. A white surface that looks into the sun is a
//! little brighter than 1.

use brick_core::colors::COLORS;
use brick_core::glam::Vec3;
use brick_core::state::{GameState, Place};

/// VIS-02: the direction to the sun. It is fixed. The front, the side and the top of a
/// brick get different light, so its shape is clear.
pub const TO_SUN: Vec3 = Vec3::new(0.48, 0.74, 0.47);

/// A sky and the light that it gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// The color above.
    pub zenith: Vec3,
    /// The color at the horizon. The edge of the world fades into it (G-16).
    pub horizon: Vec3,
    /// The color below the horizon.
    pub below: Vec3,
    /// The light of the sun on a surface.
    pub sun: Vec3,
    /// The light from above in the shadow.
    pub ambient_up: Vec3,
    /// The light from below in the shadow.
    pub ambient_down: Vec3,
    /// The brightness of the stars. 0 for the blue sky.
    pub stars: f32,
    /// The brightness of the sun disc, and the size of the light around it.
    pub disc: (f32, f32),
}

const BLUE: Sky = Sky {
    zenith: Vec3::new(0.085, 0.27, 0.72),
    horizon: Vec3::new(0.52, 0.74, 0.95),
    below: Vec3::new(0.46, 0.66, 0.85),
    sun: Vec3::new(0.98, 0.92, 0.80),
    ambient_up: Vec3::new(0.36, 0.43, 0.54),
    ambient_down: Vec3::new(0.24, 0.23, 0.21),
    stars: 0.0,
    disc: (30.0, 1.0),
};

const NIGHT: Sky = Sky {
    zenith: Vec3::new(0.0012, 0.0018, 0.005),
    horizon: Vec3::new(0.006, 0.010, 0.026),
    below: Vec3::new(0.004, 0.007, 0.018),
    sun: Vec3::new(0.40, 0.47, 0.62),
    ambient_up: Vec3::new(0.085, 0.11, 0.19),
    ambient_down: Vec3::new(0.05, 0.055, 0.085),
    stars: 1.0,
    disc: (12.0, 0.25),
};

/// OBJ-02: the studio is dark, but its light is neutral, so the colors are correct.
const STUDIO: Sky = Sky {
    zenith: Vec3::new(0.0015, 0.0018, 0.004),
    horizon: Vec3::new(0.004, 0.005, 0.011),
    below: Vec3::new(0.003, 0.0035, 0.008),
    sun: Vec3::new(0.86, 0.84, 0.80),
    ambient_up: Vec3::new(0.30, 0.31, 0.35),
    ambient_down: Vec3::new(0.20, 0.20, 0.23),
    stars: 1.0,
    disc: (12.0, 0.25),
};

/// The sky of the place of the player. C-05: the world has the blue sky until the
/// player selects the night sky, and the studio always has the star sky.
pub fn sky_of(state: &GameState) -> &'static Sky {
    match (state.place, state.settings.night_sky) {
        (Place::Studio, _) => &STUDIO,
        (_, true) => &NIGHT,
        (_, false) => &BLUE,
    }
}

/// One sRGB value as linear light.
pub fn to_linear(value: u8) -> f32 {
    let v = f32::from(value) / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// The palette (COL-01) as linear colors with their opacity.
pub fn linear_palette() -> [[f32; 4]; COLORS.len()] {
    COLORS.map(|color| {
        let [r, g, b] = color.rgb.map(to_linear);
        [r, g, b, color.alpha]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_05_the_sky_is_blue_until_the_player_selects_the_night_sky() {
        let mut state = GameState::default();
        assert_eq!((sky_of(&state), sky_of(&state).stars), (&BLUE, 0.0));
        state.settings.night_sky = true;
        assert_eq!(sky_of(&state), &NIGHT);
        assert!(sky_of(&state).stars > 0.0);
        for night_sky in [false, true] {
            state.settings.night_sky = night_sky;
            state.place = Place::Studio;
            assert_eq!(sky_of(&state), &STUDIO);
            assert!(sky_of(&state).stars > 0.0);
        }
    }

    #[test]
    fn vis_01_a_white_surface_in_the_sun_is_white_and_does_not_wash_out() {
        // The top of a tile: light of the sun and of the sky.
        let light = BLUE.sun * TO_SUN.normalize().y + BLUE.ambient_up;
        assert!(light.max_element() < 1.35 && light.min_element() > 0.9, "{light}");
    }

    #[test]
    fn col_01_the_palette_is_linear() {
        let palette = linear_palette();
        assert!((palette[0][0] - 0.456).abs() < 0.01 && palette[0][1] == 0.0);
        assert_eq!(palette[10][3], 0.5);
        assert_eq!((to_linear(0), to_linear(255)), (0.0, 1.0));
    }
}
