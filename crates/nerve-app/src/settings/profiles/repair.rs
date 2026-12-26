//! The state of one repair (the web's `ConfigurationRepair`): a preview
//! authorises exactly one apply, and a failed apply keeps that confirmation so
//! it can be reconciled. Nothing is written without it.

use serde_json::Value;

#[derive(Default)]
pub struct Repair {
    pub busy: bool,
    pub preview: Option<Value>,
    pub result: Option<Value>,
    pub error: Option<String>,
    /// The apply request the preview on screen authorises.
    confirmation: Option<Value>,
    generation: u64,
    applying: bool,
}

impl Repair {
    /// Forgets the preview, unless an apply is under way.
    pub fn dismiss(&mut self) {
        if self.applying {
            return;
        }
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }

    /// The preview to ask for; answer it with [`Self::previewed`].
    pub fn start_preview(&mut self) -> Option<u64> {
        if self.busy {
            return None;
        }
        self.dismiss();
        self.busy = true;
        Some(self.generation)
    }

    pub fn previewed(&mut self, generation: u64, result: Result<Value, String>) {
        if generation != self.generation {
            return;
        }
        self.busy = false;
        match result {
            Ok(result) if result["status"] == "ready" => {
                let preview = result["preview"].clone();
                let mut confirmation = preview.clone();
                if let Some(map) = confirmation.as_object_mut() {
                    map.remove("changedPaths");
                    map.remove("resolution");
                }
                self.confirmation = Some(confirmation);
                self.preview = Some(preview);
            }
            Ok(result) => {
                self.error = Some(format!(
                    "Repair preview {}. Review the source and replacement.",
                    result["status"].as_str().unwrap_or("refused")
                ));
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// The request to apply; answer it with [`Self::applied`].
    pub fn start_apply(&mut self) -> Option<Value> {
        if self.busy || self.result.is_some() {
            return None;
        }
        let request = self.confirmation.clone()?;
        self.busy = true;
        self.applying = true;
        self.error = None;
        Some(request)
    }

    /// Whether the repair was saved.
    pub fn applied(&mut self, result: Result<Value, String>) -> bool {
        self.busy = false;
        self.applying = false;
        match result {
            Ok(result) if result["status"] == "saved" => {
                self.result = Some(result);
                return true;
            }
            Ok(result) => {
                self.confirmation = None;
                self.preview = None;
                self.error = Some(format!(
                    "Repair {}. Preview again before confirming.",
                    result["status"].as_str().unwrap_or("refused")
                ));
            }
            Err(e) => {
                self.error = Some(format!(
                    "{e}. Retry this confirmation to reconcile a committed receipt, or preview \
                     again."
                ));
            }
        }
        false
    }

    pub fn can_apply(&self) -> bool {
        !self.busy && self.confirmation.is_some()
    }
}

#[cfg(test)]
#[path = "tests/repair.rs"]
mod tests;
