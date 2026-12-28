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
//! also press keys (`Input.dispatchKeyEvent`), move the mouse and take screenshots
//! (`Page.captureScreenshot`).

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
                assert!(answer["error"].is_null(), "{method} failed: {}", answer["error"]);
                return answer["result"].clone();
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
        let attempt = format!(
            "(() => {{ try {{ return Boolean({expression}) }} catch {{ return false }} }})()"
        );
        while self.eval(&attempt) != json!(true) {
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
