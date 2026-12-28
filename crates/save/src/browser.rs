//! The browser part of the save module.
//!
//! WORLD. IndexedDB, because the local storage is too small for a world. The database
//! has one store with the two slots, the number of the latest slot, and the last
//! damaged file. One transaction writes a slot and its number, so a stop of the browser
//! never leaves a half save.
//! PREFERENCES. The local storage.
//! TABS. A lock of the Web Locks API. The browser frees it when the tab closes, also
//! after a crash.

use crate::service::{Browser, Event, Notice, Question, Storage};
use brick_core::save::{LocalFuture, PREFERENCES_KEY, SAVE_FILE_NAME};
use brick_core::ui::UI_ROOT_ID;
use js_sys::{Array, Function, Promise, Reflect, Uint8Array};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    BeforeUnloadEvent, Blob, BlobPropertyBag, Document, Element, HtmlAnchorElement,
    HtmlButtonElement, HtmlDialogElement, HtmlInputElement, IdbDatabase, IdbOpenDbRequest,
    IdbTransaction, IdbTransactionMode, Url, Window,
};

const DATABASE: &str = "brickgame";
const STORE: &str = "world";
const SLOT_KEYS: [&str; 2] = ["slot0", "slot1"];
const LATEST_KEY: &str = "latest";
const DAMAGED_KEY: &str = "damaged";
const LOCK: &str = "brickgame.world";
/// During a reload, the browser needs a moment to free the lock of the old page.
const LOCK_WAIT_MS: i32 = 500;
/// How long the browser can read the data of a download.
const DOWNLOAD_MS: i32 = 60_000;

type Events = Rc<RefCell<VecDeque<Event>>>;

#[wasm_bindgen]
extern "C" {
    /// `navigator.locks`. web-sys has it only with a special compiler flag.
    type LockManager;
    #[wasm_bindgen(method, catch)]
    fn request(this: &LockManager, name: &str, granted: &JsValue) -> Result<Promise, JsValue>;
}

/// The browser of the player.
pub struct WebBrowser {
    events: Events,
    unsaved: Rc<Cell<bool>>,
    /// The file dialog belongs to this element.
    input: HtmlInputElement,
}

impl WebBrowser {
    /// Adds the style and the listeners of this module to the page.
    pub fn new() -> Self {
        let style: Element = create("style");
        style.set_text_content(Some(include_str!("save.css")));
        body().append_child(&style).expect("the page takes the style");

        let unsaved = Rc::new(Cell::new(false));
        let ask = unsaved.clone();
        let on_exit = Closure::<dyn FnMut(_)>::new(move |event: BeforeUnloadEvent| {
            if ask.get() {
                event.prevent_default();
                event.set_return_value("unsaved");
            }
        });
        listen(&window(), "beforeunload", on_exit.into_js_value());

        let events = Events::default();
        Self { input: file_input(events.clone()), events, unsaved }
    }
}

impl Browser for WebBrowser {
    fn open(&mut self) -> LocalFuture<Storage> {
        let events = self.events.clone();
        Box::pin(async move {
            let granted = request_lock();
            let late = Promise::new(&mut |resolve, _| {
                // The lock gives `true`, and this gives `undefined`.
                let _ = window()
                    .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, LOCK_WAIT_MS);
            });
            let race = Promise::race(&Array::of2(&granted, &late));
            let first_tab = JsFuture::from(race).await.is_ok_and(|value| value.is_truthy());
            if !first_tab {
                spawn_local(async move {
                    if JsFuture::from(granted).await.is_ok() {
                        let storage = read_storage(true).await;
                        events.borrow_mut().push_back(Event::TakeOver(storage));
                    }
                });
            }
            read_storage(first_tab).await
        })
    }

    fn store(&mut self, slot: usize, file: Vec<u8>) {
        let events = self.events.clone();
        spawn_local(async move {
            let entries = [
                (SLOT_KEYS[slot], Uint8Array::from(&*file).into()),
                (LATEST_KEY, JsValue::from(slot as u32)),
            ];
            let result = write(&entries).await;
            if let Err(error) = &result {
                web_sys::console::error_2(&"The world is not stored:".into(), error);
            }
            events.borrow_mut().push_back(Event::Stored(result.is_ok()));
        });
    }

    fn set_aside(&mut self, file: Vec<u8>) {
        spawn_local(async move {
            // It is only for an examination, so an error changes nothing for the player.
            let _ = write(&[(DAMAGED_KEY, Uint8Array::from(&*file).into())]).await;
        });
    }

    fn read_preferences(&self) -> Option<String> {
        window().local_storage().ok()??.get_item(PREFERENCES_KEY).ok()?
    }

    fn write_preferences(&mut self, text: &str) {
        // Without a local storage, the settings are valid until the page closes.
        if let Ok(Some(storage)) = window().local_storage() {
            let _ = storage.set_item(PREFERENCES_KEY, text);
        }
    }

    fn next_event(&mut self) -> Option<Event> {
        self.events.borrow_mut().pop_front()
    }

    fn download(&mut self, file: Vec<u8>) {
        if let Err(error) = download(&file) {
            web_sys::console::error_2(&"The download failed:".into(), &error);
        }
    }

    fn choose_file(&mut self) {
        // Else the browser sends no event for the same file again.
        self.input.set_value("");
        self.input.click();
    }

    fn ask(&mut self, question: Question) {
        ask(question, self.events.clone());
    }

    fn notify(&mut self, notice: Option<Notice>) {
        if let Some(old) = document().get_element_by_id("save-notice") {
            old.remove();
        }
        let (Some(notice), Some(root)) = (notice, document().get_element_by_id(UI_ROOT_ID)) else {
            return;
        };
        let element: Element = create("div");
        element.set_id("save-notice");
        let _ = element.set_attribute("role", "status");
        let text: Element = create("p");
        text.set_text_content(Some(&notice.text()));
        let close = button("Close");
        let shown = element.clone();
        on_click(&close, move || shown.remove());
        let _ = element.append_child(&text);
        let _ = element.append_child(&close);
        let _ = root.append_child(&element);
    }

    fn keep_data(&mut self) {
        // The browser decides. The game works also with a "no".
        if let Ok(promise) = window().navigator().storage().persist() {
            spawn_local(async move { drop(JsFuture::from(promise).await) });
        }
    }

    fn warn_on_exit(&mut self, warn: bool) {
        self.unsaved.set(warn);
    }

    fn random_seed(&mut self) -> u32 {
        (js_sys::Math::random() * f64::from(u32::MAX)) as u32
    }
}

