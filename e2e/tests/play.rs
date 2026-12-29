//! The game as a player uses it: build, save, load again, and worlds with many bricks.
//! These tests need `dist/` and a browser: see `src/lib.rs`.

use e2e::{Page, dist, serve, worlds};
use serde_json::json;
use std::path::PathBuf;

/// G-22: the game function of one frame with 5,000 bricks takes less than this time
/// on average, in milliseconds. A frame at 60 frames per second has 16.7 ms, and the
/// graphics card needs a part of it.
const FRAME_WORK_MS: f64 = 8.0;
/// G-22: one frame with 5,000 bricks has fewer draw calls than this.
const DRAW_CALLS: f64 = 1000.0;

/// Counts the frames, the time of the frame function, and the draw calls and
/// triangles of WebGL, in `window.work`.
const WORK_COUNTER: &str = r"
window.work = { frames: 0, ms: 0, draws: 0, triangles: 0 };
const request = window.requestAnimationFrame.bind(window);
window.requestAnimationFrame = frame => request(time => {
    const start = performance.now();
    frame(time);
    work.ms += performance.now() - start;
    work.frames += 1;
});
const triangles = (mode, count) => mode === 4 ? count / 3 : mode === 5 ? count - 2 : 0;
const counted = {
    drawElements: a => triangles(a[0], a[1]),
    drawArrays: a => triangles(a[0], a[2]),
    drawElementsInstanced: a => triangles(a[0], a[1]) * a[4],
    drawArraysInstanced: a => triangles(a[0], a[2]) * a[3],
};
for (const [name, count] of Object.entries(counted)) {
    const draw = WebGL2RenderingContext.prototype[name];
    WebGL2RenderingContext.prototype[name] = function (...a) {
        work.draws += 1;
        work.triangles += count(a);
        return draw.apply(this, a);
    };
}
";

/// A world file in the temporary folder. The file goes away with this value.
struct WorldFile(PathBuf);

impl WorldFile {
    fn new(name: &str, world: &brick_core::save::WorldSave) -> Self {
        let file = format!("brickgame-{name}-{}.bin", std::process::id());
        let path = std::env::temp_dir().join(file);
        std::fs::write(&path, worlds::file(&worlds::pack(), world)).expect("a temporary file");
        Self(path)
    }
}

impl Drop for WorldFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Opens the page with a new browser and loads the world.
fn page_with(world: &WorldFile, bricks: usize) -> Page {
    let mut page = Page::open(&serve(dist()));
    page.wait_for_game();
    page.open_world(&world.0);
    page.wait_for(&format!("document.documentElement.dataset.bricks === '{bricks}'"), 30);
    page
}

/// B-06: true when the browser asks before the page closes.
fn asks_before_close(page: &mut Page) -> bool {
    let asks = "(() => { const event = new Event('beforeunload', { cancelable: true }); \
                window.dispatchEvent(event); return event.defaultPrevented; })()";
    page.eval(asks) == json!(true)
}

#[test]
fn sav_01_a_brick_and_the_tool_are_there_again_after_a_new_load() {
    let mut page = Page::open(&serve(dist()));
    page.wait_for_game();
    page.play();
    // The Brick tool, and the crosshair on the ground in front of the start point.
    page.key("KeyF");
    page.look(0.0, 250.0);
    page.wait_for_panel("Tool", true, "Brick", 20);
    page.wait_for_panel("Placement", true, "Free", 20);
    page.press("left");
    page.wait_for("document.documentElement.dataset.bricks === '1'", 20);
    // B-06: the change is not stored yet, so the browser asks before it closes the page.
    assert!(asks_before_close(&mut page), "the world has a change that is not stored");
    page.wait_for_panel("World", true, "Saved", 60);
    assert!(!asks_before_close(&mut page), "the world is stored");

    page.reload();
    page.wait_for("document.documentElement.dataset.bricks === '1'", 30);
    // G-24: the tool is a setting, and it stays.
    page.wait_for_panel("Tool", true, "Brick", 20);
}

