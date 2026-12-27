//! The desktop draws these files itself or hands them to another app
//! (`capabilities().local_files`), so nothing is shown by a browser.

pub fn present(_name: &str, _content_type: &str, _bytes: &[u8]) -> Result<(), String> {
    Err("Only a browser can show this.".into())
}

pub fn present_link(_name: &str, _url: &str) -> Result<(), String> {
    Err("Only a browser can show this.".into())
}
