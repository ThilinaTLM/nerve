//! The page's own `localStorage`, under one key.

const KEY: &str = "nerve.gpui";

pub struct Store;

fn storage() -> Result<web_sys::Storage, String> {
    web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .ok_or_else(|| "the browser blocks it for this page".to_string())
}

impl Store {
    pub fn read(&self) -> Option<Vec<u8>> {
        let text = storage().ok()?.get_item(KEY).ok()??;
        Some(text.into_bytes())
    }

    pub fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
        storage()?
            .set_item(KEY, text)
            .map_err(|_| "the browser's storage is full".to_string())
    }
}
