//! The Android entry point: `NerveActivity` loads this library, and
//! `android-activity` calls [`android_main`] on a thread of its own.
#![cfg(target_os = "android")]

mod activity;
mod credentials;
mod microphone;
mod notifications;
mod scanner;

use std::sync::Arc;

use android_activity::AndroidApp;
use android_logger::AndroidLogger;
use gpui_mobile::android::jni as host;
use nerve_log::{BoxedLayer, records};
use tracing::Level;

/// The system's log, which shows the time and the level itself.
fn logcat() -> BoxedLayer {
    let logger = AndroidLogger::new(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("nerve"),
    );
    records(
        Level::INFO,
        |_, _| true,
        move |record| {
            let level = match record.level {
                Level::ERROR => log::Level::Error,
                Level::WARN => log::Level::Warn,
                _ => log::Level::Info,
            };
            log::Log::log(
                &logger,
                &log::Record::builder()
                    .level(level)
                    .target(&record.target)
                    // Printed before the message.
                    .module_path(Some(&record.target))
                    .args(format_args!("{record}"))
                    .build(),
            );
        },
    )
}

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    nerve_log::install(vec![logcat()]);
    host::install_panic_hook();
    host::init_platform(&app);
    let Some(platform) = host::shared_platform() else {
        return tracing::error!("the Android platform did not start");
    };
    let Some(data) = app.internal_data_path() else {
        return tracing::error!("Android gave the app no folder");
    };
    // SAFETY: no other thread of the app reads the environment yet. Android
    // sets neither, and the shared code asks for both.
    unsafe {
        std::env::set_var("HOME", &data);
        std::env::set_var("TMPDIR", data.join("tmp"));
    }
    if let Err(e) = std::fs::create_dir_all(data.join("tmp")) {
        tracing::warn!("creating the folder for temporary files: {e}");
    }
    if let Err(e) = activity::init_tls() {
        tracing::error!("HTTPS is unavailable: {e}");
    }
    nerve_app::android::run(nerve_app::android::Options {
        platform: platform.into_rc(),
        data,
        device_name: activity::device_name(),
        credentials: Arc::new(credentials::Keystore),
        open_keyboard: Box::new(gpui_mobile::show_keyboard),
        scan: Box::new(scanner::scan),
        ask_for_microphone: Box::new(microphone::ask),
        notifications: Box::new(notifications::System),
        taps: notifications::taps(),
        leave: Box::new(activity::leave),
        dark: Box::new(activity::set_dark),
        restart: Box::new(activity::restart),
        open_url: Box::new(activity::open_url),
    });
}
