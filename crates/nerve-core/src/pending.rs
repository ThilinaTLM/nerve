//! Parts of the engine that their own packages still bring.

use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::event::Event;
use crate::live::Cancel;
use crate::ports::{BackgroundProcess, ModelRequest};
use crate::unit::Unit;
use nerve_contracts::{
    CacheWarmingMode, CompactionOperation, CompactionOperationReason, ModelSelection,
};
use serde_json::Value;
use std::sync::Arc;

impl Unit<'_> {
    pub(crate) fn execution_finished(
        &mut self,
        _conversation_id: &str,
        _execution_id: &str,
        _transition: &str,
    ) -> Result<()> {
        Ok(())
    }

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

    pub(crate) async fn has_recoverable_commands(&self, _conversation_id: &str) -> Result<bool> {
        Ok(false)
    }

    pub(crate) async fn recover_commands(&self, _conversation_id: &str) -> Result<()> {
        Ok(())
    }

    pub(crate) async fn run_compaction(
        &self,
        _conversation_id: &str,
        _cancel: &Cancel,
        _reason: CompactionOperationReason,
        _execution_id: Option<String>,
        _operation: Option<CompactionOperation>,
    ) -> Result<ModelSelection> {
        Err(Error::internal("Compaction is not ported yet"))
    }

    pub(crate) async fn adopt_command(
        &self,
        _conversation_id: &str,
        _tool_call_id: &str,
        _command: String,
        _cwd: String,
        _process: Arc<dyn BackgroundProcess>,
    ) -> Result<String> {
        Err(Error::internal("Background commands are not ported yet"))
    }

    pub(crate) async fn cancel_commands(&self, _conversation_ids: &[String]) -> Result<()> {
        Ok(())
    }

    pub(crate) async fn cancel_all_commands(&self) -> Result<()> {
        Ok(())
    }
}
