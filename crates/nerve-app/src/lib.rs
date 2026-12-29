//! Nerve's client on GPUI: app state, models, views and the shell, shared by
//! the desktop binary (`nerve-desktop`), the browser build (`nerve-web`) and the
//! Android app (`nerve-android`). An entry point calls [`desktop::run`],
//! `web::run` or `android::run`.

// The desktop build reports what is unused. Here, code that only the desktop
// or its dev previews call would be reported too.
#![cfg_attr(
    any(target_family = "wasm", target_os = "android"),
    allow(dead_code, unused_imports)
)]

mod actions;
mod activity;
mod agent_view;
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
mod app_menu;
mod app_window;
mod attention;
#[cfg_attr(target_family = "wasm", path = "browser/audio.rs")]
mod audio;
mod backend;
mod background_commands;
mod background_work;
mod branches;
#[cfg(target_family = "wasm")]
mod browser;
mod capabilities;
pub mod client_log;
mod code_syntax;
mod command_output;
mod composer;
mod connection;
mod conversation;
mod conversation_item;
mod conversation_list;
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
mod desktop_identity;
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
mod dev;
mod diff_view;
mod extension_panels;
mod files;
mod git;
mod git_diff;
mod git_ui;
mod github;
mod hub;
#[cfg(all(
    debug_assertions,
    not(any(target_family = "wasm", target_os = "android"))
))]
pub mod lab;
mod launch_output;
mod launches;
mod load_timing;
#[cfg_attr(target_family = "wasm", path = "browser/local_file.rs")]
mod local_file;
mod local_storage;
mod logs;
mod markdown;
#[cfg_attr(target_family = "wasm", path = "unavailable/media.rs")]
mod media;
mod mermaid;
mod model;
mod notes;
mod notifications;
mod open_tabs;
#[cfg(any(target_os = "android", test))]
mod pairing_link;
mod panels;
#[cfg_attr(target_family = "wasm", path = "unavailable/pdf.rs")]
mod pdf;
mod project_index;
mod projects;
#[cfg(any(target_family = "wasm", test))]
mod push_status;
mod read_aloud;
mod relative_time;
mod review;
mod search;
mod sections_storage;
mod send_state;
mod servers;
mod settings;
mod settings_target;
mod shell;
mod start;
mod startup_failure;
mod tabs;
mod templates;
mod transcript;
mod trust;
#[cfg_attr(target_family = "wasm", path = "browser/viewer.rs")]
#[cfg_attr(not(target_family = "wasm"), path = "unavailable/viewer.rs")]
mod viewer;
mod views;
mod voice;

#[cfg(target_os = "android")]
pub mod android;
#[cfg(not(any(target_family = "wasm", target_os = "android")))]
pub mod desktop;
#[cfg(target_family = "wasm")]
pub mod web;

#[cfg(not(target_family = "wasm"))]
pub use connection::OwnedDaemon;
