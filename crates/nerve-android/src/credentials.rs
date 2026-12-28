//! Device credentials, one per server, encrypted by a key that never leaves the
//! Android keystore (`Credentials.java`).

use gpui_mobile::android::jni as host;
use jni::objects::JValue;
use jni::{jni_sig, jni_str};
use nerve_client::CredentialStore;

const CLASS: &str = "dev.nerve.android.Credentials";

pub struct Keystore;

impl CredentialStore for Keystore {
    fn load(&self, origin: &str) -> Option<String> {
        let loaded = host::with_env(|env| {
            let class = host::find_app_class(env, CLASS)?;
            let context = host::activity(env)?;
            let origin = env.new_string(origin).map_err(|e| e.to_string())?;
            let value = env.call_static_method(
                &class,
                jni_str!("load"),
                jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;"),
                &[JValue::Object(&context), JValue::Object(&origin)],
            );
            let value = value.and_then(|value| value.l()).map_err(|e| {
                env.exception_clear();
                e.to_string()
            })?;
            Ok(host::get_string(env, &value))
        });
        match loaded {
            Ok(credential) => Some(credential).filter(|credential| !credential.is_empty()),
            Err(e) => {
                tracing::warn!("the credential for {origin} could not be read: {e}");
                None
            }
        }
    }

    fn save(&self, origin: &str, credential: &str) {
        store(origin, Some(credential));
    }

    fn forget(&self, origin: &str) {
        store(origin, None);
    }
}

/// Keeps `credential`, or removes the one there is.
fn store(origin: &str, credential: Option<&str>) {
    let stored = host::with_env(|env| {
        let class = host::find_app_class(env, CLASS)?;
        let context = host::activity(env)?;
        let origin = env.new_string(origin).map_err(|e| e.to_string())?;
        let credential = env
            .new_string(credential.unwrap_or_default())
            .map_err(|e| e.to_string())?;
        env.call_static_method(
            &class,
            jni_str!("store"),
            jni_sig!("(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V"),
            &[
                JValue::Object(&context),
                JValue::Object(&origin),
                JValue::Object(&credential),
            ],
        )
        .map(|_| ())
        .map_err(|e| {
            env.exception_clear();
            e.to_string()
        })
    });
    if let Err(e) = stored {
        tracing::warn!("the credential for {origin} could not be stored: {e}");
    }
}
