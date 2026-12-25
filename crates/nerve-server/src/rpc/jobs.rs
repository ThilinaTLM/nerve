//! The periodic jobs of the server and their operations.

use std::sync::Arc;

use nerve_contracts::ApiError;
use nerve_contracts::operations::{BackgroundJobsList, BackgroundJobsRunNow};
use nerve_pi::accounts::refresh;
use nerve_pi::operations::Operations;
use nerve_protocol::ports::{OperationRegistry, Register, RegisterError};
use nerve_workspace::activity::Activities;
use nerve_workspace::jobs::{BackgroundJobs, JobBell, JobDefinition};
use nerve_workspace::ports::Notices;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::effects::Effects;

fn shaped<T: DeserializeOwned>(value: Value) -> Result<T, ApiError> {
    serde_json::from_value(value).map_err(|error| ApiError::internal(error.to_string()))
}

/// Keeps OAuth accounts signed in.
fn credential_refresh(accounts: Arc<Operations>, bell: JobBell) -> JobDefinition {
    JobDefinition {
        id: refresh::JOB_ID.to_owned(),
        label: refresh::JOB_LABEL.to_owned(),
        description: refresh::JOB_DESCRIPTION.to_owned(),
        interval: refresh::JOB_INTERVAL,
        timeout: refresh::JOB_TIMEOUT,
        run: Arc::new(move |cancel| {
            let (operations, bell) = (accounts.clone(), bell.clone());
            Box::pin(async move {
                let client = operations.notices.as_ref();
                refresh::run(&operations.accounts, &bell, client, cancel)
                    .await
                    .map_err(|error| error.to_string())
            })
        }),
    }
}

/// Registers the jobs and their operations, then starts the ticking.
pub fn start(
    registry: &mut dyn OperationRegistry,
    notices: Arc<dyn Notices>,
    activities: &Activities,
    accounts: &Arc<Operations>,
    effects: &Effects,
) -> Result<BackgroundJobs, RegisterError> {
    let bell = JobBell::new(activities.clone());
    let jobs = BackgroundJobs::new(notices, bell.clone(), None);
    effects.clear_job_notices(accounts.clone(), bell.clone());
    // Cannot fail: the jobs are new and their ids differ.
    if let Err(error) = jobs.register(credential_refresh(accounts.clone(), bell)) {
        tracing::error!(%error, "a background job was not registered");
    }
    let held = jobs.clone();
    registry.handle::<BackgroundJobsList, _, _>(move |_, _| {
        let jobs = held.clone();
        async move { shaped(json!({ "jobs": jobs.list() })) }
    })?;
    let held = jobs.clone();
    registry.handle::<BackgroundJobsRunNow, _, _>(move |_, params| {
        let jobs = held.clone();
        async move {
            let job = jobs.run_now(&params.job_id);
            let job = job
                .map_err(|error| ApiError::new(error.status, error.code, error.message))?;
            shaped(json!({ "job": job }))
        }
    })?;
    jobs.start();
    Ok(jobs)
}
