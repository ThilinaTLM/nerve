//! The browser entry point: the page (`index.html`) loads the module and calls
//! [`start`].
#![cfg(target_family = "wasm")]

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn start(origin: String, webgpu: bool) {
    nerve_app::web::run(origin, webgpu);
}
