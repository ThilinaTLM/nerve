//! "Open folder" when the daemon runs on another machine, or this client runs
//! in a browser: the system's folder dialog would show the wrong computer, so
//! this one browses the daemon's folders (the web's `FolderBrowserView`).
//!
//! One picker does everything: Enter or a click goes into a folder, typing
//! filters, and a typed path or an unknown name offers to go there or to
//! create it. The button opens the folder being shown.

use gpui::prelude::*;
use gpui::{App, Context, Entity, FocusHandle, Focusable, SharedString, Task, Window, div, rems};
use nerve_client::contracts::{
    FilesystemDirectoriesCreate, FilesystemDirectoriesCreateParams, FilesystemDirectoriesList,
    FilesystemDirectoriesListParams, FilesystemDirectoriesListResult, FilesystemLocationsGet,
    FilesystemLocationsGetParams, FilesystemLocationsGetResult,
};
use nerve_ui::components::{Picker, PickerEvent, PickerItem, PickerMode, PickerSection};
use nerve_ui::prelude::*;

use crate::hub::Hub;

/// What a row does, encoded in its id.
const GO: &str = "go:";
const CREATE: &str = "create:";

pub struct FolderDialog {
    focus: FocusHandle,
    hub: Entity<Hub>,
    picker: Entity<Picker>,
    /// Home, drives and the like; shown with the first folder.
    places: Vec<(SharedString, String)>,
    listing: Option<FilesystemDirectoriesListResult>,
    show_hidden: bool,
    query: String,
    error: Option<SharedString>,
    /// The request in flight; a newer one replaces it.
    loading: Option<Task<()>>,
}

