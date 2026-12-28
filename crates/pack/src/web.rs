//! Gets the pack files from the web server.

use crate::PackError;
use crate::format::{self, CONNECTIONS_FILE, GEOMETRY_FILE, PACK_FILE};
use brick_core::pack::BrickPack;
use js_sys::Uint8Array;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestCache, RequestInit, Response};

pub async fn load(base_url: &str) -> Result<BrickPack, PackError> {
    // The browser asks the server if its copy of this small file is current. The
    // other files have the version of the pack in their address. Thus a player never
    // gets files of two different releases together.
    let pack = fetch(&format!("{base_url}{PACK_FILE}"), RequestCache::NoCache)?.bytes().await?;
    let version = format::version(&pack).map_err(PackError)?;
    let address = |file: &str| format!("{base_url}{file}?v={version}");
    // Both downloads start before the first wait, so they run at the same time.
    let connections = fetch(&address(CONNECTIONS_FILE), RequestCache::Default)?;
    let geometry = fetch(&address(GEOMETRY_FILE), RequestCache::Default)?;
    let (connections, geometry) = (connections.bytes().await?, geometry.bytes().await?);
    let mut pack = format::decode(&pack, &connections, &geometry).map_err(PackError)?;
    pack.thumbnails_url = pack.thumbnails_url.map(|file| format!("{base_url}{file}"));
    Ok(pack)
}

/// A download that runs.
struct Download {
    url: String,
    response: JsFuture,
}

fn fetch(url: &str, cache: RequestCache) -> Result<Download, PackError> {
    let fail = |error: JsValue| PackError(format!("{url}: {}", text(&error)));
    let window = web_sys::window().ok_or_else(|| PackError("there is no window".into()))?;
    let options = RequestInit::new();
    options.set_cache(cache);
    let request = Request::new_with_str_and_init(url, &options).map_err(fail)?;
    let response = JsFuture::from(window.fetch_with_request(&request));
    Ok(Download { url: url.to_string(), response })
}

impl Download {
    async fn bytes(self) -> Result<Vec<u8>, PackError> {
        let url = self.url;
        let fail = |error: JsValue| PackError(format!("{url}: {}", text(&error)));
        let response: Response = self.response.await.map_err(fail)?.unchecked_into();
        if !response.ok() {
            return Err(PackError(format!("{url}: the server said {}", response.status())));
        }
        let body = JsFuture::from(response.array_buffer().map_err(fail)?).await.map_err(fail)?;
        Ok(Uint8Array::new(&body).to_vec())
    }
}

/// The message of a JavaScript error.
fn text(error: &JsValue) -> String {
    let message = error.dyn_ref::<js_sys::Error>().map(|error| String::from(error.message()));
    message.unwrap_or_else(|| format!("{error:?}"))
}
