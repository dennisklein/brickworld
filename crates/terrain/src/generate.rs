//! The generated world: heights, layers and deep spots (WLD-02, WLD-03, G-19).
//!
//! Each function gives the same answer for the same seed on each computer, because the
//! save file has only the changed cells. Thus this file uses only operations that are
//! exact in IEEE 754 (no sine, no power), and a change of a number here changes the
//! ground below the buildings of all players. A test keeps the numbers as they are.

use crate::blocks::cells_between;
use brick_core::colors::{ColorId, TERRAIN_DEEP_SPOT_COLOR, TERRAIN_LAYER_COLORS};
use brick_core::glam::IVec3;
use brick_core::terrain::{BlockValue, Cell, ChunkPos};
use brick_core::units::{CHUNK_STUDS, GROUND_LEVEL_PLATES};

/// Studs around the origin in which the ground is flat (G-20, G-28).
const START_FLAT_STUDS: f64 = 32.0;
/// Studs around the origin after which the ground is as in all other places.
const START_BLEND_STUDS: f64 = 110.0;
/// The lowest and the highest ground, in plates.
const HEIGHT_RANGE: (f64, f64) = (24.0, 260.0);

/// The depth in plates at which each layer of `TERRAIN_LAYER_COLORS` ends.
const LAYER_ENDS: [i32; 3] = [2, 10, 40];
/// Deep spots start at this depth below the surface.
const SPOT_DEPTH: i32 = 48;
/// The ground is divided into boxes of this size, and some of them have one spot.
const SPOT_GRID: IVec3 = IVec3::new(16, 20, 16);
/// One of this number of boxes has a spot.
const SPOT_RARITY: u64 = 10;
/// The largest height of a deep spot in plates.
pub const SPOT_MAX_HEIGHT: i32 = 9;

/// The width of a [`HeightTile`]: a chunk with one more cell on each side.
pub const TILE_WIDTH: usize = CHUNK_STUDS as usize + 2;

/// The heights of the columns of one chunk and of the columns around it. The height of
/// a column is the number of its blocks before any change. The column with the local
/// coordinates (x, z), each from -1 to 32, is at (z + 1) * [`TILE_WIDTH`] + x + 1.
pub type HeightTile = [i16; TILE_WIDTH * TILE_WIDTH];

/// Mixes the bits of a number (SplitMix64).
pub fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Makes the blocks of a world from its seed.
#[derive(Clone, Copy, Debug)]
pub struct Generator {
    seed: u32,
}

impl Generator {
    /// The world with this seed (G-06).
    pub const fn new(seed: u32) -> Self {
        Self { seed }
    }

    /// The seed.
    pub const fn seed(&self) -> u32 {
        self.seed
    }

    /// A random number for a place. `salt` separates different uses.
    pub fn hash(&self, salt: u32, x: i32, y: i32, z: i32) -> u64 {
        let first = mix((u64::from(self.seed) << 32) | u64::from(salt));
        let second = mix(first ^ ((u64::from(x as u32) << 32) | u64::from(z as u32)));
        mix(second ^ u64::from(y as u32))
    }

    /// Smooth noise from approximately -1 to 1. `scale`: the size of its shapes in studs.
    fn noise(&self, salt: u32, x: f64, z: f64, scale: f64) -> f64 {
        let (x, z) = (x / scale, z / scale);
        let (x0, z0) = (x.floor(), z.floor());
        let (fx, fz) = (x - x0, z - z0);
        let corner = |dx: i32, dz: i32| {
            let hash = self.hash(salt, x0 as i32 + dx, 0, z0 as i32 + dz);
            let (px, pz) = (fx - f64::from(dx), fz - f64::from(dz));
            // One of 8 directions with almost equal lengths.
            match hash >> 61 {
                0 => px + pz,
                1 => px - pz,
                2 => pz - px,
                3 => -px - pz,
                4 => 1.4 * px,
                5 => -1.4 * px,
                6 => 1.4 * pz,
                _ => -1.4 * pz,
            }
        };
        let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let (u, v) = (fade(fx), fade(fz));
        mix(mix(corner(0, 0), corner(1, 0), u), mix(corner(0, 1), corner(1, 1), u), v)
    }

