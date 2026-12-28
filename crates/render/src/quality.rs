//! Keeps the frame rate (G-22). When the game is slow, it first makes distant studs
//! simpler. Only if that is not sufficient, other details go away.

use brick_core::units::TARGET_FPS;

/// What one quality step draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// Factor for the distances at which studs and bricks become simpler (VIS-07).
    pub detail: f32,
    /// The size of the image relative to the screen.
    pub scale: f32,
    /// Samples for each pixel (VIS-06).
    pub samples: i32,
    /// Contact shading (VIS-03).
    pub contact: bool,
    /// The glow around highlights.
    pub bloom: bool,
    /// The width of a shadow map in pixels.
    pub shadow_map: u32,
}

/// The steps, from the best to the fastest.
pub const STEPS: [Quality; 6] = [
    Quality { detail: 1.0, scale: 1.0, samples: 4, contact: true, bloom: true, shadow_map: 2048 },
    Quality { detail: 0.65, scale: 1.0, samples: 4, contact: true, bloom: true, shadow_map: 2048 },
    Quality { detail: 0.4, scale: 1.0, samples: 4, contact: true, bloom: true, shadow_map: 2048 },
    Quality { detail: 0.4, scale: 0.8, samples: 2, contact: true, bloom: true, shadow_map: 1024 },
    Quality { detail: 0.3, scale: 0.65, samples: 0, contact: true, bloom: false, shadow_map: 1024 },
    Quality { detail: 0.2, scale: 0.5, samples: 0, contact: false, bloom: false, shadow_map: 512 },
];

/// Below this part of the target frame rate, the quality goes down.
const SLOW: f32 = 0.85;
/// Above this part of the target frame rate, the quality can go up.
const FAST: f32 = 0.96;
/// The fastest step must give at least this many times the frames of the slowest one.
const GAIN: f32 = 1.15;
/// Measurements that must be fast before the quality goes up.
const PATIENCE: u32 = 4;
/// The first seconds do not count, because the first chunks and shapes load then.
const START_SECONDS: f64 = 4.0;
/// The time of one measurement in seconds.
const MEASURE_SECONDS: f64 = 1.0;

/// Selects the quality step from the frame times.
#[derive(Debug)]
pub struct QualityControl {
    step: usize,
    fixed: bool,
    seconds: f64,
    frames: u32,
    /// See [`START_SECONDS`].
    start: f64,
    /// Like [`PATIENCE`]. It becomes longer when a better quality was too slow.
    patience: u32,
    /// The last change was to a better quality.
    raised: bool,
    fast: u32,
    fps: f32,
    /// The part of the target frame rate that this computer can have. A browser that
    /// saves energy, or a slow screen, permits for example only 30 frames per second.
    possible: f32,
    /// The step when the game became slow, and the lowest frame rate after that.
    slow_since: Option<(usize, f32)>,
}

impl QualityControl {
    /// Starts at a step. `fixed`: the step never changes.
    pub fn new(step: usize, fixed: bool) -> Self {
        let step = step.min(STEPS.len() - 1);
        Self {
            step,
            fixed,
            seconds: 0.0,
            frames: 0,
            start: START_SECONDS,
            patience: PATIENCE,
            raised: false,
            fast: 0,
            fps: 0.0,
            possible: 1.0,
            slow_since: None,
        }
    }

    /// The step at this moment.
    pub fn quality(&self) -> Quality {
        STEPS[self.step]
    }

    /// UI-02: the average frame rate.
    pub fn fps(&self) -> f32 {
        self.fps
    }

    /// One frame took `dt` seconds.
    pub fn frame(&mut self, dt: f64) {
        if dt <= 0.0 {
            return;
        }
        let now = (1.0 / dt) as f32;
        self.fps = if self.fps == 0.0 { now } else { self.fps + (now - self.fps) * 0.05 };
        if self.start > 0.0 {
            self.start -= dt;
            return;
        }
        self.seconds += dt;
        self.frames += 1;
        if self.seconds < MEASURE_SECONDS {
            return;
        }
        let rate = (f64::from(self.frames) / self.seconds) as f32 / TARGET_FPS as f32;
        (self.seconds, self.frames) = (0.0, 0);
        if self.fixed {
            return;
        }
        self.possible = self.possible.max(rate.min(1.0));
        if rate < SLOW * self.possible {
            self.slower(rate);
        } else if rate > FAST * self.possible {
            self.fast += 1;
            if self.fast >= self.patience && self.step > 0 {
                // The change before this one was good.
                if self.raised {
                    self.patience = PATIENCE;
                }
                self.raised = true;
                self.step -= 1;
                self.fast = 0;
                self.slow_since = None;
            }
        }
    }

