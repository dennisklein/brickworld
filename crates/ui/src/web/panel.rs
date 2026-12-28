//! The main panel (UI-01 to UI-07, B-05, B-06).
//!
//! The live data and the help always show. The settings show while the mouse is free,
//! because the player can use them only then.

use super::Commands;
use super::dom::{
    Text, document, element, event_attribute, listen, set_attribute, set_shown, text_element,
};
use crate::PANEL_LINKS_ID;
use crate::command::{Command, Setting};
use crate::model::{self, HelpLine};
use brick_core::state::{Place, Settings, ToolId};
use brick_core::ui::UiFrame;
use brick_core::units::{RENDER_DISTANCE_MAX, RENDER_DISTANCE_MIN};
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlInputElement};

/// The live data changes this often. The browser must not do layout work each frame.
const REFRESH_SECONDS: f64 = 0.1;

/// The lines of the live data, in their order.
const LIVE: [&str; 7] = ["FPS", "Position", "Chunks", "Tool", "Color", "World", "Bricks"];
/// The lines of the held brick, in their order.
const HELD: [&str; 5] = ["Number", "Size", "Direction", "Placement", "Snap"];

pub struct Panel {
    root: Element,
    live: Vec<Text>,
    held_part: Element,
    held_name: Text,
    held: Vec<Text>,
    settings: Element,
    controls: Controls,
    help: Help,
    general: Help,
    wait: f64,
    shown: Option<Shown>,
}

/// What selects the visible parts of the panel.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    panel: bool,
    held: bool,
    settings: bool,
}

struct Controls {
    distance: HtmlInputElement,
    distance_text: Text,
    seams: HtmlInputElement,
    alternating: HtmlInputElement,
    night: HtmlInputElement,
    volume: HtmlInputElement,
    volume_text: Text,
    sensitivity: HtmlInputElement,
    sensitivity_text: Text,
    /// The values that the controls show.
    values: Option<Settings>,
}

/// One list of shortcuts.
struct Help {
    list: Element,
    lines: Vec<HelpLine>,
}

impl Help {
    fn new(list: Element) -> Self {
        Self { list, lines: Vec::new() }
    }

    fn set(&mut self, lines: Vec<HelpLine>) {
        if self.lines == lines {
            return;
        }
        self.list.set_text_content(None);
        for line in &lines {
            let row = element("div", "ui-help-line", &self.list);
            let keys = element("span", "ui-keys", &row);
            for key in &line.keys {
                text_element("kbd", "ui-key", key, &keys);
            }
            text_element("span", "", line.text, &row);
        }
        set_shown(&self.list, !lines.is_empty());
        self.lines = lines;
    }
}

fn row(name: &str, parent: &Element) -> Text {
    let row = element("div", "ui-row", parent);
    text_element("span", "", name, &row);
    Text::new(element("span", "", &row))
}

fn set_all(texts: &mut [Text], values: &[String]) {
    for (text, value) in texts.iter_mut().zip(values) {
        text.set(value);
    }
}

fn input(kind: &str, setting: &str, parent: &Element) -> HtmlInputElement {
    let input: HtmlInputElement = element("input", "", parent).unchecked_into();
    set_attribute(&input, "type", kind);
    set_attribute(&input, "data-setting", setting);
    input
}

/// A slider with its name and its value above it.
fn slider(
    name: &str,
    setting: &str,
    [min, max, step]: [f64; 3],
    parent: &Element,
) -> (HtmlInputElement, Text) {
    let label = element("label", "ui-setting", parent);
    text_element("span", "", name, &label);
    let value = Text::new(element("output", "", &label));
    let input = input("range", setting, &label);
    for (name, value) in [("min", min), ("max", max), ("step", step)] {
        set_attribute(&input, name, &value.to_string());
    }
    (input, value)
}

fn switch(name: &str, setting: &str, parent: &Element) -> HtmlInputElement {
    let label = element("label", "ui-setting", parent);
    text_element("span", "", name, &label);
    input("checkbox", setting, &label)
}

fn button(name: &str, action: &str, parent: &Element) {
    let button = text_element("button", "ui-button", name, parent);
    set_attribute(&button, "type", "button");
    set_attribute(&button, "data-action", action);
}

impl Controls {
    fn new(parent: &Element) -> Self {
        let range = [f64::from(RENDER_DISTANCE_MIN), f64::from(RENDER_DISTANCE_MAX), 1.0];
        let (distance, distance_text) = slider("Render distance", "distance", range, parent);
        let seams = switch("Visible block seams", "seams", parent);
        let alternating = switch("Alternating block colors", "alternating", parent);
        let night = switch("Night sky", "night", parent);
        let (volume, volume_text) = slider("Volume", "volume", [0.0, 1.0, 0.05], parent);
        let (sensitivity, sensitivity_text) =
            slider("Mouse sensitivity", "sensitivity", [0.1, 4.0, 0.1], parent);
        Self {
            distance,
            distance_text,
            seams,
            alternating,
            night,
            volume,
            volume_text,
            sensitivity,
            sensitivity_text,
            values: None,
        }
    }