impl FolderDialog {
    pub fn open(hub: Entity<Hub>, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| {
            let picker = cx.new(|cx| {
                Picker::new("folder-dialog-list", PickerMode::Single, window, cx)
                    .dismiss_on_confirm(false)
                    .searchable("Filter, or type a path or a new name", window, cx)
                    // The dialog's width, less its padding, plus the
                    // picker's own padding (see `render`).
                    .width(rems(41.5))
                    .max_list_height(rems(20.))
                    .empty_text("No folders here.")
            });
            cx.subscribe_in(&picker, window, Self::on_picker).detach();
            let mut this = Self {
                focus: cx.focus_handle(),
                hub,
                picker,
                places: Vec::new(),
                listing: None,
                show_hidden: false,
                query: String::new(),
                error: None,
                loading: None,
            };
            this.load_places(cx);
            this.go(None, cx);
            this
        });
        let picker = view.read(cx).picker.clone();
        ModalLayer::open(view, ModalOptions::default(), window, cx);
        picker.update(cx, |p, cx| p.focus(window, cx));
    }

    fn on_picker(
        &mut self,
        _: &Entity<Picker>,
        event: &PickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PickerEvent::Confirm(id) => {
                if let Some(path) = id.strip_prefix(GO) {
                    self.go(Some(path.to_string()), cx);
                } else if let Some(name) = id.strip_prefix(CREATE) {
                    self.create(name.to_string(), cx);
                }
            }
            PickerEvent::QueryChanged(query) => {
                self.query = query.clone();
                self.error = None;
                cx.notify();
                self.refresh_rows(cx);
                // Enter must not create a folder because "Create" was the
                // row for the previous text.
                self.picker.update(cx, |p, cx| p.highlight_first(cx));
            }
            PickerEvent::Dismiss => ModalLayer::close(window, cx),
            _ => {}
        }
    }

    fn load_places(&self, cx: &mut Context<Self>) {
        let client = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            // Browsing works without them, and the listing reports real errors.
            if let Ok(found) = client
                .request::<FilesystemLocationsGet>(&FilesystemLocationsGetParams::default())
                .await
            {
                let _ = this.update(cx, |this, cx| {
                    this.places = places(found);
                    this.refresh_rows(cx);
                });
            }
        })
        .detach();
    }

    /// Shows `path`, or the daemon's default folder. A folder that cannot be
    /// read leaves the current one in place, with the reason.
    fn go(&mut self, path: Option<String>, cx: &mut Context<Self>) {
        let client = self.hub.read(cx).workbench.clone();
        let params = FilesystemDirectoriesListParams {
            path,
            show_hidden: Some(self.show_hidden),
        };
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = client.request::<FilesystemDirectoriesList>(&params).await;
            let _ = this.update(cx, |this, cx| {
                this.loading = None;
                match result {
                    Ok(listing) => {
                        this.listing = Some(listing);
                        this.error = None;
                        this.query.clear();
                        this.picker.update(cx, |p, cx| p.reset(cx));
                        this.refresh_rows(cx);
                    }
                    Err(e) => this.error = Some(explain(&e.to_string(), params.path.as_deref())),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Creates a folder in the one being shown, and goes into it.
    fn create(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(listing) = &self.listing else { return };
        let client = self.hub.read(cx).workbench.clone();
        let params = FilesystemDirectoriesCreateParams {
            parent: listing.path.clone(),
            name,
        };
        self.loading = Some(cx.spawn(async move |this, cx| {
            let result = client.request::<FilesystemDirectoriesCreate>(&params).await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(created) => this.go(Some(created.path), cx),
                Err(e) => {
                    this.loading = None;
                    this.error = Some(e.to_string().into());
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let sections = sections(self.listing.as_ref(), &self.places, &self.query);
        self.picker.update(cx, |p, cx| p.set_sections(sections, cx));
    }

    fn open_current(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(listing) = &self.listing else { return };
        let path = listing.path.clone();
        self.hub.update(cx, |hub, cx| hub.open_folder(path, cx));
        ModalLayer::close(window, cx);
    }
}

/// The daemon passes on the system's error for a folder it cannot list.
fn explain(error: &str, path: Option<&str>) -> SharedString {
    let path = path.unwrap_or("the default folder");
    if error.contains("ENOENT") {
        format!("{path} does not exist.").into()
    } else if error.contains("EACCES") || error.contains("EPERM") {
        format!("Nerve is not allowed to read {path}.").into()
    } else {
        error.to_string().into()
    }
}

fn places(found: FilesystemLocationsGetResult) -> Vec<(SharedString, String)> {
    let places = found.places.into_iter().map(|p| (p.label, p.path));
    let locations = found.locations.into_iter().map(|l| (l.label, l.path));
    let mut all: Vec<(SharedString, String)> = Vec::new();
    for (label, path) in places.chain(locations) {
        if !all.iter().any(|(_, known)| *known == path) {
            all.push((label.into(), path));
        }
    }
    all
}

/// Whether the typed text is a path instead of a filter: `/a`, `~/a`, `C:\a`.
fn is_path(query: &str) -> bool {
    query.starts_with(['/', '~', '\\']) || query.as_bytes().get(1) == Some(&b':')
}

fn sections(
    listing: Option<&FilesystemDirectoriesListResult>,
    places: &[(SharedString, String)],
    query: &str,
) -> Vec<PickerSection> {
    let query = query.trim();
    let mut sections = Vec::new();
    if is_path(query) {
        sections.push(PickerSection::new(
            None::<SharedString>,
            vec![
                PickerItem::new(format!("{GO}{query}"), format!("Go to {query}"))
                    .icon(IconName::ArrowRight)
                    .keyword(query.to_string()),
            ],
        ));
        return sections;
    }
    let Some(listing) = listing else {
        return sections;
    };
    let mut folders = Vec::new();
    if let Some(parent) = &listing.parent {
        folders.push(
            PickerItem::new(format!("{GO}{parent}"), "Parent folder")
                .icon(IconName::ArrowUp)
                .secondary(parent.clone()),
        );
    }
    folders.extend(listing.entries.iter().map(|entry| {
        let repository = entry.signals.iter().any(|s| s.to_string() == "git");
        let row = PickerItem::new(format!("{GO}{}", entry.path), entry.name.clone())
            .icon(IconName::Folder);
        if repository { row.trailing("git") } else { row }
    }));
    sections.push(PickerSection::new(None::<SharedString>, folders));
    let exists = listing.entries.iter().any(|e| e.name == query);
    if !query.is_empty() && !exists && !query.contains(['/', '\\']) {
        sections.push(PickerSection::new(
            None::<SharedString>,
            vec![
                PickerItem::new(
                    format!("{CREATE}{query}"),
                    format!("Create folder “{query}”"),
                )
                .icon(IconName::FolderPlus)
                .keyword(query.to_string()),
            ],
        ));
    }
    let rows: Vec<_> = places
        .iter()
        .filter(|(_, path)| {
            *path != listing.path
                && Some(path) != listing.parent.as_ref()
                && !listing.entries.iter().any(|e| e.path == *path)
        })
        .map(|(label, path)| {
            PickerItem::new(format!("{GO}{path}"), label.clone())
                .icon(IconName::ArrowRight)
                .secondary(path.clone())
        })
        .collect();
    if !rows.is_empty() {
        sections.push(PickerSection::new(Some("Places"), rows));
    }
    sections
}

impl Focusable for FolderDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for FolderDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let path = self.listing.as_ref().map(|l| l.path.clone());
        let this = cx.entity().downgrade();
        DialogShell::new("folder-dialog", &self.focus, "Open folder")
            .size(DialogSize::Medium)
            .description(path.clone().unwrap_or_else(|| "Loading folders…".into()))
            // The rows' icons line up with the title. One height, so the
            // dialog stays put from folder to folder.
            .child(div().mx_neg_2().h(rems(23.)).child(self.picker.clone()))
            .when_some(self.error.clone(), |el, error| {
                el.child(Label::new(error).color(TextColor::Status(Tone::Destructive)))
            })
            .footer(
                Button::new(
                    "folder-dialog-hidden",
                    if self.show_hidden {
                        "Hide hidden folders"
                    } else {
                        "Show hidden folders"
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_hidden = !this.show_hidden;
                    let path = this.listing.as_ref().map(|l| l.path.clone());
                    this.go(path, cx);
                })),
            )
            .footer(
                Button::new("folder-dialog-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("folder-dialog-open", "Open this folder")
                    .style(ButtonStyle::Solid)
                    .disabled(path.is_none() || self.loading.is_some())
                    .on_click(move |_, window, cx| {
                        let _ = this.update(cx, |this, cx| this.open_current(window, cx));
                    }),
            )
    }
}

#[cfg(test)]
#[path = "tests/folder_dialog.rs"]
mod tests;
