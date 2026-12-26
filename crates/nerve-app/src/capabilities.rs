//! What this build of the client can do. Views ask before they show a control;
//! the code behind an absent one is a stand-in from `unavailable/`. What a
//! browser does its own way is in `browser/`.

pub struct Capabilities {
    /// Opening files and folders of this machine.
    pub local_files: bool,
    /// Playing audio and video files.
    pub media: bool,
    pub pdf: bool,
    pub read_aloud: bool,
}

pub const fn capabilities() -> Capabilities {
    let desktop = cfg!(not(target_family = "wasm"));
    Capabilities {
        local_files: desktop,
        media: desktop,
        pdf: desktop,
        read_aloud: true,
    }
}
