//! Makes the waves of the sounds. Each wave is a list of samples from -1 to 1.

use std::f32::consts::TAU;

/// A sound for one action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// A brick snaps: two short plastic clicks.
    Snap,
    /// A brick goes away: a pop that rises.
    Pop,
    /// New terrain blocks: a low thud.
    Place,
    /// Deleted terrain blocks: a crunch.
    Dig,
    /// Paint: a soft spray.
    Paint,
}

impl Sound {
    /// All sounds, in the order of their numbers.
    pub const ALL: [Sound; 5] = [Sound::Snap, Sound::Pop, Sound::Place, Sound::Dig, Sound::Paint];
}

/// The length of the wind before it starts again.
const WIND_SECONDS: f32 = 3.0;
/// The end and the start of the wind mix for this time, so the loop has no click.
const WIND_MIX_SECONDS: f32 = 0.5;
/// Each sound becomes silent in this time at its end.
const FADE_SECONDS: f32 = 0.01;

/// Noise from -1 to 1 that is the same in each run.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        // xorshift32
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// A filter that keeps the low tones.
struct LowPass {
    share: f32,
    value: f32,
}

impl LowPass {
    fn new(cutoff_hz: f32, rate: f32) -> Self {
        Self { share: 1.0 - (-TAU * cutoff_hz / rate).exp(), value: 0.0 }
    }

    fn next(&mut self, input: f32) -> f32 {
        self.value += (input - self.value) * self.share;
        self.value
    }
}

/// 0 before the start, 1 at the start, and then less: 1/e after `tau` seconds.
fn decay(t: f32, tau: f32) -> f32 {
    if t < 0.0 { 0.0 } else { (-t / tau).exp() }
}

/// A tone that decays.
fn ring(t: f32, hz: f32, tau: f32) -> f32 {
    decay(t, tau) * (TAU * hz * t).sin()
}

/// Makes the wave of a sound. `rate` is the number of samples in one second.
pub fn wave(sound: Sound, rate: f32) -> Vec<f32> {
    let mut noise = Noise(0x9E37_79B9);
    let (seconds, peak) = match sound {
        Sound::Snap => (0.12, 0.7),
        Sound::Pop => (0.16, 0.5),
        Sound::Place => (0.28, 0.8),
        Sound::Dig => (0.24, 0.6),
        Sound::Paint => (0.32, 0.3),
    };
    let mut soft = LowPass::new(900.0, rate);
    let mut rumble = LowPass::new(500.0, rate);
    // The position in the wave of the pop. Its tone changes, so it adds up.
    let mut turn = 0.0;
    let mut sample = |t: f32| match sound {
        Sound::Snap => {
            let click = |t: f32, noise: f32| {
                0.5 * noise * decay(t, 0.0015)
                    + ring(t, 1900.0, 0.006)
                    + 0.6 * ring(t, 3100.0, 0.004)
                    + 0.3 * ring(t, 5200.0, 0.002)
                    + 0.5 * ring(t, 240.0, 0.015)
            };
            // The studs touch, then the brick is down.
            let noise = noise.next();
            0.45 * click(t, noise) + click(t - 0.022, noise)
        }
        Sound::Pop => {
            let hz = 260.0 + 620.0 * (t / 0.07).min(1.0);
            turn += TAU * hz / rate;
            turn.sin() * (t / 0.003).min(1.0) * decay(t, 0.03)
        }
        Sound::Place => {
            turn += TAU * (70.0 + 70.0 * decay(t, 0.03)) / rate;
            turn.sin() * decay(t, 0.06)
                + 2.0 * rumble.next(soft.next(noise.next())) * decay(t, 0.02)
        }
        Sound::Dig => {
            let grains = [(0.0, 1.0), (0.032, 0.6), (0.058, 0.8), (0.097, 0.45)];
            let level: f32 = grains.map(|(at, level)| level * decay(t - at, 0.012)).iter().sum();
            rumble.next(soft.next(noise.next())) * level
        }
        Sound::Paint => {
            let input = noise.next();
            (input - soft.next(input)) * (t / 0.04).min(1.0) * decay(t, 0.07)
        }
    };
    let count = (seconds * rate) as usize;
    let mut samples: Vec<f32> = (0..count).map(|i| sample(i as f32 / rate)).collect();
    let fade = FADE_SECONDS * rate;
    for (i, sample) in samples.iter_mut().rev().enumerate() {
        *sample *= (i as f32 / fade).min(1.0);
    }
    normalize(&mut samples, peak);
    samples
}

/// The sound of the air during flight. It plays again and again without a gap.
pub fn wind(rate: f32) -> Vec<f32> {
    let mut noise = Noise(0x2545_F491);
    let mut low = LowPass::new(1200.0, rate);
    let count = (WIND_SECONDS * rate) as usize;
    let mix = (WIND_MIX_SECONDS * rate) as usize;
    let mut samples: Vec<f32> = (0..count + mix).map(|_| low.next(noise.next())).collect();
    let tail = samples.split_off(count);
    for (i, (start, end)) in samples.iter_mut().zip(tail).enumerate() {
        // The loudness of two different noises adds up as squares.
        let share = i as f32 / mix as f32;
        *start = *start * share.sqrt() + end * (1.0 - share).sqrt();
    }
    normalize(&mut samples, 0.8);
    samples
}

fn normalize(samples: &mut [f32], peak: f32) {
    let highest = samples.iter().fold(0.0f32, |highest, s| highest.max(s.abs()));
    if highest > 0.0 {
        samples.iter_mut().for_each(|sample| *sample *= peak / highest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// The mean tone of the wave in Hz. Loud parts count more.
    fn brightness(samples: &[f32]) -> f32 {
        let energy = |values: &mut dyn Iterator<Item = f32>| values.map(|v| v * v).sum::<f32>();
        let steps = energy(&mut samples.windows(2).map(|pair| pair[1] - pair[0]));
        (steps / energy(&mut samples.iter().copied())).sqrt() * RATE / TAU
    }

    #[test]
    fn g_25_each_sound_is_short_and_not_too_loud_and_ends_in_silence() {
        for sound in Sound::ALL {
            let samples = wave(sound, RATE);
            let peak = samples.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
            assert!((0.2..=0.9).contains(&peak), "{sound:?}: {peak}");
            assert!(samples.len() < (0.4 * RATE) as usize, "{sound:?}");
            assert!(samples.iter().all(|sample| sample.is_finite()));
            assert_eq!(samples.last().copied(), Some(0.0), "{sound:?}");
            // The most of the energy is in the first half.
            let energy = |part: &[f32]| part.iter().map(|s| s * s).sum::<f32>();
            let (start, end) = samples.split_at(samples.len() / 2);
            assert!(energy(start) > 4.0 * energy(end), "{sound:?}");
        }
    }

    #[test]
    fn g_25_the_sounds_are_different() {
        let [snap, pop, place, dig, paint] = Sound::ALL.map(|s| brightness(&wave(s, RATE)));
        assert!(place < pop && pop < dig, "{place} {pop} {dig}");
        assert!(dig < snap && snap < paint, "{dig} {snap} {paint}");
    }

    #[test]
    fn g_25_the_wind_has_no_step_where_it_starts_again() {
        let samples = wind(RATE);
        let step = |a: f32, b: f32| (a - b).abs();
        let largest = samples.windows(2).map(|pair| step(pair[0], pair[1])).fold(0.0, f32::max);
        assert!(step(samples[samples.len() - 1], samples[0]) <= largest);
    }
}
