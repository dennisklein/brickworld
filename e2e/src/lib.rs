//! Help for browser tests: a server for the built page, and a browser that loads it.
//!
//! The tests are in `e2e/tests/`. They need the page in `dist/` (`trunk build
//! --release`) and a Chrome or Chromium program. `cargo test` does not run them:
//! use `cargo test --package e2e`, or `cargo xtask check` for all checks.
//!
//! The browser comes from the environment variable `CHROME`, or it is the first of
//! [`BROWSERS`] that the computer has.
//!
//! [`Page::call`] sends each command of the Chrome DevTools Protocol, so a test can
//! do all that a browser can, for example take a screenshot
//! (`Page.captureScreenshot`). [`Page::play`], [`Page::key`], [`Page::look`] and
//! [`Page::press`] use the game as a player does. [`worlds`] makes large worlds for
//! [`Page::open_world`].
//!
//! TIME. The game counts at most 0.1 seconds for each frame, and the browser without
//! a graphics card draws only some frames per second. So a hold time of the game is
//! longer than the same time on the clock: wait for the result with
//! [`Page::wait_for`], not for a time.

pub mod worlds;

use serde_json::{Value, json};
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// GEN-01: the path of the page on GitHub Pages. The test server uses the same path,
/// so an address that is not relative fails in the tests also.
pub const BASE_PATH: &str = "/brickworld/";

/// The page has this much time to start.
pub const START_SECONDS: u64 = 60;
/// The id of the element with the error that stops the game (`brick_core::ui::FATAL_ID`).
const FATAL_ID: &str = "fatal";
/// The id of the file input of "Open world" (`brick-save`).
const SAVE_FILE_ID: &str = "save-file";

/// Names of browser programs, in the order in which they are tried.
pub const BROWSERS: [&str; 5] =
    ["/opt/pw-browsers/chromium", "google-chrome", "chromium", "chromium-browser", "chrome"];

/// The folder of the built page.
pub fn dist() -> PathBuf {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist");
    assert!(
        dist.join("index.html").is_file(),
        "dist/ has no page. Run `trunk build --release` first."
    );
    dist
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

fn answer(mut stream: TcpStream, root: &Path) -> std::io::Result<()> {
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let path = target.split(['?', '#']).next().unwrap_or("/");
    // Only files below BASE_PATH exist, as on GitHub Pages.
    let inside = |rest: &&str| !rest.contains("..") && !rest.starts_with('/');
    let file = path.strip_prefix(BASE_PATH).filter(inside).map(|rest| {
        let rest = if rest.is_empty() || rest.ends_with('/') {
            format!("{rest}index.html")
        } else {
            rest.into()
        };
        root.join(rest)
    });
    match file.and_then(|file| std::fs::read(&file).ok().map(|body| (file, body))) {
        Some((file, body)) => {
            let kind = content_type(&file);
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n",
                body.len()
            )?;
            stream.write_all(b"Connection: close\r\n\r\n")?;
            stream.write_all(&body)
        }
        None => stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
    }
}

/// Serves `root` below [`BASE_PATH`] on a free port of this computer, until the test
/// program ends. Returns the address of the page.
pub fn serve(root: PathBuf) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().expect("the port of the server").port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let root = root.clone();
            std::thread::spawn(move || drop(answer(stream, &root)));
        }
    });
    format!("http://127.0.0.1:{port}{BASE_PATH}")
}

/// The browser program for the tests.
pub fn browser() -> String {
    if let Ok(chrome) = std::env::var("CHROME") {
        return chrome;
    }
    let found = BROWSERS.iter().find(|name| Command::new(name).arg("--version").output().is_ok());
    found.expect("no Chrome or Chromium. Set the environment variable CHROME.").to_string()
}

/// A page in a browser without a window. The browser stops when this value drops.
///
/// The test talks to the browser with the Chrome DevTools Protocol through two named
/// pipes, so it needs no network port and no other crate. It works on Linux and macOS.
pub struct Page {
    browser: Child,
    to_browser: File,
    from_browser: BufReader<File>,
    session: String,
    next_id: u64,
    folder: PathBuf,
    /// Where the mouse pointer is, in pixels of the page.
    mouse: (f64, f64),
    _one_browser: MutexGuard<'static, u32>,
}