#[test]
fn g_22_the_work_of_a_frame_with_5000_bricks_is_small() {
    let world = WorldFile::new("town", &worlds::town(&worlds::pack(), 5000));
    let mut page = Page::open("about:blank");
    page.call("Page.enable", json!({}));
    page.call("Page.addScriptToEvaluateOnNewDocument", json!({ "source": WORK_COUNTER }));
    page.call("Page.navigate", json!({ "url": serve(dist()) }));
    page.wait_for_game();
    page.open_world(&world.0);
    page.wait_for("document.documentElement.dataset.bricks === '5000'", 30);
    page.play();
    // The Brick tool asks the snap engine in each frame.
    page.key("KeyF");
    // The first frames load the shapes of the bricks and the terrain.
    page.wait_for("work.frames > 60", 120);
    page.eval("Object.assign(work, { frames: 0, ms: 0, draws: 0, triangles: 0 })");
    page.wait_for("work.frames >= 40", 120);
    let work = page.eval("work");
    let per_frame = |name: &str| work[name].as_f64().unwrap() / work["frames"].as_f64().unwrap();
    let (ms, draws, triangles) = (per_frame("ms"), per_frame("draws"), per_frame("triangles"));
    println!("one frame: {ms:.2} ms, {draws:.0} draw calls, {triangles:.0} triangles");
    assert!(triangles > 100_000.0, "the bricks show: {triangles:.0} triangles");
    assert!(ms < FRAME_WORK_MS, "one frame takes {ms:.2} ms of the processor");
    assert!(draws < DRAW_CALLS, "one frame has {draws:.0} draw calls");
}

#[test]
fn rem_01_an_object_of_600_bricks_flies_and_the_camera_returns() {
    let world = WorldFile::new("object", &worlds::large_object(&worlds::pack(), 600));
    let mut page = page_with(&world, 600);
    page.play();
    let start = page.panel("Position");
    // REM-01: the crosshair is on the object.
    page.key("KeyJ");
    page.wait_for_panel("Tool", true, "Object control", 20);
    assert!(page.shows("#ui-remote"), "REM-02: the help box shows");
    // REM-06: the object flies along its nose, and the camera follows it (REM-03).
    let chase = page.panel("Position");
    page.hold_key("KeyW", true);
    page.wait_for_panel("Position", false, &chase, 30);
    page.hold_key("KeyW", false);
    // REM-09: the camera goes back to its position before remote control.
    page.key("KeyJ");
    page.wait_for_panel("Position", true, &start, 30);
    assert_ne!(page.panel("Tool"), "Object control");
}

#[test]
fn g_05_a_studio_build_of_300_bricks_spawns_at_the_crosshair() {
    let world = WorldFile::new("studio", &worlds::large_studio_build(&worlds::pack(), 300));
    let mut page = page_with(&world, 300);
    // G-07, G-09: the page starts in the studio, with the build. The studio hides the
    // main panel, so the page tells when the browser has the world.
    page.wait_for("document.documentElement.dataset.saved === 'true'", 60);
    page.reload();
    page.wait_for("document.documentElement.dataset.bricks === '300'", 30);
    page.wait_for(
        "document.querySelector('#ui-studio')?.textContent.includes('Object studio')",
        30,
    );
    // The start screen has the only text "Click to play".
    assert!(page.shows("#start .start-play"));
    assert!(!page.shows(".ui-prompt"));
    page.play();
    // OBJ-09: Enter spawns the object and the player is in the world again.
    page.key("Enter");
    page.wait_for("document.querySelector('.ui-title')?.checkVisibility()", 30);
    // G-05: the crosshair is on the new object, so J works immediately.
    page.key("KeyJ");
    page.wait_for_panel("Tool", true, "Object control", 30);
}
