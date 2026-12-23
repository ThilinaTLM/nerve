//! No PDF view in a browser yet: `hayro` renders on threads.
//! `capabilities().pdf` keeps the file tab from opening one.

use std::sync::Arc;

use gpui::{App, Context, EventEmitter, IntoElement, Render, Window};

pub fn bind_keys(_cx: &mut App) {}

pub enum PdfEvent {
    Failed(String),
}

pub enum PdfView {}

impl PdfView {
    pub fn new(_bytes: Arc<[u8]>, _name: String, _cx: &mut Context<Self>) -> Self {
        unreachable!("capabilities().pdf is false")
    }
}

impl EventEmitter<PdfEvent> for PdfView {}

impl Render for PdfView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}
