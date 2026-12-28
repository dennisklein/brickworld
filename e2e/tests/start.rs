//! The start screen, the sound and the credits page.

use e2e::{Page, START_SECONDS, dist, serve};
use serde_json::json;

const PLAY: &str = "#start .start-play";

/// Clicks with the left button at the center of the first element that is `selector`.
fn click(page: &mut Page, selector: &str) {
    let center = page.eval(&format!(
        "(() => {{ const box = document.querySelector({}).getBoundingClientRect(); \
         return [box.x + box.width / 2, box.y + box.height / 2]; }})()",
        json!(selector)
    ));
    let (x, y) = (&center[0], &center[1]);
    for kind in ["mousePressed", "mouseReleased"] {
        let event = json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 });
        page.call("Input.dispatchMouseEvent", event);
    }
}

fn visible(selector: &str) -> String {
    format!("document.querySelector({})?.checkVisibility()", json!(selector))
}

#[test]
fn b_09_the_first_click_starts_the_sound_and_captures_the_mouse() {
    let url = serve(dist());
    let mut page = Page::open("about:blank");
    // The test sees the sound output of the game through this list.
    let source = "window.outputs = []; window.AudioContext = class extends AudioContext { \
                  constructor() { super(); outputs.push(this); } };";
    page.call("Page.enable", json!({}));
    page.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": source }));
    page.call("Page.navigate", json!({ "url": url }));
    page.wait_for(&visible("#start"), START_SECONDS);
    page.wait_for_game();
    page.wait_for(&visible(PLAY), 10);
    assert_eq!(page.eval("outputs.length"), json!(0), "no sound before the click");

    click(&mut page, PLAY);
    page.wait_for("document.pointerLockElement?.id === 'game'", 10);
    page.wait_for("!document.querySelector('#start')", 10);
    page.wait_for("outputs.length === 1 && outputs[0].state === 'running'", 10);
}

#[test]
fn g_25_the_credits_page_names_the_sources_and_their_licenses() {
    let url = serve(dist());
    let mut page = Page::open(&url);
    page.wait_for_game();
    page.wait_for(&visible(PLAY), 10);
    // The start screen and the panel have the same button.
    for button in ["#start .start-link", "#ui-panel-links button"] {
        click(&mut page, button);
        page.wait_for(&visible("#credits"), 10);
        click(&mut page, "#credits button");
        page.wait_for("!document.querySelector('#credits').open", 10);
    }
    let text = page.eval("document.querySelector('#credits').textContent").to_string();
    for part in ["LDraw Parts Library", "James Jessiman", "Roland Melkert", "MIT License", "glam"] {
        assert!(text.contains(part), "the page does not have \"{part}\"");
    }
    let links = page.eval("[...document.querySelectorAll('#credits a')].map(a => a.href)");
    for license in ["by/2.0", "by-sa/4.0"] {
        let url = json!(format!("https://creativecommons.org/licenses/{license}/"));
        assert!(links.as_array().unwrap().contains(&url), "no link to {url}");
    }
}

#[test]
fn b_09_the_start_screen_does_not_cover_a_picker() {
    let url = serve(dist());
    let mut page = Page::open(&url);
    page.wait_for_game();
    page.wait_for(&visible(PLAY), 10);
    for shown in ["false", "true"] {
        for kind in ["keyDown", "keyUp"] {
            page.call(
                "Input.dispatchKeyEvent",
                json!({ "type": kind, "code": "KeyC", "key": "c" }),
            );
        }
        page.wait_for(&format!("{} === {shown}", visible("#start")), 10);
    }
}

#[test]
fn b_11_a_phone_gets_a_note_and_no_play_button() {
    let url = serve(dist());
    let mut page = Page::open("about:blank");
    let size = json!({ "width": 390, "height": 800, "deviceScaleFactor": 1, "mobile": true });
    page.call("Emulation.setDeviceMetricsOverride", size);
    page.call("Emulation.setTouchEmulationEnabled", json!({ "enabled": true }));
    page.call("Page.navigate", json!({ "url": url }));
    page.wait_for_game();
    page.wait_for(&visible("#start .start-phone"), 10);
    assert_eq!(page.eval(&visible(PLAY)), json!(false));
}
