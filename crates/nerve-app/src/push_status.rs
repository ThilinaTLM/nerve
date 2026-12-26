//! What the phone's "Notifications on this phone" row shows and offers.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushStatus {
    Unsupported,
    NeedsInstall,
    Blocked,
    Off,
    On,
}

/// What the browser and the daemon say about this device.
#[derive(Clone, Copy, Debug, Default)]
pub struct PushEnvironment {
    /// Service workers, the Push API and notifications are all there.
    pub apis: bool,
    /// iOS only delivers Web Push to apps added to the Home Screen.
    pub ios: bool,
    pub standalone: bool,
    /// The browser's answer so far was no.
    pub denied: bool,
    pub granted: bool,
    /// The daemon has a subscription for this device.
    pub subscribed: bool,
}

pub fn derive(env: PushEnvironment) -> PushStatus {
    if env.ios && !env.standalone {
        PushStatus::NeedsInstall
    } else if !env.apis {
        PushStatus::Unsupported
    } else if env.denied {
        PushStatus::Blocked
    } else if env.subscribed && env.granted {
        PushStatus::On
    } else {
        PushStatus::Off
    }
}

impl PushStatus {
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))] // Shown by the browser only.
    pub fn label(self) -> &'static str {
        match self {
            Self::Unsupported => "Not supported on this browser",
            Self::NeedsInstall => "Add Nerve to your Home Screen first",
            Self::Blocked => "Blocked in browser settings",
            Self::Off => "Off",
            Self::On => "On",
        }
    }
}

#[cfg(test)]
#[path = "tests/push_status.rs"]
mod tests;
