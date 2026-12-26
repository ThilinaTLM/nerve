//! Admission and lanes. Every operation on one repository, across its worktrees,
//! runs in order in the lane of its common git directory; a global limit bounds
//! network work. Git's own lock files are never touched: a held `index.lock`
//! surfaces as Git's error.
//!
//! Identity resolution (filesystem work that cannot be cancelled) has its own
//! admission: requests and resolvers are bounded, and waiters of one path share a
//! lookup. A cancelled caller returns at once; the lookup keeps its slot.

mod identity;
mod queue;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use nerve_files::path_key::path_key;
use tokio::sync::{Semaphore, oneshot};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

pub use identity::{GitIdentity, canonical_git_identity};
use queue::{Grant, LaneGuard, Queue};

use crate::cli::{CommandOptions, GitError, GitProgress};

pub const NETWORK_LIMIT: usize = 4;
pub const QUEUE_LIMIT: usize = 256;
const ADMISSION_LIMIT: usize = 256;
const RESOLVER_LIMIT: usize = 16;
/// Alias re-entry inside a lane may need I/O but must not compete for the outer
/// permits.
const NESTED_LIMIT: usize = 16;

pub type ProgressSink = Arc<dyn Fn(GitProgress) + Send + Sync>;

#[derive(Debug)]
struct Held {
    key: String,
    path_key: String,
}

/// What a workflow carries to its commands: the lane it holds, its cancel token,
/// deadline, activity and progress sink. Passed explicitly.
#[derive(Clone, Default)]
pub struct GitCtx {
    held: Option<Arc<Held>>,
    network_permit: bool,
    pub cancel: CancellationToken,
    pub deadline: Option<Instant>,
    pub activity_id: Option<String>,
    pub progress: Option<ProgressSink>,
}

impl GitCtx {
    pub fn new(cancel: CancellationToken) -> Self {
        Self {
            cancel,
            ..Self::default()
        }
    }

    pub fn holds_lane(&self) -> bool {
        self.held.is_some()
    }

    /// Fails unless the lane held by a composed read is still that of `common_dir`.
    pub fn assert_read_lane(&self, common_dir: &Path) -> Result<(), GitError> {
        let key = lane_key(common_dir)?;
        if self.held.as_ref().is_some_and(|held| held.key == key) {
            return Ok(());
        }
        Err(GitError::Other(
            "Git repository identity changed during a composed read".to_string(),
        ))
    }

    /// Outside every lane, for work shared by several callers.
    pub fn detached() -> Self {
        Self::default()
    }

    /// The command options of this workflow.
    pub fn command_options(&self, network: bool) -> CommandOptions {
        CommandOptions {
            network,
            deadline: self.deadline,
            ..CommandOptions::default()
        }
    }
}

/// Held until dropped.
pub struct NetworkPermit<'a> {
    _lane: LaneGuard,
    _admitted: Admitted<'a>,
}

enum Request {
    /// Enters the lane queue with the key.
    Lane { network: bool, grant: Grant },
    /// A re-entrant caller that only needs the key.
    Nested(oneshot::Sender<Result<String, GitError>>),
}

impl Request {
    fn is_abandoned(&self) -> bool {
        match self {
            Self::Lane { grant, .. } => grant.is_closed(),
            Self::Nested(sender) => sender.is_closed(),
        }
    }
}

struct Admission {
    limit: usize,
    requests: AtomicUsize,
    resolvers: Arc<Semaphore>,
    groups: Mutex<HashMap<String, Vec<Request>>>,
}

/// Counts one admitted request until its work ends.
struct Admitted<'a>(&'a AtomicUsize);

impl Drop for Admitted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Admission {
    fn new(limit: usize, resolvers: usize) -> Arc<Self> {
        Arc::new(Self {
            limit,
            requests: AtomicUsize::new(0),
            resolvers: Arc::new(Semaphore::new(resolvers)),
            groups: Mutex::new(HashMap::new()),
        })
    }

    fn admit(&self) -> Result<Admitted<'_>, GitError> {
        let previous = self.requests.fetch_add(1, Ordering::AcqRel);
        let admitted = Admitted(&self.requests);
        if previous >= self.limit {
            return Err(GitError::AdmissionFull);
        }
        Ok(admitted)
    }
}

type Lookup = Box<dyn FnOnce() -> Result<PathBuf, String> + Send>;

#[derive(Clone)]
pub struct GitLanes {
    queue: Arc<Queue>,
    admission: Arc<Admission>,
    nested: Arc<Admission>,
    network_ids: Arc<AtomicU64>,
}

impl Default for GitLanes {
    fn default() -> Self {
        Self::with_limits(NETWORK_LIMIT, QUEUE_LIMIT)
    }
}

