//! When the world around the player is there (B-09).

/// The terrain is complete when it has no new chunk for this time.
const STILL_SECONDS: f64 = 1.0;

/// Follows the number of chunks from frame to frame.
#[derive(Default)]
pub struct WorldProgress {
    chunks: usize,
    still_seconds: f64,
}

impl WorldProgress {
    /// Each frame. The text for the start screen, or `None` when the world is there.
    pub fn update(&mut self, chunks: usize, dt: f64) -> Option<String> {
        let same = std::mem::replace(&mut self.chunks, chunks) == chunks;
        self.still_seconds = if same { self.still_seconds + dt } else { 0.0 };
        (self.still_seconds < STILL_SECONDS).then(|| format!("The world loads: {chunks} chunks"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b_09_the_text_goes_away_when_no_new_chunk_comes() {
        let mut progress = WorldProgress::default();
        assert_eq!(progress.update(3, 0.5).as_deref(), Some("The world loads: 3 chunks"));
        assert!(progress.update(3, 0.6).is_some());
        assert!(progress.update(4, 0.6).is_some(), "a new chunk came");
        assert!(progress.update(4, 0.6).is_some());
        assert_eq!(progress.update(4, 0.6), None);
    }
}
