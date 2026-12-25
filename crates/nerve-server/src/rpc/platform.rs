//! Operations of the server itself: presence for Web Push and the release hint.

use std::path::Path;
use std::sync::Arc;

use nerve_contracts::ApiError;
use nerve_contracts::operations::*;
use nerve_tools::catalog::Catalog;
use nerve_protocol::ports::{OperationRegistry, Register, RegisterError};

use crate::diagnostics::layer::LogSink;
use crate::diagnostics::log_store;
use crate::status::LatestReleases;
use crate::ws::hub::Hub;

pub fn register(
    registry: &mut dyn OperationRegistry,
    hub: &Arc<Hub>,
    releases: Arc<LatestReleases>,
) -> Result<(), RegisterError> {
    let hub = hub.clone();
    registry.handle::<AccessPresenceReport, _, _>(move |ctx, params| {
        let hub = hub.clone();
        async move {
            let owner = ctx
                .monitor_owner
                .ok_or_else(|| ApiError::internal("Presence reports require a live session"))?;
            hub.report_presence(&owner, params);
            Ok(nerve_contracts::AccessPresenceReportResult {
                ok: Default::default(),
            })
        }
    })?;
    registry.handle::<StatusLatestReleaseGet, _, _>(move |_, _| {
        let releases = releases.clone();
        async move {
            releases
                .latest()
                .await
                .map_err(|error| ApiError::internal(error.to_string()))
        }
    })
}

/// `applicationLog.prune`, which works with the log off too: its files stay.
pub fn register_logs(
    registry: &mut dyn OperationRegistry,
    home: &Path,
    logs: Option<LogSink>,
) -> Result<(), RegisterError> {
    let directory = home.join("logs");
    registry.handle::<ApplicationLogPrune, _, _>(move |_, request| {
        let (directory, logs) = (directory.clone(), logs.clone());
        async move {
            // Through the writer while there is one, so that no append is lost.
            let pruned = match logs.as_ref().and_then(|sink| sink.get()) {
                Some(store) => store.prune(request).await,
                None => log_store::prune(&directory, &request).await,
            };
            pruned.map_err(|error| ApiError::internal(error.to_string()))
        }
    })
}

/// `tool.list`: every tool this server knows, whatever a conversation offers.
pub fn register_tools(
    registry: &mut dyn OperationRegistry,
    catalog: Arc<Catalog>,
) -> Result<(), RegisterError> {
    registry.handle::<ToolList, _, _>(move |_, _| {
        let catalog = catalog.clone();
        async move {
            Ok(nerve_contracts::ToolListResult {
                tools: catalog.descriptors(),
            })
        }
    })
}