impl GitLanes {
    pub fn with_limits(network_limit: usize, queue_limit: usize) -> Self {
        Self {
            queue: Arc::new(Queue::new(network_limit.max(1), queue_limit.max(1))),
            admission: Admission::new(ADMISSION_LIMIT, RESOLVER_LIMIT),
            nested: Admission::new(NESTED_LIMIT, NESTED_LIMIT),
            network_ids: Arc::new(AtomicU64::new(0)),
        }
    }

    /// The lanes of this process: one set, or serialization would not hold.
    pub fn process() -> Self {
        static LANES: LazyLock<GitLanes> = LazyLock::new(GitLanes::default);
        LANES.clone()
    }

    /// Waits for a grant, or leaves the queue when cancelled.
    async fn granted(
        &self,
        receiver: oneshot::Receiver<Result<LaneGuard, GitError>>,
        cancel: &CancellationToken,
    ) -> Result<LaneGuard, GitError> {
        let mut receiver = receiver;
        let granted = tokio::select! {
            biased;
            () = cancel.cancelled() => None,
            granted = &mut receiver => Some(granted),
        };
        match granted {
            Some(granted) => {
                granted.map_err(|_| GitError::Other("Git lane was lost".to_string()))?
            }
            None => {
                drop(receiver);
                self.queue.drain();
                Err(GitError::Cancelled)
            }
        }
    }

    /// Resolves the lane key of `identity_key` (sharing the lookup with waiters
    /// for the same path) and hands each waiter to the queue in submission order.
    fn submit(
        &self,
        admission: &Arc<Admission>,
        identity_key: String,
        lookup: Lookup,
        request: Request,
    ) {
        {
            let mut groups = lock(&admission.groups);
            if let Some(group) = groups.get_mut(&identity_key) {
                group.push(request);
                return;
            }
            groups.insert(identity_key.clone(), vec![request]);
        }
        let admission = Arc::clone(admission);
        let queue = Arc::clone(&self.queue);
        tokio::spawn(async move {
            let permit = Arc::clone(&admission.resolvers).acquire_owned().await;
            let abandoned = lock(&admission.groups)
                .get(&identity_key)
                .is_none_or(|group| group.iter().all(Request::is_abandoned));
            let key = if abandoned {
                Err("abandoned".to_string())
            } else {
                tokio::task::spawn_blocking(move || {
                    // The slot is held until the OS call returns.
                    let _permit = permit;
                    lookup()
                        .and_then(|identity| lane_key(&identity).map_err(|error| error.to_string()))
                })
                .await
                .unwrap_or_else(|error| Err(error.to_string()))
            };
            // Held while dispatching, so a later lookup of this path cannot
            // overtake these waiters.
            let mut groups = lock(&admission.groups);
            for request in groups.remove(&identity_key).unwrap_or_default() {
                if request.is_abandoned() {
                    continue;
                }
                let found = key.clone().map_err(GitError::Other);
                match (request, found) {
                    (Request::Lane { network, grant }, Ok(key)) => queue.push(key, network, grant),
                    (Request::Lane { grant, .. }, Err(error)) => {
                        let _ = grant.send(Err(error));
                    }
                    (Request::Nested(sender), found) => {
                        let _ = sender.send(found);
                    }
                }
            }
        });
    }

    async fn run_in_lane<T, E, F>(
        &self,
        ctx: &GitCtx,
        path: PathBuf,
        identity_key: String,
        lookup: Lookup,
        network: bool,
        run: F,
    ) -> Result<T, E>
    where
        E: From<GitError>,
        F: AsyncFnOnce(GitCtx) -> Result<T, E>,
    {
        let path_key = lane_key(&path)?;
        if ctx.cancel.is_cancelled() {
            return Err(GitError::Cancelled.into());
        }
        if let Some(held) = &ctx.held {
            // A workflow already owns admission; it never waits on its own permit.
            let mut _nested = None;
            if held.path_key != path_key {
                _nested = Some(self.nested.admit()?);
                let (sender, receiver) = oneshot::channel();
                self.submit(&self.nested, identity_key, lookup, Request::Nested(sender));
                let found = tokio::select! {
                    biased;
                    () = ctx.cancel.cancelled() => return Err(GitError::Cancelled.into()),
                    found = receiver => found
                        .map_err(|_| GitError::Other("Git identity lookup failed".to_string()))??,
                };
                if found != held.key {
                    return Err(GitError::Other(
                        "Nested Git workflows must use the same repository".to_string(),
                    )
                    .into());
                }
            }
            return if network {
                self.with_network_permit(ctx, run).await
            } else {
                run(ctx.clone()).await
            };
        }
        let _admitted = self.admission.admit()?;
        let reserve_network = network && !ctx.network_permit;
        let (grant, receiver) = oneshot::channel();
        self.submit(
            &self.admission,
            identity_key,
            lookup,
            Request::Lane {
                network: reserve_network,
                grant,
            },
        );
        let guard = self.granted(receiver, &ctx.cancel).await?;
        let mut inner = ctx.clone();
        inner.held = Some(Arc::new(Held {
            key: guard.key().to_string(),
            path_key,
        }));
        inner.network_permit |= reserve_network;
        let result = run(inner).await;
        drop(guard);
        result
    }