// ---- The page ----

fn window() -> Window {
    web_sys::window().expect("the game runs in a window")
}

fn document() -> Document {
    window().document().expect("the window has a document")
}

fn body() -> Element {
    document().body().expect("the page has a body").into()
}

fn create<T: JsCast>(tag: &str) -> T {
    document().create_element(tag).expect("a known HTML element").unchecked_into()
}

fn button(label: &str) -> HtmlButtonElement {
    let button: HtmlButtonElement = create("button");
    button.set_type("button");
    button.set_text_content(Some(label));
    button
}

/// The JavaScript memory manager frees the closure together with the target.
fn listen(target: &web_sys::EventTarget, name: &str, closure: JsValue) {
    target
        .add_event_listener_with_callback(name, closure.unchecked_ref())
        .expect("a listener for a known event");
}

fn on_click(button: &HtmlButtonElement, act: impl FnMut() + 'static) {
    listen(button, "click", Closure::<dyn FnMut()>::new(act).into_js_value());
}

fn file_input(events: Events) -> HtmlInputElement {
    let input: HtmlInputElement = create("input");
    input.set_type("file");
    input.set_accept(".bin");
    input.set_id("save-file");
    input.set_hidden(true);
    let source = input.clone();
    let on_change = Closure::<dyn FnMut()>::new(move || {
        let Some(file) = source.files().and_then(|files| files.get(0)) else { return };
        let events = events.clone();
        spawn_local(async move {
            let bytes = JsFuture::from(file.array_buffer()).await;
            let bytes = bytes.ok().map(|buffer| Uint8Array::new(&buffer).to_vec());
            events.borrow_mut().push_back(Event::File(bytes));
        });
    });
    listen(&input, "change", on_change.into_js_value());
    body().append_child(&input).expect("the page takes the file input");
    input
}

fn download(file: &[u8]) -> Result<(), JsValue> {
    let options = BlobPropertyBag::new();
    options.set_type("application/octet-stream");
    let parts = Array::of1(&Uint8Array::from(file));
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
    let url = Url::create_object_url_with_blob(&blob)?;
    let link: HtmlAnchorElement = create("a");
    link.set_href(&url);
    link.set_download(SAVE_FILE_NAME);
    link.click();
    let free = Closure::once_into_js(move || drop(Url::revoke_object_url(&url)));
    window()
        .set_timeout_with_callback_and_timeout_and_arguments_0(free.unchecked_ref(), DOWNLOAD_MS)?;
    Ok(())
}

/// The browser closes the dialog for Esc also. That is the answer "cancel".
fn ask(question: Question, events: Events) {
    let dialog: HtmlDialogElement = create("dialog");
    dialog.set_id("save-question");
    let text: Element = create("p");
    text.set_text_content(Some(question.text));
    let (yes, cancel) = (button(question.yes), button("Cancel"));
    for (button, answer) in [(&yes, "yes"), (&cancel, "")] {
        let dialog = dialog.clone();
        on_click(button, move || dialog.close_with_return_value(answer));
    }
    // The keys of the game do nothing during the question.
    let keep = Closure::<dyn FnMut(web_sys::Event)>::new(|event: web_sys::Event| {
        event.stop_propagation();
    });
    listen(&dialog, "keydown", keep.into_js_value());
    let closed = dialog.clone();
    let on_close = Closure::<dyn FnMut()>::new(move || {
        events.borrow_mut().push_back(Event::Answer(closed.return_value() == "yes"));
        closed.remove();
    });
    listen(&dialog, "close", on_close.into_js_value());
    // The first button has the focus, so Enter does not delete a world.
    for element in [&text, cancel.as_ref(), yes.as_ref()] {
        let _ = dialog.append_child(element);
    }
    let _ = body().append_child(&dialog);
    let _ = dialog.show_modal();
}