    /// The number of blocks of the column at these cell coordinates: the ground level.
    pub fn height(&self, x: i32, z: i32) -> i32 {
        let base = f64::from(GROUND_LEVEL_PLATES);
        let (x, z) = (f64::from(x), f64::from(z));
        let from_start = (x * x + z * z).sqrt();
        let wild = smooth_step(START_FLAT_STUDS, START_BLEND_STUDS, from_start);
        if wild == 0.0 {
            return GROUND_LEVEL_PLATES;
        }
        let plains = 24.0 * self.noise(1, x, z, 190.0)
            + 11.0 * self.noise(2, x, z, 68.0)
            + 3.0 * self.noise(3, x, z, 24.0);
        // Some areas have mountains with ridges.
        let area = smooth_step(0.05, 0.55, self.noise(4, x, z, 420.0));
        let mountains = if area > 0.0 {
            // Bent coordinates, so the ridges have no regular shape.
            let bend =
                |salt| 45.0 * self.noise(salt, x, z, 85.0) + 9.0 * self.noise(salt, x, z, 21.0);
            let (x, z) = (x + bend(8), z + bend(9));
            let ridge = |salt, scale| 1.0 - (1.7 * self.noise(salt, x, z, scale)).abs().min(1.0);
            let (large, small) = (ridge(5, 170.0), ridge(6, 60.0));
            area * (75.0 * large * large + 28.0 * large * small)
        } else {
            0.0
        };
        let height = base + wild * (plains + mountains);
        height.clamp(HEIGHT_RANGE.0, HEIGHT_RANGE.1).floor() as i32
    }

    /// The heights of a chunk and of the columns around it.
    pub fn heights(&self, chunk: ChunkPos) -> HeightTile {
        let mut tile = [0; TILE_WIDTH * TILE_WIDTH];
        let (x, z) = (chunk.x * CHUNK_STUDS - 1, chunk.z * CHUNK_STUDS - 1);
        for (i, height) in tile.iter_mut().enumerate() {
            let (dx, dz) = (i % TILE_WIDTH, i / TILE_WIDTH);
            *height = self.height(x + dx as i32, z + dz as i32) as i16;
        }
        tile
    }

    /// The generated content of a cell in a column with this height (G-19).
    pub fn block(&self, cell: Cell, height: i32) -> BlockValue {
        if cell.y < 0 || cell.y >= height {
            return BlockValue::EMPTY;
        }
        let depth = height - 1 - cell.y;
        if depth >= SPOT_DEPTH && self.is_spot(cell) {
            return BlockValue::new(TERRAIN_DEEP_SPOT_COLOR, false);
        }
        let layer = LAYER_ENDS.iter().take_while(|&&end| depth >= end).count();
        const LAYERS: [ColorId; 4] = TERRAIN_LAYER_COLORS;
        BlockValue::new(LAYERS[layer], false)
    }

    /// The highest cell that can be a deep spot in a column with this height.
    pub const fn spot_top(height: i32) -> i32 {
        height - 1 - SPOT_DEPTH
    }

    /// True if the cell is in the shape of a deep spot.
    fn is_spot(&self, cell: Cell) -> bool {
        self.spot(cell.div_euclid(SPOT_GRID)).is_some_and(|spot| spot.contains(cell))
    }

    /// All cells from `min` to `max` in the shapes of deep spots. The caller must
    /// examine the depth ([`Generator::spot_top`]).
    pub fn spots_between(&self, min: Cell, max: Cell) -> impl Iterator<Item = Cell> + '_ {
        cells_between(min.div_euclid(SPOT_GRID), max.div_euclid(SPOT_GRID))
            .filter_map(|grid| self.spot(grid))
            .flat_map(move |spot| {
                cells_between(min.max(spot.center - spot.half), max.min(spot.center + spot.half))
                    .filter(move |cell| spot.contains(*cell))
            })
    }

    /// The spot in one box of the grid. A spot never touches a different spot, and the
    /// lowest layer of the world has none.
    fn spot(&self, grid: IVec3) -> Option<Spot> {
        let hash = self.hash(7, grid.x, grid.y, grid.z);
        if !hash.is_multiple_of(SPOT_RARITY) {
            return None;
        }
        let random = |shift: u32, count: i32| ((hash >> shift) & 0xFF) as i32 % count;
        // Half sizes: 2 or 3 studs, and 3 or 4 plates.
        let half = IVec3::new(2 + random(8, 2), 3 + random(12, 2), 2 + random(16, 2));
        // The number of positions of the center that keep one free cell on each side.
        let room = SPOT_GRID - 2 * half - IVec3::splat(2);
        let offset = IVec3::new(random(24, room.x), random(32, room.y), random(40, room.z));
        Some(Spot { center: grid * SPOT_GRID + IVec3::ONE + half + offset, half })
    }
}

