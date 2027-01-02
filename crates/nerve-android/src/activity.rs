//! What passes between the app and `NerveActivity.java`.

use gpui_mobile::android::jni as host;
use gpui_mobile::{
    StatusBarContentStyle, SystemChromeStyle, set_system_chrome_with_navigation_bar_style,
};
use jni::objects::{JObject, JValue};
use jni::{jni_sig, jni_str};

/// Gives the icons of the status and navigation bars a colour that shows. The
/// app draws behind both bars.
pub fn set_dark(dark: bool) {
    let icons = if dark {
        StatusBarContentStyle::Light
    } else {
        StatusBarContentStyle::Dark
    };
    let style = SystemChromeStyle {
        status_bar_style: icons,
        ..Default::default()
    };
    set_system_chrome_with_navigation_bar_style(&style, icons);
    let method = if dark {
        jni_str!("useDarkSplash")
    } else {
        jni_str!("useLightSplash")
    };
    if let Err(e) = call(method, jni_sig!("()V"), &[]) {
        tracing::warn!("choosing the splash screen: {e}");
    }
}

/// Calls a method of `NerveActivity` and returns what it does.
pub fn call(
    name: &'static jni::strings::JNIStr,
    signature: jni::signature::MethodSignature<'static, 'static>,
    arguments: &[&str],
) -> Result<Option<bool>, String> {
    host::with_env(|env| {
        let activity = host::activity(env)?;
        let mut strings = Vec::new();
        for argument in arguments {
            strings.push(env.new_string(argument).map_err(|e| e.to_string())?);
        }
        let values: Vec<JValue> = strings.iter().map(|s| JValue::Object(s)).collect();
        env.call_method(&activity, name, signature, &values)
            .map(|value| value.z().ok())
            .map_err(|e| {
                env.exception_clear();
                e.to_string()
            })
    })
}

/// Puts the app in the background.
pub fn leave() {
    if let Err(e) = call(jni_str!("leave"), jni_sig!("()V"), &[]) {
        tracing::warn!("leaving the app: {e}");
    }
}

/// Opens a web page in the browser.
pub fn open_url(url: &str) {
    if let Err(e) = call(
        jni_str!("openUrl"),
        jni_sig!("(Ljava/lang/String;)V"),
        &[url],
    ) {
        tracing::warn!("opening {url}: {e}");
    }
}

/// Ends the process and starts the app again.
pub fn restart() {
    if let Err(e) = call(jni_str!("restart"), jni_sig!("()V"), &[]) {
        tracing::error!("starting the app again: {e}");
    }
}

/// Certificates are checked by Android, which needs the app's context.
pub fn init_tls() -> Result<(), String> {
    host::with_env(|env| {
        let activity = host::activity(env)?;
        let context: JObject = env
            .call_method(
                &activity,
                jni_str!("getApplicationContext"),
                jni_sig!("()Landroid/content/Context;"),
                &[],
            )
            .and_then(|value| value.l())
            .map_err(|e| e.to_string())?;
        rustls_platform_verifier::android::init_with_env(env, context).map_err(|e| e.to_string())
    })
}

/// The phone's model, as the server lists it.
pub fn device_name() -> String {
    let model = host::with_env(|env| {
        let build = env
            .find_class(jni_str!("android/os/Build"))
            .map_err(|e| e.to_string())?;
        let model = env
            .get_static_field(&build, jni_str!("MODEL"), jni_sig!("Ljava/lang/String;"))
            .and_then(|value| value.l())
            .map_err(|e| e.to_string())?;
        Ok(host::get_string(env, &model))
    });
    match model {
        Ok(model) if !model.is_empty() => format!("Nerve for Android ({model})"),
        _ => "Nerve for Android".into(),
    }
}
