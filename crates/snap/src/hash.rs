//! A fast hasher for the small integer keys of the index (positions, ids).
//!
//! The hasher of the standard library resists attacks, which costs time and is not
//! necessary here. One call of `solve` does some thousand lookups.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// Multiply and rotate, as in the "Fx" hash of the Rust compiler.
#[derive(Clone, Copy, Default)]
pub(crate) struct FastHasher(u64);

const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl FastHasher {
    fn add(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(SEED);
    }
}

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        // The table uses the low and the high bits. The product has its best bits high.
        self.0.rotate_left(26)
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.add(u64::from_le_bytes(word));
        }
    }

    fn write_u8(&mut self, value: u8) {
        self.add(u64::from(value));
    }

    fn write_u16(&mut self, value: u16) {
        self.add(u64::from(value));
    }

    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }

    fn write_i32(&mut self, value: i32) {
        self.add(u64::from(value as u32));
    }

    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    fn write_isize(&mut self, value: isize) {
        self.add(value as u64);
    }
}

/// A hash map with the fast hasher.
pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;
/// A hash set with the fast hasher.
pub(crate) type FastSet<K> = HashSet<K, BuildHasherDefault<FastHasher>>;

#[cfg(test)]
mod tests {
    use super::*;
    use brick_core::glam::IVec3;

    #[test]
    fn near_positions_get_different_table_slots() {
        // A stud field: 4,096 positions with a distance of one stud.
        let mut low_bits = FastSet::default();
        let mut all = FastSet::default();
        for x in 0..64 {
            for z in 0..64 {
                let mut hasher = FastHasher::default();
                std::hash::Hash::hash(&IVec3::new(x * 20 + 10, 768, z * 20 + 10), &mut hasher);
                all.insert(hasher.finish());
                low_bits.insert(hasher.finish() & 0xFFFF);
            }
        }
        assert_eq!(all.len(), 4096);
        assert!(low_bits.len() > 3800, "{} of 4096", low_bits.len());
    }
}