    fn slower(&mut self, rate: f32) {
        self.fast = 0;
        let last = STEPS.len() - 1;
        if self.step < last {
            let since = self.slow_since.get_or_insert((self.step, rate));
            since.1 = since.1.min(rate);
            // A very slow computer does not wait for each step.
            let down = if rate < SLOW * self.possible / 2.0 { 2 } else { 1 };
            self.step = (self.step + down).min(last);
            if self.raised {
                // The better step was too slow: wait longer before the next try.
                self.patience = (self.patience * 2).min(120);
                self.raised = false;
            }
        } else if let Some((step, before)) = self.slow_since.take()
            && rate < before * GAIN
        {
            // Less detail did not help, so the drawing is not the reason.
            self.possible = rate;
            self.step = step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(step: usize) -> QualityControl {
        QualityControl { start: 0.0, ..QualityControl::new(step, false) }
    }

    fn run(control: &mut QualityControl, seconds: u32, fps: u32) {
        for _ in 0..seconds * fps {
            control.frame(1.0 / f64::from(fps) + 1e-9);
        }
    }

    #[test]
    fn g_22_a_slow_game_first_makes_distant_studs_simpler() {
        let mut control = started(0);
        run(&mut control, 5, 60);
        assert_eq!(control.quality(), STEPS[0]);
        run(&mut control, 1, 45);
        let slower = control.quality();
        assert!(slower.detail < STEPS[0].detail);
        assert_eq!(Quality { detail: 1.0, ..slower }, STEPS[0]);
        for _ in 0..20 {
            let fps = 10 + 4 * control.step as u32;
            run(&mut control, 1, fps);
        }
        assert_eq!(control.quality(), STEPS[STEPS.len() - 1]);
        assert!((control.fps() - 30.0).abs() < 1.0);
    }

    #[test]
    fn the_quality_comes_back_and_does_not_jump_up_and_down() {
        let mut control = started(0);
        let mut downs = 0;
        // Step 0 is too slow for this computer. Step 1 is fast.
        for _ in 0..300 {
            let before = control.step;
            let fps = if control.step == 0 { 45 } else { 60 };
            run(&mut control, 1, fps);
            downs += u32::from(control.step > before);
        }
        assert!((2..=8).contains(&downs), "{downs}");
    }

    #[test]
    fn a_browser_that_permits_only_30_frames_keeps_the_best_quality() {
        let mut control = started(0);
        run(&mut control, 10, 30);
        assert_eq!(control.quality(), STEPS[0]);
        run(&mut control, 60, 30);
        assert_eq!(control.quality(), STEPS[0]);
        // The limit goes away, and the game becomes too slow again.
        run(&mut control, 5, 60);
        run(&mut control, 1, 40);
        assert!(control.quality().detail < 1.0);
    }

    #[test]
    fn a_slow_start_or_a_short_problem_does_not_keep_the_quality_low() {
        let mut control = QualityControl::new(0, false);
        run(&mut control, 3, 12);
        assert_eq!(control.quality(), STEPS[0], "the first chunks load");
        run(&mut control, 1, 60);
        for fps in [40, 38, 45, 30, 50] {
            run(&mut control, 1, fps);
        }
        assert!(control.step >= 4);
        run(&mut control, 30, 60);
        assert_eq!(control.quality(), STEPS[0]);
    }

    #[test]
    fn a_fixed_quality_does_not_change() {
        let mut control = QualityControl::new(0, true);
        run(&mut control, 10, 5);
        assert_eq!(control.quality(), STEPS[0]);
    }
}