    /// Shows the settings of the game, which a load can change too.
    fn show(&mut self, settings: Settings) {
        if self.values.replace(settings) == Some(settings) {
            return;
        }
        self.distance.set_value(&settings.render_distance.to_string());
        self.distance_text.set(&model::render_distance(settings.render_distance));
        self.seams.set_checked(settings.block_seams);
        self.alternating.set_checked(settings.alternating_colors);
        self.night.set_checked(settings.night_sky);
        self.volume.set_value(&settings.volume.to_string());
        self.volume_text.set(&format!("{:.0} %", settings.volume * 100.0));
        self.sensitivity.set_value(&settings.mouse_sensitivity.to_string());
        self.sensitivity_text.set(&format!("{:.1}", settings.mouse_sensitivity));
    }
}

/// The new value of the control that sent an event.
fn setting_of(input: &HtmlInputElement) -> Option<Setting> {
    let number = input.value_as_number();
    Some(match input.get_attribute("data-setting")?.as_str() {
        "distance" => Setting::RenderDistance(number as u32),
        "seams" => Setting::BlockSeams(input.checked()),
        "alternating" => Setting::AlternatingColors(input.checked()),
        "night" => Setting::NightSky(input.checked()),
        "volume" => Setting::Volume(number as f32),
        "sensitivity" => Setting::MouseSensitivity(number as f32),
        _ => return None,
    })
}

/// B-05. The browser accepts this only in the handler of a click. If it refuses, the
/// page stays as it is.
fn toggle_full_screen() {
    let document = document();
    if document.fullscreen_element().is_some() {
        document.exit_fullscreen();
    } else if let Some(page) = document.document_element() {
        let _ = page.request_fullscreen();
    }
}

impl Panel {
    pub fn new(parent: &Element, commands: Commands) -> Self {
        let root = element("section", "ui-panel ui-main", parent);
        text_element("h1", "ui-title", "Brickgame", &root);
        let live_part = element("div", "", &root);
        let live = LIVE.map(|name| row(name, &live_part)).into();

        let held_part = element("div", "", &root);
        let held_name = Text::new(element("h2", "ui-heading", &held_part));
        let held = HELD.map(|name| row(name, &held_part)).into();

        let settings = element("div", "", &root);
        text_element("h2", "ui-heading", "Settings", &settings);
        let controls = Controls::new(&settings);
        let buttons = element("div", "ui-buttons", &settings);
        button("Full screen", "full-screen", &buttons);
        button("Download world", "download", &buttons);
        button("Open world", "open", &buttons);
        button("New world", "new", &buttons);
        element("div", "ui-buttons", &settings).set_id(PANEL_LINKS_ID);

        let help = Help::new(element("div", "ui-help", &root));
        let general = Help::new(element("div", "ui-help", &root));

        let list = commands.clone();
        listen(&root, "input", move |event| {
            let input = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok());
            if let Some(setting) = input.as_ref().and_then(setting_of) {
                list.borrow_mut().push(Command::Set(setting));
            }
        });
        listen(&root, "click", move |event| {
            let command = match event_attribute(&event, "data-action").as_deref() {
                Some("full-screen") => return toggle_full_screen(),
                Some("download") => Command::Download,
                Some("open") => Command::Open,
                Some("new") => Command::NewWorld,
                _ => return,
            };
            commands.borrow_mut().push(command);
        });
        Self {
            root,
            live,
            held_part,
            held_name,
            held,
            settings,
            controls,
            help,
            general,
            wait: 0.0,
            shown: None,
        }
    }

    pub fn update(&mut self, frame: &UiFrame) {
        let state = &*frame.state;
        let part = state.part.and_then(|part| frame.pack.get(part));
        let shown = Shown {
            // UI-01: the studio has its own panel. A picker fills the screen.
            panel: state.place != Place::Studio && state.picker.is_none(),
            held: state.active_tool() == Some(ToolId::Brick) && part.is_some(),
            settings: !state.pointer_locked,
        };
        let changed = self.shown != Some(shown);
        if changed {
            self.shown = Some(shown);
            set_shown(&self.root, shown.panel);
            set_shown(&self.held_part, shown.held);
            set_shown(&self.settings, shown.settings);
        }
        self.wait -= frame.dt;
        if !shown.panel || (self.wait > 0.0 && !changed) {
            return;
        }
        self.wait = REFRESH_SECONDS;

        let label = |action| frame.input.key_label(action);
        let live = [
            format!("{:.0}", frame.fps),
            model::position(&frame.camera.pose()),
            frame.terrain.chunk_count().to_string(),
            model::tool_name(state).to_string(),
            state.color.info().name.to_string(),
            model::save_status(frame.save.status()).to_string(),
            format!(
                "{}, scenery {}",
                frame.world.player_brick_count(),
                frame.world.scenery_brick_count()
            ),
        ];
        set_all(&mut self.live, &live);
        if let Some(def) = part.filter(|_| shown.held) {
            self.held_name.set(&def.name);
            let held = [
                def.id.clone(),
                model::brick_size(def),
                model::rotation(state),
                model::placement(state, frame.tool_status).to_string(),
                model::snap(state.snap),
            ];
            set_all(&mut self.held, &held);
        }
        self.controls.show(state.settings);
        self.help.set(model::tool_help(state, label));
        self.general.set(model::general_help(state, label));
    }
}
