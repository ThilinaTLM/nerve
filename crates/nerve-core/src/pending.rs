//! Parts of the engine that their own packages still bring.

use crate::engine::Engine;
use crate::event::Event;
use crate::ports::ModelRequest;
use crate::unit::Unit;
use nerve_contracts::{CacheWarmingMode, ModelSelection};
use serde_json::Value;

impl Unit<'_> {
    pub(crate) fn extract_references(&mut self, _event: &Event) {}

    pub(crate) fn auto_title(&mut self, _conversation_id: &str) {}

    pub(crate) fn cancel_warming(&mut self, _conversation_id: &str) {}
}

impl Engine {
    pub(crate) fn cancel_warming(&self, _conversation_id: &str) {}

    pub(crate) fn record_warming(
        &self,
        _conversation_id: &str,
        _mode: CacheWarmingMode,
        _model: &ModelSelection,
        _request: &ModelRequest,
        _message: &Value,
    ) {
    }

    pub(crate) fn forget_title(&self, _conversation_id: &str) {}
}
