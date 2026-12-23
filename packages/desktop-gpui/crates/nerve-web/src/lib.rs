//! The browser entry point: `wasm-bindgen` calls [`start`] when the page
//! (`index.html`) loads the module.
#![cfg(target_family = "wasm")]

use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn start() {
    nerve_app::web::run();
}
