//! Plays the sounds with the Web Audio API.
//!
//! ```text
//! wave of a sound ─────────────────────────┐
//! wind (a loop) ─► low-pass filter ─► gain ─┴─► gain (volume) ─► loudspeaker
//! ```

use crate::cues::Speaker;
use crate::synth::{self, Sound};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use web_sys::{
    AudioBuffer, AudioContext, AudioContextState, AudioNode, AudioParam, BiquadFilterNode,
    BiquadFilterType, Document, GainNode, window,
};

/// The loudness of the wind at the fast flight.
const WIND_GAIN: f32 = 0.3;
/// The highest tone of the wind when the camera is slow, and what the speed adds.
const WIND_HZ: (f32, f32) = (180.0, 1000.0);
/// How fast the volume and the wind follow a change, in seconds.
const SMOOTH_SECONDS: f64 = 0.08;
/// The wind stops by itself this long after the last frame, for example after an error
/// that stops the game.
const WIND_END_SECONDS: f64 = 0.5;
/// After each of these events of the player, a browser can permit sound.
const PLAYER_EVENTS: [&str; 4] = ["pointerdown", "pointerup", "click", "keydown"];

/// The nodes of the running sound.
struct Output {
    context: AudioContext,
    sounds: Vec<AudioBuffer>,
    volume: GainNode,
    wind: GainNode,
    wind_tone: BiquadFilterNode,
    /// The last values of `Speaker::set`.
    shown: Option<(f32, f32)>,
}

impl Output {
    fn new() -> Result<Self, JsValue> {
        let context = AudioContext::new()?;
        let rate = context.sample_rate();
        let buffer = |samples: &[f32]| -> Result<AudioBuffer, JsValue> {
            let buffer = context.create_buffer(1, samples.len() as u32, rate)?;
            buffer.copy_to_channel(samples, 0)?;
            Ok(buffer)
        };
        let sounds = Sound::ALL.iter().map(|sound| buffer(&synth::wave(*sound, rate)));
        let sounds = sounds.collect::<Result<_, _>>()?;

        let volume = context.create_gain()?;
        volume.gain().set_value(0.0);
        volume.connect_with_audio_node(&context.destination())?;
        let wind = context.create_gain()?;
        wind.gain().set_value(0.0);
        wind.connect_with_audio_node(&volume)?;
        let wind_tone = context.create_biquad_filter()?;
        wind_tone.set_type(BiquadFilterType::Lowpass);
        wind_tone.connect_with_audio_node(&wind)?;
        let source = context.create_buffer_source()?;
        source.set_buffer(Some(&buffer(&synth::wind(rate))?));
        source.set_loop(true);
        source.connect_with_audio_node(&wind_tone)?;
        source.start()?;
        Ok(Self { context, sounds, volume, wind, wind_tone, shown: None })
    }

    fn start(&self, sound: Sound, pitch: f32) -> Result<(), JsValue> {
        let source = self.context.create_buffer_source()?;
        source.set_buffer(self.sounds.get(sound as usize));
        source.playback_rate().set_value(pitch);
        source.connect_with_audio_node(AsRef::<AudioNode>::as_ref(&self.volume))?;
        source.start()
    }

    /// Moves a value softly to `value`, from `wait` seconds after this moment.
    fn follow(&self, param: &AudioParam, value: f32, wait: f64) {
        // It fails only for numbers that are not finite.
        let start = self.context.current_time() + wait;
        let _ = param.set_target_at_time(value, start, SMOOTH_SECONDS);
    }
}

type Shared = Rc<RefCell<Option<Output>>>;

/// The loudspeaker of the player. It is silent until the first click or key.
pub struct WebSpeaker {
    output: Shared,
}

fn document() -> Option<Document> {
    window()?.document()
}

/// Calls `handler` for each of these events until the page closes.
fn listen(target: &web_sys::EventTarget, names: &[&str], handler: impl FnMut() + 'static) {
    let closure = Closure::<dyn FnMut()>::new(handler);
    let callback = closure.as_ref().unchecked_ref();
    for name in names {
        // `true`: this module gets the event before a different module can stop it.
        // It fails only for a callback that is not a function.
        let _ = target.add_event_listener_with_callback_and_bool(name, callback, true);
    }
    closure.forget();
}

/// B-09: starts the sound, or starts it again after the browser stopped it.
fn wake(shared: &Shared) {
    let mut output = shared.borrow_mut();
    if output.is_none() {
        match Output::new() {
            Ok(new) => *output = Some(new),
            // The game works without sound.
            Err(_) => return,
        }
    }
    if let Some(output) = &*output
        && output.context.state() != AudioContextState::Running
    {
        // The promise fails when the browser wants a different event: the next one tries.
        let _ = output.context.resume();
    }
}

impl WebSpeaker {
    pub fn new() -> Self {
        let output = Shared::default();
        if let Some(window) = window() {
            let shared = output.clone();
            listen(&window, &PLAYER_EVENTS, move || wake(&shared));
        }
        if let Some(document) = document() {
            let shared = output.clone();
            // A hidden page has no frames, so nothing would stop the wind.
            listen(&document, &["visibilitychange"], move || {
                let hidden = self::document().is_some_and(|document| document.hidden());
                if let Some(output) = &*shared.borrow() {
                    let context = &output.context;
                    let _ = if hidden { context.suspend() } else { context.resume() };
                }
            });
        }
        Self { output }
    }
}

impl Speaker for WebSpeaker {
    fn play(&mut self, sound: Sound, pitch: f32) {
        if let Some(output) = &*self.output.borrow()
            && output.context.state() == AudioContextState::Running
        {
            let _ = output.start(sound, pitch);
        }
    }

    fn set(&mut self, volume: f32, flight: f32) {
        let mut output = self.output.borrow_mut();
        let Some(output) = &mut *output else { return };
        let changed = output.shown.replace((volume, flight)) != Some((volume, flight));
        if changed || flight > 0.0 {
            // Each frame moves the end of the wind to a later time.
            let wind = output.wind.gain();
            let _ = wind.cancel_scheduled_values(output.context.current_time());
            output.follow(&wind, WIND_GAIN * flight, 0.0);
            output.follow(&wind, 0.0, WIND_END_SECONDS);
        }
        if !changed {
            return;
        }
        // The ear hears the square of the slider as an even change.
        output.follow(&output.volume.gain(), volume * volume, 0.0);
        output.follow(&output.wind_tone.frequency(), WIND_HZ.0 + WIND_HZ.1 * flight, 0.0);
    }
}