// ---- The lock ----

/// A promise that gives `true` when this tab has the lock. The tab keeps the lock
/// until it closes.
fn request_lock() -> Promise {
    Promise::new(&mut |resolve: Function, _| {
        let locks = Reflect::get(&window().navigator(), &"locks".into());
        let Some(locks) = locks.ok().filter(|locks| locks.is_object()) else {
            // A browser without locks: each tab is the first tab.
            let _ = resolve.call1(&JsValue::NULL, &JsValue::TRUE);
            return;
        };
        let granted = resolve.clone();
        let on_granted = Closure::once_into_js(move || {
            let _ = granted.call1(&JsValue::NULL, &JsValue::TRUE);
            // The browser holds the lock until this promise ends: never.
            Promise::new(&mut |_, _| {})
        });
        let request = locks.unchecked_ref::<LockManager>().request(LOCK, &on_granted);
        spawn_local(async move {
            let failed = match request {
                Ok(end) => JsFuture::from(end).await.is_err(),
                Err(_) => true,
            };
            if failed {
                let _ = resolve.call1(&JsValue::NULL, &JsValue::TRUE);
            }
        });
    })
}

// ---- IndexedDB ----

async fn database() -> Result<IdbDatabase, JsValue> {
    let factory = window().indexed_db()?.ok_or("The browser has no IndexedDB.")?;
    let request: IdbOpenDbRequest = factory.open_with_u32(DATABASE, 1)?;
    let source = request.clone();
    let on_upgrade = Closure::<dyn FnMut()>::new(move || {
        let database: IdbDatabase = source.result().expect("the new database").unchecked_into();
        // An error here also fails the open request.
        let _ = database.create_object_store(STORE);
    });
    request.set_onupgradeneeded(Some(on_upgrade.as_ref().unchecked_ref()));
    let done = Promise::new(&mut |resolve, reject| {
        request.set_onsuccess(Some(&resolve));
        request.set_onerror(Some(&reject));
    });
    let result = JsFuture::from(done).await;
    match result {
        Ok(_) => Ok(request.result()?.unchecked_into()),
        Err(event) => Err(request.error().ok().flatten().map_or(event, JsValue::from)),
    }
}

/// Waits for the end of a transaction. All its requests must be there before.
async fn finish(transaction: &IdbTransaction) -> Result<(), JsValue> {
    let done = Promise::new(&mut |resolve, reject| {
        transaction.set_oncomplete(Some(&resolve));
        transaction.set_onabort(Some(&reject));
    });
    match JsFuture::from(done).await {
        Ok(_) => Ok(()),
        Err(event) => Err(transaction.error().map_or(event, JsValue::from)),
    }
}

async fn write(entries: &[(&str, JsValue)]) -> Result<(), JsValue> {
    // A new connection for each save: a browser can close one that is not in use.
    let database = database().await?;
    let result = async {
        let mode = IdbTransactionMode::Readwrite;
        let transaction = database.transaction_with_str_and_mode(STORE, mode)?;
        let store = transaction.object_store(STORE)?;
        for (key, value) in entries {
            store.put_with_key(value, &JsValue::from(*key))?;
        }
        finish(&transaction).await
    }
    .await;
    database.close();
    result
}

async fn read_storage(first_tab: bool) -> Storage {
    match read().await {
        Ok((latest, slots)) => Storage { first_tab, failed: false, latest, slots },
        Err(error) => {
            web_sys::console::error_2(&"The storage cannot be read:".into(), &error);
            Storage { first_tab, failed: true, ..Storage::default() }
        }
    }
}

type Slots = [Option<Vec<u8>>; 2];

async fn read() -> Result<(Option<usize>, Slots), JsValue> {
    let database = database().await?;
    let result = async {
        let transaction = database.transaction_with_str(STORE)?;
        let store = transaction.object_store(STORE)?;
        let get = |key: &str| store.get(&key.into());
        let latest = get(LATEST_KEY)?;
        let slots = [get(SLOT_KEYS[0])?, get(SLOT_KEYS[1])?];
        finish(&transaction).await?;
        let latest = latest.result()?.as_f64().map(|slot| slot as usize);
        let bytes = |value: JsValue| value.dyn_into::<Uint8Array>().ok().map(|b| b.to_vec());
        Ok((latest, [bytes(slots[0].result()?), bytes(slots[1].result()?)]))
    }
    .await;
    database.close();
    result
}
