//! The browser's HTML preview: the server holds the file in a sandboxed page
//! that opens in a new tab. The desktop hands the file to another app instead.

use gpui::{AppContext as _, Context};
use nerve_client::contracts::HtmlPreviewCreateRequest;

use super::{FilePane, message};
use crate::capabilities::capabilities;
use crate::files::kind::FileKind;

impl FilePane {
    /// Only a complete text file inside the project can be previewed.
    pub(super) fn can_preview_html(&self, cx: &gpui::App) -> bool {
        !capabilities().local_files
            // The preview is a page for the browser, which iroh does not reach.
            && !self.hub.read(cx).daemon.is_iroh()
            && !outside_project(&self.tab.path)
            && self.doc.as_ref().is_some_and(|d| {
                d.kind == FileKind::Html && d.response.text.is_some() && !d.response.truncated
            })
    }

    /// Previews the text in the editor, saved or not. External resources stay
    /// blocked: a page in its own tab has no one to ask.
    pub(super) fn preview_html(&mut self, cx: &mut Context<Self>) {
        self.revoke_html_preview(cx);
        let request = HtmlPreviewCreateRequest {
            project_id: self.tab.project_id.clone(),
            path: self.tab.path.clone(),
            text: self.editor(cx).read(cx).rope(cx).to_string(),
            approvals: None,
        };
        let name = self.file_name().to_string();
        let target = self.hub.read(cx).daemon.clone();
        // The page may be served elsewhere than the daemon it uses.
        let origin = nerve_client::daemon_origin(&target).unwrap_or_default();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    nerve_client::create_html_preview(&target, &request).await
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let shown = result.map_err(|e| message(&e)).and_then(|reply| {
                    // The reply must not send the tab anywhere else.
                    if reply.url != format!("/html-preview/{}/document", reply.id) {
                        return Err("Invalid HTML preview capability response.".into());
                    }
                    this.html_preview = Some(reply.id);
                    crate::viewer::present_link(&name, &format!("{origin}{}", reply.url))
                });
                if let Err(e) = shown {
                    tracing::error!("previewing {name}: {e}");
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn revoke_html_preview(&mut self, cx: &mut gpui::App) {
        let Some(id) = self.html_preview.take() else {
            return;
        };
        let target = self.hub.read(cx).daemon.clone();
        cx.background_spawn(async move {
            if let Err(e) = nerve_client::revoke_html_preview(&target, &id).await {
                tracing::debug!("closing an HTML preview: {e:#}");
            }
        })
        .detach();
    }
}

fn outside_project(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with('\\')
        || path.as_bytes().get(1) == Some(&b':')
        || path.split(['/', '\\']).any(|part| part == "..")
}
