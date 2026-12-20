use super::*;

fn env() -> Env {
    Env {
        setting: Some("/opt/custom/ffmpeg".into()),
        bundled_dir: Some("/app/ffmpeg".into()),
        path_var: Some(std::env::join_paths(["/a/bin", "/usr/bin"]).unwrap()),
        home: Some("/home/me".into()),
        local_app_data: Some(r"C:\Users\me\AppData\Local".into()),
        user_profile: Some(r"C:\Users\me".into()),
    }
}

fn dirs(env: &Env, os: Os) -> Vec<(Origin, String)> {
    candidate_dirs(env, os)
        .into_iter()
        .map(|(o, d)| (o, d.to_string_lossy().replace('\\', "/")))
        .collect()
}

#[test]
fn setting_then_bundled_then_path_then_known_dirs() {
    let found = dirs(&env(), Os::Linux);
    assert_eq!(
        found,
        vec![
            (Origin::Setting, "/opt/custom".into()),
            (Origin::Bundled, "/app/ffmpeg".into()),
            (Origin::Path, "/a/bin".into()),
            (Origin::Path, "/usr/bin".into()),
            // `/usr/bin` is already covered by PATH, so it is not repeated.
            (Origin::WellKnown, "/usr/local/bin".into()),
            (Origin::WellKnown, "/snap/bin".into()),
            (Origin::WellKnown, "/home/me/.local/bin".into()),
        ]
    );
}

#[test]
fn setting_may_be_a_directory() {
    let env = Env {
        setting: Some(" /opt/custom ".into()),
        ..Env::default()
    };
    assert_eq!(
        dirs(&env, Os::Mac)[0],
        (Origin::Setting, "/opt/custom".into())
    );
}

#[test]
fn well_known_dirs_per_os() {
    let env = Env::default();
    let mac = dirs(&env, Os::Mac);
    assert_eq!(mac[0].1, "/opt/homebrew/bin");
    assert_eq!(mac.len(), 3);
    let full = Env {
        local_app_data: Some(r"C:\L".into()),
        user_profile: Some(r"C:\U".into()),
        ..Env::default()
    };
    let win = dirs(&full, Os::Windows);
    assert_eq!(win.len(), 4);
    assert!(win[0].1.ends_with("Microsoft/WinGet/Links"));
    assert!(win[1].1.ends_with("scoop/shims"));
}

#[test]
fn decoder_listing() {
    let listing = " V....D h264                 H.264 / AVC\n V....D hevc                 H.265\n V....D libdav1d             AV1\n A....D aac                  AAC\n";
    assert_eq!(
        parse_decoders(listing),
        Decoders {
            h264: true,
            hevc: true,
            vp9: false,
            av1: true
        }
    );
}
