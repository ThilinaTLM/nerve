//! Files the app cannot draw in a browser, shown by the browser itself in a
//! `<dialog>` over the page: audio, video, and a link to open or keep the rest.
//! A link is a real one, so a popup blocker lets it through.

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast as _, JsValue};

/// Shows a file that was read from the server.
pub fn present(name: &str, content_type: &str, bytes: &[u8]) -> Result<(), String> {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(content_type);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(message)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(message)?;
    let kind = content_type.split('/').next().unwrap_or("");
    let revoke = {
        let url = url.clone();
        move || {
            let _ = web_sys::Url::revoke_object_url(&url);
        }
    };
    dialog(name, revoke, |document, body| {
        if matches!(kind, "audio" | "video") {
            let player = document.create_element(kind)?;
            player.set_attribute("src", &url)?;
            player.set_attribute("controls", "")?;
            player.set_attribute("autoplay", "")?;
            player.set_attribute("playsinline", "")?;
            player.set_attribute("style", "max-width:100%;max-height:70vh")?;
            body.append_child(&player)?;
        } else {
            // A PDF opens in the browser's viewer; anything else is kept.
            if content_type == "application/pdf" {
                body.append_child(&link(document, &url, "Open in a new tab", None)?.into())?;
            }
            body.append_child(&link(document, &url, "Download", Some(name))?.into())?;
        }
        Ok(())
    })
}

/// Shows a link to a page the server made (the HTML preview).
pub fn present_link(name: &str, url: &str) -> Result<(), String> {
    dialog(
        name,
        || {},
        |document, body| {
            body.append_child(&link(document, url, "Open the preview in a new tab", None)?.into())?;
            Ok(())
        },
    )
}

fn message(error: JsValue) -> String {
    format!("The browser could not show the file: {error:?}")
}

fn link(
    document: &web_sys::Document,
    url: &str,
    text: &str,
    download: Option<&str>,
) -> Result<web_sys::Element, JsValue> {
    let a = document.create_element("a")?;
    a.set_attribute("href", url)?;
    a.set_text_content(Some(text));
    match download {
        Some(name) => a.set_attribute("download", name)?,
        None => {
            a.set_attribute("target", "_blank")?;
            a.set_attribute("rel", "noopener")?;
        }
    }
    a.set_attribute("style", "color:inherit;padding:0.5rem 0")?;
    Ok(a)
}

/// A modal `<dialog>` with `name`, the content `fill` adds and a Close button.
/// The browser gives it the focus, closes it on Escape and puts it above the
/// canvas. `closed` runs once it is gone.
fn dialog(
    name: &str,
    closed: impl FnOnce() + 'static,
    fill: impl FnOnce(&web_sys::Document, &web_sys::Element) -> Result<(), JsValue>,
) -> Result<(), String> {
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("No page.")?;
    let build = || -> Result<web_sys::HtmlDialogElement, JsValue> {
        let dialog: web_sys::HtmlDialogElement = document.create_element("dialog")?.dyn_into()?;
        dialog.set_attribute("aria-label", name)?;
        dialog.set_attribute(
            "style",
            "max-width:min(90vw,60rem);border:1px solid #8886;border-radius:0.75rem;\
             padding:1rem;background:#2a241b;color:#eee;font:1rem system-ui",
        )?;
        let body = document.create_element("div")?;
        body.set_attribute("style", "display:flex;flex-direction:column;gap:0.75rem")?;
        let title = document.create_element("strong")?;
        title.set_text_content(Some(name));
        title.set_attribute("style", "overflow-wrap:anywhere")?;
        body.append_child(&title)?;
        fill(&document, &body)?;
        let form = document.create_element("form")?;
        form.set_attribute("method", "dialog")?;
        let close = document.create_element("button")?;
        close.set_text_content(Some("Close"));
        close.set_attribute("style", "padding:0.5rem 1rem;font:inherit")?;
        form.append_child(&close)?;
        body.append_child(&form)?;
        dialog.append_child(&body)?;
        document
            .body()
            .ok_or_else(|| JsValue::from_str("no body"))?
            .append_child(&dialog)?;
        Ok(dialog)
    };
    let dialog = build().map_err(message)?;
    let gone = dialog.clone();
    let on_close = Closure::once_into_js(move || {
        // Removing the element also stops what it plays.
        gone.remove();
        closed();
    });
    dialog
        .add_event_listener_with_callback("close", on_close.unchecked_ref())
        .map_err(message)?;
    dialog.show_modal().map_err(message)
}
