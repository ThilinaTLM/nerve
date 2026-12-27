//! Folders a launch of the app asks to open: shown with the same
//! confirmation as a drop, once the server's projects are known.

use std::path::PathBuf;

use gpui::{Context, Window};

use super::Workspace;
use crate::shell::drop_to_open;

impl Workspace {
    pub(crate) fn open_requested(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The system also hands over files, which only drops offer to open.
        self.open_requests
            .extend(paths.into_iter().filter(|path| path.is_dir()));
        self.present_open_requests(window, cx);
    }

    pub(super) fn watch_open_requests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.hub.read(cx).index.clone();
        cx.observe_in(&index, window, |this, _, window, cx| {
            this.present_open_requests(window, cx);
        })
        .detach();
    }

    fn present_open_requests(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_requests.is_empty() || !self.hub.read(cx).index.read(cx).is_loaded() {
            return;
        }
        let paths = std::mem::take(&mut self.open_requests);
        drop_to_open::present(self.hub.clone(), paths, window, cx);
    }
}
