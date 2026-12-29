//! Files the user attaches to a prompt in a browser, which gives the page their
//! content but not where they are.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use anyhow::{Result, anyhow, bail};
use futures::FutureExt as _;
use futures::channel::oneshot;
use gpui::{App, AsyncApp};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;

pub enum LocalFile {
    Picked(web_sys::File),
    /// GPUI knows paths; a browser never gives it one.
    Path(PathBuf),
}

impl LocalFile {
    pub fn new(path: PathBuf) -> Self {
        Self::Path(path)
    }

    pub fn name(&self) -> String {
        match self {
            Self::Picked(file) => file.name(),
            Self::Path(path) => path.to_string_lossy().into_owned(),
        }
    }

    pub fn daemon_path(&self) -> Option<PathBuf> {
        None
    }

    /// The type and bytes.
    pub async fn read(self, max_bytes: usize, _: &AsyncApp) -> Result<(String, Vec<u8>)> {
        let Self::Picked(file) = self else {
            bail!("A browser cannot read this file.");
        };
        if file.size() > max_bytes as f64 {
            bail!("{}", too_large(max_bytes));
        }
        let content = JsFuture::from(file.array_buffer())
            .await
            .map_err(|e| anyhow!("The browser could not read the file: {e:?}"))?;
        let mime = match file.type_() {
            mime if mime.is_empty() => "application/octet-stream".into(),
            mime => mime,
        };
        Ok((mime, js_sys::Uint8Array::new(&content).to_vec()))
    }
}

pub fn too_large(max_bytes: usize) -> String {
    format!("Files must be {} MiB or smaller.", max_bytes / 1024 / 1024)
}

/// Lets the user choose files; none when they cancel. Call it while handling a
/// tap: a browser opens its file dialog only then.
pub fn pick(_: &App) -> impl Future<Output = Result<Vec<LocalFile>>> + use<> {
    let picked = open_dialog().map_err(|e| anyhow!("The browser opened no file dialog: {e:?}"));
    async move {
        // A browser that does not report a cancelled dialog leaves this waiting.
        Ok(picked?.map(Result::unwrap_or_default).await)
    }
}

fn open_dialog() -> Result<oneshot::Receiver<Vec<LocalFile>>, JsValue> {
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or_else(|| JsValue::from_str("no page"))?;
    let input: web_sys::HtmlInputElement = document.create_element("input")?.dyn_into()?;
    input.set_type("file");
    input.set_multiple(true);
    input.set_attribute("style", "display:none")?;
    // Safari reports nothing for an input outside the page.
    document
        .body()
        .ok_or_else(|| JsValue::from_str("no body"))?
        .append_child(&input)?;

    let (sender, receiver) = oneshot::channel();
    let sender = Rc::new(RefCell::new(Some(sender)));
    for event in ["change", "cancel"] {
        let (sender, chosen) = (sender.clone(), input.clone());
        let done = Closure::once_into_js(move || {
            let files = chosen.files();
            let files = (0..files.as_ref().map_or(0, web_sys::FileList::length))
                .filter_map(|i| files.as_ref()?.get(i))
                .map(LocalFile::Picked)
                .collect();
            chosen.remove();
            if let Some(sender) = sender.borrow_mut().take() {
                let _ = sender.send(files);
            }
        });
        input.add_event_listener_with_callback(event, done.unchecked_ref())?;
    }
    input.click();
    Ok(receiver)
}
