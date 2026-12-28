//! The browser part: makes the HTML of the start screen and connects it to the game.

mod credits_page;
mod dom;
mod offline;

use crate::progress::WorldProgress;
use brick_core::game::{Feature, Game, StartScreen};
use brick_core::ui::{CANVAS_ID, UI_ROOT_ID, UiSlot};
use credits_page::CreditsPage;
use dom::{button, document, element, set_shown};
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::JsValue;
use web_sys::{Element, MediaQueryList};

/// The line for buttons in the main panel (`brick_ui::PANEL_LINKS_ID`).
const PANEL_LINKS_ID: &str = "ui-panel-links";
/// The text that `web/index.html` shows before this program runs.
const LOADING_ID: &str = "loading";
/// True for a touch screen without a mouse or a touchpad. A computer that reports no
/// pointer at all, for example through remote access, is not a phone.
const TOUCH_ONLY_QUERY: &str = "(any-pointer: coarse) and (not (any-pointer: fine))";

/// The clicks since the last frame.
#[derive(Clone, Default)]
struct Clicks {
    play: Rc<Cell<bool>>,
    credits: Rc<Cell<bool>>,
}

/// The start screen while the brick pack loads.
pub struct WebStart {
    screen: Element,
    /// The content changes when the game runs.
    body: Element,
}

impl WebStart {
    /// Makes the HTML. It panics if the page has no element for the UI: `brickgame`
    /// shows the text then.
    pub fn new() -> Self {
        let root = document().get_element_by_id(UI_ROOT_ID).expect("the element of the UI");
        if let Some(loading) = document().get_element_by_id(LOADING_ID) {
            loading.remove();
        }
        element("style", "", include_str!("../start.css"), &root);
        let screen = element("div", "", "", &root);
        screen.set_id("start");
        let panel = element("div", "start-panel", "", &screen);
        element("h1", "start-title", "Brickgame", &panel);
        element("p", "", "Fly through a block world and build on it with real bricks.", &panel);
        let body = element("div", "", "", &panel);
        element("div", "start-bar", "", &body);
        element("p", "start-note", "The bricks load.", &body);
        Self { screen, body }
    }
}

impl StartScreen for WebStart {
    fn ready(self: Box<Self>, game: &mut Game) -> Box<dyn Feature> {
        let Self { screen, body } = *self;
        let clicks = Clicks::default();
        let slot = |id: String| document().get_element_by_id(&id).expect("the slot of the UI");
        let slot_element = slot(game.ui.mount("start", UiSlot::Full));
        // The screen moves from the page into the UI, above the other parts.
        slot_element.append_child(&screen).expect("the slot takes the screen");
        let credits =
            CreditsPage::new(&slot(game.ui.mount("credits", UiSlot::Full)), &game.pack.credits);

        body.set_text_content(None);
        let play = clicks.play.clone();
        let play = button("start-play", "Click to play", &body, move || play.set(true));
        let phone = element(
            "p",
            "start-phone",
            "This game needs a mouse and a keyboard. Open this page on a computer to play.",
            &body,
        );
        let world = element("p", "start-note", "", &body);
        let open = clicks.credits.clone();
        button("start-link", "Credits", &body, move || open.set(true));
        if let Some(links) = document().get_element_by_id(PANEL_LINKS_ID) {
            let open = clicks.credits.clone();
            button("ui-button", "Credits", &links, move || open.set(true));
        }
        offline::start();

        let window = web_sys::window();
        let touch_only = window.and_then(|w| w.match_media(TOUCH_ONLY_QUERY).ok().flatten());
        let mut screen = Screen {
            screen,
            play,
            phone,
            world,
            world_text: None,
            shown: true,
            progress: WorldProgress::default(),
            touch_only,
            can_play: None,
        };
        screen.show_controls();
        Box::new(Start { clicks, credits, screen: Some(screen) })
    }
}

/// The start screen while the game runs behind it.
struct Screen {
    screen: Element,
    play: Element,
    phone: Element,
    world: Element,
    world_text: Option<String>,
    shown: bool,
    progress: WorldProgress,
    touch_only: Option<MediaQueryList>,
    can_play: Option<bool>,
}

/// Phones and tablets cannot give the mouse to a page, also when they have a pen.
fn can_capture_mouse() -> bool {
    document().get_element_by_id(CANVAS_ID).is_some_and(|canvas| {
        js_sys::Reflect::has(&canvas, &JsValue::from("requestPointerLock")).unwrap_or(false)
    })
}

impl Screen {
    /// B-11: a phone gets a note. The button comes back if the player connects a mouse.
    fn show_controls(&mut self) {
        let touch_only = self.touch_only.as_ref().is_some_and(|query| query.matches());
        let can_play = !touch_only && can_capture_mouse();
        if self.can_play.replace(can_play) != Some(can_play) {
            set_shown(&self.play, can_play);
            set_shown(&self.phone, !can_play);
        }
    }

    fn update(&mut self, picker_open: bool, chunks: usize, dt: f64) {
        // The keys of the pickers work before the first click, and a picker is below.
        if self.shown == picker_open {
            self.shown = !picker_open;
            set_shown(&self.screen, self.shown);
        }
        self.show_controls();
        let text = self.progress.update(chunks, dt);
        if self.world_text != text {
            self.world.set_text_content(text.as_deref());
            self.world_text = text;
        }
    }
}

/// The start screen until the first click, and then only the credits page.
struct Start {
    clicks: Clicks,
    credits: CreditsPage,
    screen: Option<Screen>,
}

impl Feature for Start {
    fn update(&mut self, game: &mut Game, dt: f64) {
        if self.clicks.play.take() {
            game.input_source.capture_pointer();
        }
        if self.clicks.credits.take() {
            self.credits.open();
        }
        // The keys of the pickers also work while the mouse is free.
        if self.credits.is_open() && (game.state.pointer_locked || game.state.picker.is_some()) {
            self.credits.close();
        }
        // B-09: the screen stays until the browser gives the mouse. A click beside the
        // button goes to the game area, which captures the mouse too.
        if game.state.pointer_locked
            && let Some(screen) = self.screen.take()
        {
            screen.screen.remove();
        }
        if let Some(screen) = &mut self.screen {
            screen.update(game.state.picker.is_some(), game.terrain.chunk_count(), dt);
        }
    }
}