impl Page {
    /// Starts a browser and loads `url`. It does not wait for the page: use
    /// [`Page::wait_for`].
    pub fn open(url: &str) -> Page {
        // One browser at a time: the software WebGL needs all processors.
        static ONE_BROWSER: Mutex<u32> = Mutex::new(0);
        let mut runs = ONE_BROWSER.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *runs += 1;
        let folder =
            std::env::temp_dir().join(format!("brickgame-e2e-{}-{runs}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a temporary folder");
        let (commands, answers) = (folder.join("commands"), folder.join("answers"));
        let made =
            Command::new("mkfifo").args([&commands, &answers]).status().expect("mkfifo starts");
        assert!(made.success(), "mkfifo failed");

        // The browser reads commands on file 3 and writes answers on file 4.
        let browser = Command::new("sh")
            .args(["-c", r#"exec "$0" "$@" 3<"$COMMANDS" 4>"$ANSWERS""#])
            .arg(browser())
            .args([
                "--headless=new",
                "--no-sandbox",
                "--disable-dev-shm-usage",
                "--hide-scrollbars",
            ])
            // WebGL 2 without a graphics card.
            .args([
                "--use-angle=swiftshader",
                "--enable-unsafe-swiftshader",
                "--ignore-gpu-blocklist",
            ])
            .args(["--remote-debugging-pipe", "--window-size=1280,720", "--no-first-run"])
            .arg(format!("--user-data-dir={}", folder.join("profile").display()))
            .arg("about:blank")
            .env("COMMANDS", &commands)
            .env("ANSWERS", &answers)
            .stderr(Stdio::null())
            .spawn()
            .expect("the browser starts");
        // The same order as in the shell command, because each side waits for the other.
        let to_browser = File::options().write(true).open(&commands).expect("the command pipe");
        let from_browser = BufReader::new(File::open(&answers).expect("the answer pipe"));

        let session = String::new();
        let mut page = Page {
            browser,
            to_browser,
            from_browser,
            session,
            next_id: 0,
            folder,
            mouse: (0.0, 0.0),
            _one_browser: runs,
        };
        let target = page.call("Target.createTarget", json!({ "url": url }));
        let attach = json!({ "targetId": target["targetId"], "flatten": true });
        let session = page.call("Target.attachToTarget", attach);
        page.session = session["sessionId"].as_str().expect("a session id").to_string();
        page
    }

    /// Sends one command of the DevTools Protocol and returns its result.
    pub fn call(&mut self, method: &str, params: Value) -> Value {
        self.try_call(method, params).unwrap_or_else(|error| panic!("{method} failed: {error}"))
    }

    /// Sends one command of the DevTools Protocol. `Err` has the error of the browser,
    /// for example for a script while the page loads again.
    fn try_call(&mut self, method: &str, params: Value) -> Result<Value, Value> {
        self.next_id += 1;
        let mut message = json!({ "id": self.next_id, "method": method, "params": params });
        if !self.session.is_empty() {
            message["sessionId"] = json!(self.session);
        }
        // Each message ends with a zero byte.
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        self.to_browser.write_all(&bytes).expect("the browser takes the command");
        loop {
            let mut answer = Vec::new();
            let count = self.from_browser.read_until(0, &mut answer).expect("the browser answers");
            assert!(count > 0, "the browser stopped during {method}");
            answer.pop();
            let answer: Value = serde_json::from_slice(&answer).expect("the answer is JSON");
            // Messages without this id are events.
            if answer["id"] == json!(self.next_id) {
                return match &answer["error"] {
                    Value::Null => Ok(answer["result"].clone()),
                    error => Err(error.clone()),
                };
            }
        }
    }

    /// The value of a JavaScript expression in the page.
    pub fn eval(&mut self, expression: &str) -> Value {
        let params = json!({ "expression": expression, "returnByValue": true });
        let result = self.call("Runtime.evaluate", params);
        assert!(
            result["exceptionDetails"].is_null(),
            "{expression} failed: {}",
            result["exceptionDetails"]
        );
        result["result"]["value"].clone()
    }

    /// Waits until the JavaScript expression is true. It fails after `seconds` and
    /// shows the HTML of the page then.
    pub fn wait_for(&mut self, expression: &str, seconds: u64) {
        let end = Instant::now() + Duration::from_secs(seconds);
        // During the load the document can be empty: an error is "not true at this time".
        // The same applies when the browser refuses the script because the page
        // loads again at that moment.
        let attempt = format!(
            "(() => {{ try {{ return Boolean({expression}) }} catch {{ return false }} }})()"
        );
        let params = json!({ "expression": attempt, "returnByValue": true });
        while self
            .try_call("Runtime.evaluate", params.clone())
            .map_or(true, |result| result["result"]["value"] != json!(true))
        {
            assert!(
                Instant::now() < end,
                "no \"{expression}\" after {seconds} s:\n{}",
                self.html()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The HTML of the document as it is at this moment.
    pub fn html(&mut self) -> String {
        self.eval("document.documentElement?.outerHTML").as_str().unwrap_or_default().to_string()
    }

    /// An attribute of the `<html>` element. `brickgame` writes the state of the game
    /// there (see `crates/app/src/web.rs`).
    pub fn root_attribute(&mut self, name: &str) -> Option<String> {
        let value = self.eval(&format!("document.documentElement?.getAttribute({})", json!(name)));
        value.as_str().map(str::to_string)
    }

    /// Waits until the game runs. It fails when the page shows an error that stops the game.
    pub fn wait_for_game(&mut self) {
        self.wait_for(
            "document.documentElement.dataset.ready || document.documentElement.dataset.fatal",
            START_SECONDS,
        );
        let fatal =
            self.eval(&format!("document.getElementById({})?.textContent", json!(FATAL_ID)));
        assert_eq!(self.root_attribute("data-fatal"), None, "the page shows an error: {fatal}");
    }
}

/// What a player does.
impl Page {
    /// True when the first element that is `selector` shows on the page.
    pub fn shows(&mut self, selector: &str) -> bool {
        let shows = format!("document.querySelector({})?.checkVisibility()", json!(selector));
        self.eval(&shows) == json!(true)
    }

    fn mouse_event(&mut self, kind: &str, button: &str) {
        let (x, y) = self.mouse;
        let event = json!({ "type": kind, "x": x, "y": y, "button": button, "clickCount": 1 });
        self.call("Input.dispatchMouseEvent", event);
    }

    /// Clicks with the left button at the center of the first element that is `selector`.
    pub fn click(&mut self, selector: &str) {
        let center = self.eval(&format!(
            "(() => {{ const box = document.querySelector({}).getBoundingClientRect(); \
             return [box.x + box.width / 2, box.y + box.height / 2]; }})()",
            json!(selector)
        ));
        let number = |value: &Value| value.as_f64().expect("the element has a place");
        self.mouse = (number(&center[0]), number(&center[1]));
        self.press("left");
    }

    /// Pushes and releases a mouse button where the pointer is: "left", "right" or
    /// "middle". With a captured mouse, the game gets the click at the crosshair.
    pub fn press(&mut self, button: &str) {
        self.hold_button(button, true);
        self.hold_button(button, false);
    }

    /// Pushes or releases a mouse button, for a drag.
    pub fn hold_button(&mut self, button: &str, down: bool) {
        self.mouse_event(if down { "mousePressed" } else { "mouseReleased" }, button);
    }

    /// Moves the mouse by this number of pixels, in small steps as a hand does. With a
    /// captured mouse this turns the view: a positive `dy` looks down (CAM-03).
    pub fn look(&mut self, dx: f64, dy: f64) {
        const STEPS: u32 = 8;
        for _ in 0..STEPS {
            self.mouse.0 += dx / f64::from(STEPS);
            self.mouse.1 += dy / f64::from(STEPS);
            self.mouse_event("mouseMoved", "none");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Pushes or releases a key. `code` is the position of the key on the keyboard,
    /// for example "KeyF" or "ShiftLeft" (B-08).
    pub fn hold_key(&mut self, code: &str, down: bool) {
        let kind = if down { "keyDown" } else { "keyUp" };
        self.call("Input.dispatchKeyEvent", json!({ "type": kind, "code": code, "key": code }));
    }

    /// Pushes and releases a key. The game sees it in its next frame.
    pub fn key(&mut self, code: &str) {
        self.hold_key(code, true);
        std::thread::sleep(Duration::from_millis(60));
        self.hold_key(code, false);
    }

    /// B-09: clicks "Click to play" on the start screen and waits until the game has
    /// the mouse.
    pub fn play(&mut self) {
        const PLAY: &str = "#start .start-play";
        self.wait_for(&format!("document.querySelector({})?.checkVisibility()", json!(PLAY)), 30);
        self.click(PLAY);
        self.wait_for("document.pointerLockElement?.id === 'game'", 10);
        // The game reads the capture in its next frame, and only then it accepts keys
        // (UI-08). The UI hides its click text in that frame.
        self.wait_for("document.querySelector('.ui-prompt')?.hidden", 10);
    }

    /// B-06: gives a world file to "Open world", as the file dialog does. A world with
    /// changes asks a question first: this is for a new world.
    pub fn open_world(&mut self, file: &Path) {
        let input =
            json!({ "expression": format!("document.getElementById({})", json!(SAVE_FILE_ID)) });
        let input = self.call("Runtime.evaluate", input);
        let id = input["result"]["objectId"].as_str().expect("the page has the file input");
        self.call("DOM.setFileInputFiles", json!({ "files": [file], "objectId": id }));
    }

    /// Loads the page again and waits for the game.
    pub fn reload(&mut self) {
        self.eval("window.old = true");
        self.call("Page.reload", json!({}));
        self.wait_for("!window.old && document.body", START_SECONDS);
        self.wait_for_game();
    }

    /// The JavaScript expression for the value of a row of the panel.
    fn panel_row(name: &str) -> String {
        format!(
            "[...document.querySelectorAll('.ui-row')].find(row => row.checkVisibility() && \
             row.firstElementChild?.textContent === {})?.lastElementChild.textContent",
            json!(name)
        )
    }

    /// The value of a row of the panel, for example "World" or "Tool" (UI-02). The
    /// panel shows a change some frames later: see [`Page::wait_for_panel`].
    pub fn panel(&mut self, name: &str) -> String {
        self.eval(&Self::panel_row(name)).as_str().unwrap_or_default().to_string()
    }

    /// Waits until a row of the panel has this value, or a different value if `equal`
    /// is false.
    pub fn wait_for_panel(&mut self, name: &str, equal: bool, value: &str, seconds: u64) {
        let compare = if equal { "===" } else { "!==" };
        self.wait_for(&format!("{} {compare} {}", Self::panel_row(name), json!(value)), seconds);
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = self.browser.kill();
        let _ = self.browser.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_gives_files_only_below_the_base_path() {
        let folder =
            std::env::temp_dir().join(format!("brickgame-e2e-server-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("index.html"), "<p>page</p>").unwrap();
        let url = serve(folder.clone());
        let get = |path: &str| {
            let address = url.trim_start_matches("http://").split('/').next().unwrap().to_string();
            let mut stream = TcpStream::connect(address).unwrap();
            write!(stream, "GET {path} HTTP/1.1\r\n\r\n").unwrap();
            let mut answer = String::new();
            std::io::Read::read_to_string(&mut stream, &mut answer).unwrap();
            answer
        };
        assert!(get(BASE_PATH).ends_with("<p>page</p>"));
        assert!(get("/brickworld/index.html?fixtures").contains("text/html"));
        assert!(get("/index.html").starts_with("HTTP/1.1 404"));
        assert!(get("/brickworld/../secret").starts_with("HTTP/1.1 404"));
        assert!(get("/brickworld//etc/hostname").starts_with("HTTP/1.1 404"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