/// A deep spot: an ellipsoid of cells.
struct Spot {
    center: Cell,
    half: IVec3,
}

impl Spot {
    fn contains(&self, cell: Cell) -> bool {
        // (dx / hx)² + (dy / hy)² + (dz / hz)² <= 1, in integers.
        let d = cell - self.center;
        let (d, h) = (d * d, self.half * self.half);
        d.x * h.y * h.z + d.y * h.x * h.z + d.z * h.x * h.y <= h.x * h.y * h.z
    }
}

/// 0 below `from`, 1 above `to`, and a smooth change between them.
fn smooth_step(from: f64, to: f64, value: f64) -> f64 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::units::WORLD_HEIGHT_PLATES;

    #[test]
    fn wld_02_the_same_seed_always_gives_the_same_world() {
        // Save files have only the changes of the player. If this number changes, the
        // ground of all saved worlds changes also.
        let generator = Generator::new(42);
        let mut sum = 0;
        for i in 0..4000 {
            let (x, z) = (i * 37 - 74_000, 51_000 - i * 29);
            let cell = IVec3::new(x, i % 90, z);
            let height = generator.height(x, z);
            sum = mix(sum ^ height as u64 ^ u64::from(generator.block(cell, height).0) << 32);
        }
        assert_eq!(sum, 3_426_748_901_984_058_159);
        let other = Generator::new(43);
        assert!((0..100).any(|x| other.height(x * 50, 900) != generator.height(x * 50, 900)));
    }

    #[test]
    fn wld_03_the_ground_is_near_96_plates_and_flat_at_the_start() {
        for seed in [0, 1, 99] {
            let generator = Generator::new(seed);
            let heights: Vec<i32> =
                (0..10_000).map(|i| generator.height((i % 100) * 41, (i / 100) * 43)).collect();
            let mean = heights.iter().sum::<i32>() / heights.len() as i32;
            assert!((90..=115).contains(&mean), "{mean}");
            assert!(heights.iter().all(|h| (10..WORLD_HEIGHT_PLATES - 100).contains(h)));
            assert!(heights.iter().max() > Some(&(mean + 20)), "the world has hills");
            for i in 0..41 * 41 {
                let (x, z) = (i % 41 - 20, i / 41 - 20);
                assert_eq!(generator.height(x, z), GROUND_LEVEL_PLATES);
            }
        }
    }

    #[test]
    fn g_19_the_ground_has_four_layers_and_rare_deep_spots() {
        let generator = Generator::new(5);
        let color = |y| generator.block(IVec3::new(3, y, 4), 96).color().unwrap();
        assert_eq!(color(95), ColorId::GRASS_GREEN);
        assert_eq!(color(90), ColorId::BROWN);
        assert_eq!(color(70), ColorId::GRAY);
        let orange = BlockValue::new(ColorId::TRANS_NEON_ORANGE, false);
        let (mut spots, mut cells) = (0, 0);
        for cell in cells_between(IVec3::new(0, 0, 0), IVec3::new(159, 95, 159)) {
            let value = generator.block(cell, 96);
            let depth = 95 - cell.y;
            if value == orange {
                spots += 1;
                assert!(depth >= SPOT_DEPTH && cell.y > 0);
            } else if depth >= SPOT_DEPTH {
                assert_eq!(value, BlockValue::new(ColorId::DARK_GRAY, false));
                cells += 1;
            }
        }
        let share = f64::from(spots) / f64::from(cells);
        assert!((0.0005..0.02).contains(&share), "{share}");
    }

    #[test]
    fn spots_between_gives_the_same_cells_as_a_look_at_each_cell() {
        let generator = Generator::new(8);
        let (min, max) = (IVec3::new(-70, 0, -33), IVec3::new(41, 47, 50));
        let mut found: Vec<Cell> = generator.spots_between(min, max).collect();
        let mut expected: Vec<Cell> =
            cells_between(min, max).filter(|cell| generator.is_spot(*cell)).collect();
        found.sort_by_key(|cell| cell.to_array());
        expected.sort_by_key(|cell| cell.to_array());
        assert!(!expected.is_empty());
        assert_eq!(found, expected);
    }
}
