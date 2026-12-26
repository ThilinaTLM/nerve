# Background jobs

A **background job** is a named piece of daemon work that runs periodically, not started by a request or a conversation. The only job is the [account credential refresh](#account-credential-refresh).

Code: [`jobs/`](../../crates/nerve-workspace/src/jobs/mod.rs), registered in [`rpc/jobs.rs`](../../crates/nerve-server/src/rpc/jobs.rs); the Jobs page of [settings](../ui/settings.md) lists them.

## Rules

- A job is a **sweep**: each run looks at its domain's state and does what is due.
- No scheduler state is stored. State is rebuilt on start.
- Jobs run only while a daemon runs.
- Only the user's app can list or run jobs; no agent tool or extension can.
- A job's summary and error must hold no secrets.

## Timing and limits

- A ticker checks the wall clock every 30 seconds, so a job that came due during sleep runs once on wake.
- Jobs start once storage and migrations are ready, and each runs on the first tick.
- Jobs run one at a time, each with a time limit.
- A failed run is retried with a delay that doubles up to the job's interval.
- At shutdown running jobs are cancelled and awaited briefly.

Settings shows each job's status (`idle`, `running`, `failing`), last and next run and a **Run now** action. Routine runs stay out of the bell; a job that fails three times in a row shows a notice there until it succeeds.

## Account credential refresh

Every 5 minutes it asks the vault to refresh accounts that are `ready`, expire within 10 minutes and were used in the last 30 days ([accounts](extension-platform.md#credential-vault), [`refresh.rs`](../../crates/nerve-pi/src/accounts/refresh.rs)). An unreachable service changes nothing and is retried. An account that now needs the user gets a bell notice linking to the Accounts page.
