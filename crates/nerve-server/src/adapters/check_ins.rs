//! When agents are asked to check on background work, from the user's settings.

use std::time::Duration;

use nerve_config::home::HomeSettings;
use nerve_core::ports::{CheckInSettingsSource, CheckInTimes};

pub struct CheckIns(pub HomeSettings);

impl CheckInSettingsSource for CheckIns {
    fn check_in_times(&self) -> Option<CheckInTimes> {
        let settings = match self.0.current().settings() {
            Ok(settings) => settings.check_ins?,
            Err(error) => {
                tracing::warn!(%error, "cannot read the check-in settings");
                return None;
            }
        };
        let minutes = |count: u64| Duration::from_secs(count * 60);
        settings.enabled.then(|| CheckInTimes {
            command: minutes(settings.command_minutes),
            subagent_silent: minutes(settings.subagent_silent_minutes),
            subagent_run: minutes(settings.subagent_run_minutes),
        })
    }
}

#[cfg(test)]
#[path = "tests/check_ins.rs"]
mod tests;
