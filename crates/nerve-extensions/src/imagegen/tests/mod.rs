use super::*;

#[test]
fn sizes_the_backend_takes() {
    for size in ["auto", " 1536x1024 ", "3840x1280", "1024x640"] {
        assert!(openai_codex::size(size).is_ok(), "{size}");
    }
    // Not a multiple of 16, too long, too wide, too few and too many pixels, not a size.
    for size in [
        "1000x1000",
        "3856x1600",
        "3840x1264",
        "512x512",
        "3840x3840",
        "big",
    ] {
        assert!(openai_codex::size(size).is_err(), "{size}");
    }
}