    /// Runs `run` in the lane of the repository that contains `cwd`.
    pub async fn in_lane<T, E, F>(
        &self,
        ctx: &GitCtx,
        cwd: &Path,
        network: bool,
        run: F,
    ) -> Result<T, E>
    where
        E: From<GitError>,
        F: AsyncFnOnce(GitCtx) -> Result<T, E>,
    {
        let path = absolute(cwd)?;
        let identity_key = lane_key(&path)?;
        let target = path.clone();
        let lookup =
            Box::new(move || canonical_git_identity(&target).map(|identity| identity.common_dir));
        self.run_in_lane(ctx, path, identity_key, lookup, network, run)
            .await
    }

    /// For `clone` and `init`: the parent must exist. The reservation is the lane
    /// ordinary reads use once `.git` exists.
    pub async fn in_creation_lane<T, E, F>(
        &self,
        ctx: &GitCtx,
        destination: &Path,
        network: bool,
        run: F,
    ) -> Result<T, E>
    where
        E: From<GitError>,
        F: AsyncFnOnce(GitCtx) -> Result<T, E>,
    {
        let target = absolute(destination)?;
        let identity_key = format!("create:{}", lane_key(&target)?);
        let reserved = target.clone();
        let lookup = Box::new(move || {
            let (Some(parent), Some(name)) = (reserved.parent(), reserved.file_name()) else {
                return Err("Repository destination has no parent".to_string());
            };
            nerve_compat::path::realpath(parent)
                .map(|parent| parent.join(name).join(".git"))
                .map_err(|error| error.to_string())
        });
        self.run_in_lane(ctx, target, identity_key, lookup, network, run)
            .await
    }

    /// The lane of an already discovered common directory, without a lookup.
    pub async fn in_read_lane<T, E, F>(
        &self,
        ctx: &GitCtx,
        common_dir: &Path,
        run: F,
    ) -> Result<T, E>
    where
        E: From<GitError>,
        F: AsyncFnOnce(GitCtx) -> Result<T, E>,
    {
        let key = lane_key(common_dir)?;
        if let Some(held) = &ctx.held {
            if held.key != key {
                return Err(GitError::Other(
                    "Nested Git reads must use the same repository".to_string(),
                )
                .into());
            }
            return run(ctx.clone()).await;
        }
        let _admitted = self.admission.admit()?;
        let (grant, receiver) = oneshot::channel();
        self.queue.push(key.clone(), false, grant);
        let guard = self.granted(receiver, &ctx.cancel).await?;
        let mut inner = ctx.clone();
        inner.held = Some(Arc::new(Held {
            path_key: key.clone(),
            key,
        }));
        let result = run(inner).await;
        drop(guard);
        result
    }

    /// The global network limit, taken once per workflow. GitHub requests use it
    /// too.
    pub async fn with_network_permit<T, E, F>(&self, ctx: &GitCtx, run: F) -> Result<T, E>
    where
        E: From<GitError>,
        F: AsyncFnOnce(GitCtx) -> Result<T, E>,
    {
        if ctx.network_permit {
            return run(ctx.clone()).await;
        }
        let permit = self.network_permit(&ctx.cancel).await?;
        let mut inner = ctx.clone();
        inner.network_permit = true;
        let result = run(inner).await;
        drop(permit);
        result
    }

    /// One permit of the network limit as a value, for work that holds no lane.
    pub async fn network_permit(
        &self,
        cancel: &CancellationToken,
    ) -> Result<NetworkPermit<'_>, GitError> {
        let admitted = self.admission.admit()?;
        let (grant, receiver) = oneshot::channel();
        let id = self.network_ids.fetch_add(1, Ordering::Relaxed);
        self.queue.push(format!("git-network:{id}"), true, grant);
        let lane = self.granted(receiver, cancel).await?;
        Ok(NetworkPermit {
            _lane: lane,
            _admitted: admitted,
        })
    }

    /// Whether a network operation runs or waits in the repository's lane.
    pub async fn has_network_work(&self, cwd: &Path) -> Result<bool, GitError> {
        let path = absolute(cwd)?;
        let identity = tokio::task::spawn_blocking(move || canonical_git_identity(&path))
            .await
            .map_err(|error| GitError::Other(error.to_string()))?
            .map_err(GitError::Other)?;
        let key = lane_key(&identity.common_dir)?;
        Ok(self.queue.has_network_work(&key))
    }
}

fn lane_key(path: &Path) -> Result<String, GitError> {
    path_key(&path.to_string_lossy()).map_err(|error| GitError::Other(error.to_string()))
}

fn absolute(path: &Path) -> Result<PathBuf, GitError> {
    let current = std::env::current_dir().map_err(|error| GitError::Other(error.to_string()))?;
    Ok(identity::resolve(&current, path))
}

#[cfg(test)]
#[path = "tests/lanes.rs"]
mod tests;
