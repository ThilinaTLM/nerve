//! The session actor. It owns all session state and takes everything from one
//! place, so what it sends keeps the order things happened in.
//!
//! Reads run beside each other. Anything else runs one at a time in arrival
//! order and holds later messages back, while events, notices and heartbeats go
//! on. A handler is never cancelled: a lost client only loses its reply.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use futures::stream::{FuturesUnordered, Stream, StreamExt};
use futures::{FutureExt, future::BoxFuture};
use nerve_contracts::{
    Delivery, ErrorData, EventBatchData, EventBatchReason, EventEnvelope, EventNotifyData,
    GoodbyeData, GoodbyeDataReason, HeartbeatData, HelloData, NerveErrorCode, NerveMessage,
    NotifyEvent, PeerDescriptor, PeerRole, ReadyData, RequestData, ResponseData,
    ResponseDataMethod, StreamSubscriptionMode, SubscribedStreamState, SubscriptionSetData,
    SubscriptionUpdatedData, WelcomeData, WelcomeDataEncoding, WelcomeDataHeartbeat, event_spec,
    subscription_stream_for_notice,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, Interval, MissedTickBehavior};

use super::writer::Queued;
use super::{Command, Outbound, SessionConfig, Shared};
use crate::codec;
use crate::delivery::{LiveBuffer, MAX_BUFFERED_BYTES, MAX_BUFFERED_EVENTS, NoticeBuffer, chunk};
use crate::dispatch::{Caller, Channel};
use crate::envelope;
use crate::ids::{dashed_id, iso_now};
use crate::ports::Ctx;
use crate::{RESYNC_REQUIRED_CLOSE_REASON, STREAM_SUBSCRIPTION_CAPABILITY};

/// Frames waiting behind a running mutation.
const MAX_QUEUED_FRAMES: usize = 1000;
/// Frames small enough to be checked for a heartbeat ahead of the queue.
const HEARTBEAT_SNIFF_BYTES: usize = 4096;
/// How long queued frames may take to leave after the session ended.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    AwaitingHello,
    AwaitingReady,
    Ready,
    /// Nothing more is handled or sent; the socket may still be open.
    Dead,
}

/// What the reply of a request needs.
struct Request {
    id: String,
    source: PeerDescriptor,
    method: &'static str,
}

type Outcome = (Request, Result<Value, ErrorData>);

struct Session {
    config: SessionConfig,
    shared: Arc<Shared>,
    writer: mpsc::UnboundedSender<Queued>,
    state: State,
    /// The socket was told to close: the session is over.
    closed_socket: bool,
    session_id: Option<String>,
    client: Option<PeerDescriptor>,
    negotiated_target: Option<PeerDescriptor>,
    capabilities: Arc<[String]>,
    last_received: Instant,
    pending: VecDeque<String>,
    mutation: Option<BoxFuture<'static, Outcome>>,
    reads: FuturesUnordered<BoxFuture<'static, Outcome>>,
    /// Per subscribed stream, the sequence up to which replay covers it.
    covered: HashMap<String, u64>,
    live: LiveBuffer,
    notices: NoticeBuffer,
}

pub async fn run<I>(
    mut inbound: I,
    mut commands: mpsc::UnboundedReceiver<Command>,
    writer: mpsc::UnboundedSender<Queued>,
    mut writer_task: JoinHandle<()>,
    config: SessionConfig,
    shared: Arc<Shared>,
) where
    I: Stream<Item = String> + Send + Unpin + 'static,
{
    let interval = config.heartbeat.interval;
    let timeout = config.heartbeat.timeout;
    let mut heartbeat = ticker(interval);
    let mut watchdog = ticker(interval.min(timeout));
    let handshake = tokio::time::sleep(timeout);
    tokio::pin!(handshake);
    let mut handshake_over = false;

    let mut session = Session {
        config,
        shared: shared.clone(),
        writer,
        state: State::AwaitingHello,
        closed_socket: false,
        session_id: None,
        client: None,
        negotiated_target: None,
        capabilities: Arc::from([]),
        last_received: Instant::now(),
        pending: VecDeque::new(),
        mutation: None,
        reads: FuturesUnordered::new(),
        covered: HashMap::new(),
        live: LiveBuffer::default(),
        notices: NoticeBuffer::default(),
    };
    let mut commands_open = true;

    while !session.closed_socket {
        tokio::select! {
            biased;
            frame = inbound.next() => match frame {
                Some(frame) => session.receive(frame).await,
                None => break,
            },
            command = commands.recv(), if commands_open => match command {
                Some(command) => {
                    session.command(command);
                    session.drain(&mut commands);
                    session.flush();
                }
                // Every sender is gone; the socket still decides the end.
                None => commands_open = false,
            },
            outcome = running(&mut session.mutation) => {
                session.mutation = None;
                session.reply_in_order(&mut commands, outcome);
            }
            Some(outcome) = session.reads.next(), if !session.reads.is_empty() => {
                session.reply_in_order(&mut commands, outcome);
            }
            _ = heartbeat.tick() => session.beat(),
            _ = watchdog.tick() => {
                if session.state == State::Ready && session.last_received.elapsed() > timeout {
                    session.goodbye(GoodbyeDataReason::IdleTimeout, "Protocol heartbeat timed out");
                    session.end();
                }
            }
            () = &mut handshake, if !handshake_over => {
                handshake_over = true;
                if matches!(session.state, State::AwaitingHello | State::AwaitingReady) {
                    session.goodbye(GoodbyeDataReason::IdleTimeout, "Protocol handshake timed out");
                    session.end();
                }
            }
        }
        session.process_pending().await;
    }

    session.end();
    let on_closed = session.config.on_closed.take();
    // Dropping the session drops its writer handle and the replies it awaits;
    // the handler tasks run on.
    drop(session);
    if tokio::time::timeout(DRAIN_TIMEOUT, &mut writer_task)
        .await
        .is_err()
    {
        writer_task.abort();
    }
    if let Some(on_closed) = on_closed {
        on_closed();
    }
    shared.closed.cancel();
}

fn ticker(period: Duration) -> Interval {
    let mut ticker = tokio::time::interval_at(Instant::now() + period, period);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ticker
}

async fn running(mutation: &mut Option<BoxFuture<'static, Outcome>>) -> Outcome {
    match mutation {
        Some(call) => call.await,
        None => std::future::pending().await,
    }
}

impl Session {
    async fn receive(&mut self, frame: String) {
        if self.state == State::Dead {
            return;
        }
        // A heartbeat must not wait behind a long mutation.
        if frame.len() <= HEARTBEAT_SNIFF_BYTES
            && frame.contains("\"heartbeat\"")
            && self
                .decode(&frame)
                .is_ok_and(|message| message.kind == "heartbeat")
        {
            self.handle(&frame).await;
            return;
        }
        if self.pending.len() >= MAX_QUEUED_FRAMES {
            self.close(1013, "inbound_queue_overflow");
            return;
        }
        self.pending.push_back(frame);
        self.process_pending().await;
    }

    async fn process_pending(&mut self) {
        while self.mutation.is_none() && self.state != State::Dead {
            let Some(frame) = self.pending.pop_front() else {
                break;
            };
            self.handle(&frame).await;
        }
    }

    fn decode(&self, frame: &str) -> Result<NerveMessage, codec::DecodeError> {
        codec::decode(frame, self.config.limits.max_message_bytes as usize)
    }

    async fn handle(&mut self, frame: &str) {
        let message = match self.decode(frame) {
            Ok(message) => message,
            Err(error) => {
                tracing::warn!(
                    session_id = self.session_id.as_deref(),
                    "Protocol frame refused: {error}"
                );
                if self.config.channel == Channel::Workbench {
                    self.goodbye(GoodbyeDataReason::ProtocolError, "Invalid protocol frame");
                }
                self.close(1002, "protocol_error");
                return;
            }
        };
        if self.state == State::AwaitingHello {
            self.hello(message);
            return;
        }
        if !self.addressed(&message) {
            self.fail(
                NerveErrorCode::InvalidMessage,
                "Message source or target does not match the negotiated session peers",
            );
            return;
        }
        self.last_received = Instant::now();
        if self.state == State::AwaitingReady {
            // A heartbeat may overtake a queued `ready`.
            if message.kind == "heartbeat" {
                return;
            }
            let ready = ReadyData::deserialize(&message.data).ok();
            if message.kind != "ready" || ready.map(|data| data.session_id) != self.session_id {
                self.broken("Expected ready for the accepted session");
                return;
            }
            self.state = State::Ready;
            return;
        }
        if let Some(observer) = &self.config.on_message {
            observer(&message);
        }
        match message.kind.as_str() {
            "stream.subscription.set" => self.subscribe(&message).await,
            "goodbye" => {
                let other = GoodbyeData::deserialize(&message.data)
                    .ok()
                    .and_then(|data| data.session_id)
                    .is_some_and(|id| Some(&id) != self.session_id.as_ref());
                if other {
                    self.fail(
                        NerveErrorCode::InvalidMessage,
                        "Goodbye session id mismatch",
                    );
                } else {
                    self.end();
                }
            }
            "heartbeat" => {
                let id = HeartbeatData::deserialize(&message.data)
                    .ok()
                    .map(|data| data.session_id);
                if id != self.session_id {
                    self.fail(
                        NerveErrorCode::InvalidMessage,
                        "Heartbeat session id mismatch",
                    );
                }
            }
            "request" => self.request(message),
            _ => {}
        }
    }

    fn hello(&mut self, message: NerveMessage) {
        let hello = match HelloData::deserialize(&message.data) {
            Ok(hello) if message.kind == "hello" => hello,
            _ => {
                self.broken("hello must be the first client message");
                return;
            }
        };
        self.client = Some(message.source.clone());
        self.negotiated_target = Some(message.target.clone());
        if message.source.role != PeerRole::Ui {
            let text = format!("Peer role {} is not allowed", message.source.role);
            self.fail(NerveErrorCode::AuthForbidden, text);
            return;
        }
        let offered = &self.config.capabilities;
        let subscription = STREAM_SUBSCRIPTION_CAPABILITY.to_string();
        if !offered.contains(&subscription) || !hello.capabilities.contains(&subscription) {
            let text = format!("{STREAM_SUBSCRIPTION_CAPABILITY} is required");
            self.fail(NerveErrorCode::CapabilityRequired, text);
            return;
        }
        let unsupported: Vec<&str> = hello
            .required_capabilities
            .iter()
            .flatten()
            .filter(|capability| !offered.contains(capability))
            .map(String::as_str)
            .collect();
        if !unsupported.is_empty() {
            let text = format!(
                "Unsupported required capabilities: {}",
                unsupported.join(", ")
            );
            self.fail(NerveErrorCode::CapabilityRequired, text);
            return;
        }
        let wanted: std::collections::HashSet<&String> = hello.capabilities.iter().collect();
        self.capabilities = offered
            .iter()
            .filter(|capability| wanted.contains(capability))
            .cloned()
            .collect();
        let session_id = dashed_id("ses");
        self.session_id = Some(session_id.clone());
        self.state = State::AwaitingReady;
        let welcome = WelcomeData {
            session_id,
            accepting_peer: self.config.peer.clone(),
            accepted_version: nerve_contracts::lit::Int,
            capabilities: self.capabilities.to_vec(),
            encoding: WelcomeDataEncoding::Json,
            limits: self.config.limits.clone(),
            heartbeat: WelcomeDataHeartbeat {
                interval_ms: self.config.heartbeat.interval.as_millis() as u64,
                timeout_ms: self.config.heartbeat.timeout.as_millis() as u64,
            },
        };
        self.send_data("welcome", &welcome);
    }

    /// Every message after `hello` comes from that peer to this one.
    fn addressed(&self, message: &NerveMessage) -> bool {
        let same = |a: &PeerDescriptor, b: &PeerDescriptor| a.role == b.role && a.id == b.id;
        let (Some(client), Some(target)) = (&self.client, &self.negotiated_target) else {
            return false;
        };
        same(&message.source, client)
            && same(&message.target, &self.config.peer)
            && target.role == message.target.role
            && target
                .id
                .as_ref()
                .is_none_or(|id| Some(id) == message.target.id.as_ref())
    }

    fn request(&mut self, message: NerveMessage) {
        let caller = Caller {
            target: message.target.role,
            session: true,
            capabilities: Some(&self.capabilities),
        };
        let ctx = Ctx {
            peer: self.client.clone(),
            capabilities: self.capabilities.clone(),
            monitor_owner: self.config.monitor_owner.clone(),
            cancel: self.config.cancel.clone(),
        };
        let prepared = self.config.dispatcher.prepare(&message.data, &caller, ctx);
        let call = match prepared {
            Ok(call) => call,
            Err(error) => {
                let method = RequestData::deserialize(&message.data)
                    .ok()
                    .map_or("", |data| data.method.as_str());
                let request = Request {
                    id: message.id,
                    source: message.source,
                    method,
                };
                self.reply((request, Err(error)));
                return;
            }
        };
        let read = call.is_read();
        let request = Request {
            id: message.id,
            source: message.source,
            method: call.spec.method,
        };
        // Poll once here, so that a call sees the state before any later
        // message, then let it run on its own task: it outlives the session.
        let mut run = call.run;
        let call: BoxFuture<'static, Outcome> = match (&mut run).now_or_never() {
            Some(result) => {
                self.reply((request, result));
                return;
            }
            None => {
                let task = tokio::spawn(run);
                async move {
                    let result = task.await.unwrap_or_else(|_| {
                        Err(crate::dispatch::translate(
                            &nerve_contracts::ApiError::internal("Operation failed"),
                            Channel::Workbench,
                        ))
                    });
                    (request, result)
                }
                .boxed()
            }
        };
        if read {
            self.reads.push(call);
        } else {
            self.mutation = Some(call);
        }
    }

    /// Sends what was published while the call ran, then its reply.
    fn reply_in_order(
        &mut self,
        commands: &mut mpsc::UnboundedReceiver<Command>,
        outcome: Outcome,
    ) {
        self.drain(commands);
        self.flush();
        self.reply(outcome);
    }

    fn reply(&mut self, (request, result): Outcome) {
        if self.state != State::Ready {
            return;
        }
        let mut message = match result {
            Ok(result) => match ResponseDataMethod::try_from(request.method) {
                Ok(method) => {
                    let data = ResponseData {
                        ok: nerve_contracts::lit::True,
                        method,
                        result: Value::Null,
                        cursor: None,
                        event_batches: None,
                    };
                    let mut message = self.message("response", &data, &request.source);
                    // Moved in: a page of history is megabytes.
                    message.data["result"] = result;
                    message
                }
                Err(_) => return,
            },
            Err(error) => self.message("error", &error, &request.source),
        };
        message.reply_to = Some(request.id.clone());
        message.correlation_id = Some(request.id);
        if self.write(&message, true).is_ok() {
            return;
        }
        // Too large for this client: the request fails, the session stays.
        let error = error_data(
            NerveErrorCode::MessageTooLarge,
            "RPC reply exceeds the configured byte limit",
        );
        let mut reply = self.message("error", &error, &request.source);
        reply.reply_to = message.reply_to;
        reply.correlation_id = message.correlation_id;
        let _ = self.write(&reply, true);
    }

    async fn subscribe(&mut self, message: &NerveMessage) {
        let Ok(set) = SubscriptionSetData::deserialize(&message.data) else {
            return;
        };
        if Some(&set.session_id) != self.session_id.as_ref() {
            self.fail(
                NerveErrorCode::InvalidMessage,
                "Subscription session id mismatch",
            );
            return;
        }
        let Some(source) = self.config.streams.clone() else {
            self.fail(
                NerveErrorCode::CapabilityRequired,
                "Stream subscriptions are unavailable",
            );
            return;
        };

        let mut states = Vec::new();
        let mut covered = HashMap::new();
        let mut replay = Vec::new();
        for cursor in &set.streams {
            let processed = cursor.processed_seq;
            let found = async {
                let Some(latest) = source.bounds(&cursor.stream).await? else {
                    return Ok(None);
                };
                // Read the first page now, so that an unreadable stream is
                // refused and not accepted and then dropped.
                let first = if processed < latest {
                    Some(
                        source
                            .read(
                                &cursor.stream,
                                processed,
                                self.config.limits.max_batch_events,
                            )
                            .await?,
                    )
                } else {
                    None
                };
                Ok::<_, nerve_contracts::ApiError>(Some((latest, first)))
            }
            .await;
            let (latest, mode) = match found {
                Ok(Some((latest, first))) => {
                    let mode = if processed > latest {
                        StreamSubscriptionMode::SnapshotRequired
                    } else if let Some(first) = first {
                        covered.insert(cursor.stream.clone(), latest);
                        replay.push((cursor.stream.clone(), processed, latest, first));
                        StreamSubscriptionMode::Replay
                    } else {
                        covered.insert(cursor.stream.clone(), latest);
                        StreamSubscriptionMode::Live
                    };
                    (latest, mode)
                }
                Ok(None) => (0, StreamSubscriptionMode::Unavailable),
                Err(error) => {
                    self.unavailable(&cursor.stream, &error);
                    (0, StreamSubscriptionMode::Unavailable)
                }
            };
            states.push(SubscribedStreamState {
                stream: cursor.stream.clone(),
                latest_seq: latest,
                earliest_available_seq: 0,
                mode,
            });
        }

        self.covered = covered;
        {
            let mut active = self.shared.active();
            active.clear();
            active.extend(self.covered.keys().cloned());
        }
        let updated = SubscriptionUpdatedData {
            session_id: set.session_id,
            subscription_id: set.subscription_id,
            accepted: true,
            streams: states,
            reason: None,
        };
        let mut reply = self.message("stream.subscription.updated", &updated, &message.source);
        reply.correlation_id = Some(message.id.clone());
        let _ = self.write(&reply, true);
        if let Some(observer) = &self.config.on_activated {
            let streams: Vec<String> = self.covered.keys().cloned().collect();
            observer(&streams);
        }
        for (stream, processed, bound, first) in replay {
            self.replay(&stream, processed, bound, first, source.as_ref())
                .await;
        }
    }

    async fn replay(
        &mut self,
        stream: &str,
        mut processed: u64,
        bound: u64,
        first: Vec<EventEnvelope>,
        source: &dyn crate::ports::StreamSource,
    ) {
        let mut page = Some(first);
        while processed < bound && self.state == State::Ready && self.covered.contains_key(stream) {
            let events = match page.take() {
                Some(events) => Ok(events),
                None => {
                    source
                        .read(stream, processed, self.config.limits.max_batch_events)
                        .await
                }
            };
            let mut events = match events {
                Ok(events) => events,
                Err(error) => {
                    self.remove_stream(stream);
                    self.unavailable(stream, &error);
                    return;
                }
            };
            events.retain(|event| event.seq <= bound);
            let continuous = events
                .first()
                .is_some_and(|event| event.seq == processed + 1);
            let Some(last) = events.last().map(|event| event.seq).filter(|_| continuous) else {
                tracing::warn!(
                    session_id = self.session_id.as_deref(),
                    "Replay continuity failed for {stream}"
                );
                self.resync();
                return;
            };
            self.send_events(stream, events, EventBatchReason::Replay);
            processed = last;
        }
    }

    fn unavailable(&self, stream: &str, error: &nerve_contracts::ApiError) {
        tracing::warn!(
            session_id = self.session_id.as_deref(),
            "Stream {stream} is unavailable: {error}"
        );
        if let Some(observer) = &self.config.on_unavailable {
            observer(stream, error);
        }
    }

    fn remove_stream(&mut self, stream: &str) {
        self.covered.remove(stream);
        self.shared.active().remove(stream);
    }

    fn drain(&mut self, commands: &mut mpsc::UnboundedReceiver<Command>) {
        while let Ok(command) = commands.try_recv() {
            self.command(command);
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Publish(stream, event) => {
                if self.state == State::Ready
                    && self
                        .covered
                        .get(&stream)
                        .is_some_and(|covered| event.seq > *covered)
                {
                    self.live.push(&stream, event);
                    self.check_budget();
                }
            }
            Command::Notify(event) => self.notify(event),
            Command::RemoveStream(stream) => self.remove_stream(&stream),
            Command::Flush(done) => {
                self.flush();
                let _ = done.send(());
            }
            Command::Shutdown(message) => {
                self.flush();
                self.goodbye(GoodbyeDataReason::ServerShutdown, &message);
                self.close(1001, &message);
            }
            Command::Close(code, reason) => self.close(code, &reason),
        }
    }

    fn notify(&mut self, event: NotifyEvent) {
        if self.state != State::Ready {
            return;
        }
        let Some(spec) =
            event_spec(&event.type_).filter(|spec| spec.delivery == Delivery::Ephemeral)
        else {
            tracing::warn!("{} is not an ephemeral event", event.type_);
            return;
        };
        if subscription_stream_for_notice(&event.type_, &event.data)
            .is_some_and(|stream| !self.covered.contains_key(&stream))
        {
            return;
        }
        if let Err(refused) = nerve_contracts::check_public(&event.data, spec.guard) {
            tracing::warn!(
                session_id = self.session_id.as_deref(),
                "Notice {} not published: {refused}",
                event.type_
            );
            return;
        }
        self.notices.push(event, spec);
        self.check_budget();
    }

    fn check_budget(&mut self) {
        let events = self.live.len() + self.notices.len();
        let bytes =
            self.live.bytes() + self.notices.bytes() + self.shared.queued.load(Ordering::Relaxed);
        if events > MAX_BUFFERED_EVENTS || bytes > MAX_BUFFERED_BYTES {
            tracing::warn!(
                session_id = self.session_id.as_deref(),
                "Outgoing event buffer exceeded"
            );
            self.resync();
        }
    }

    /// Sends buffered events, then buffered notices.
    fn flush(&mut self) {
        if self.state != State::Ready {
            return;
        }
        for (stream, events) in self.live.take() {
            if self.covered.contains_key(&stream) {
                self.send_events(&stream, events, EventBatchReason::Live);
            }
        }
        if !self.notices.is_empty() {
            let notices = self.notices.take();
            self.send_notices(notices);
        }
    }

    fn send_notices(&mut self, mut events: Vec<NotifyEvent>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let data = EventNotifyData {
            events: events.clone(),
        };
        let message = self.message("event.notify", &data, &client);
        if self.write(&message, true).is_ok() {
            return;
        }
        if events.len() > 1 {
            let rest = events.split_off(events.len() / 2);
            self.send_notices(events);
            self.send_notices(rest);
        } else {
            tracing::warn!(
                session_id = self.session_id.as_deref(),
                "Oversized event.notify skipped"
            );
        }
    }

    fn send_events(&mut self, stream: &str, events: Vec<EventEnvelope>, reason: EventBatchReason) {
        let limits = &self.config.limits;
        let batches = chunk(
            events,
            limits.max_batch_events as usize,
            limits.max_batch_bytes as usize,
        );
        for events in batches {
            let Some(client) = self.client.clone() else {
                return;
            };
            if self.state != State::Ready {
                return;
            }
            let data = EventBatchData {
                stream: stream.to_string(),
                batch_id: dashed_id("batch"),
                reason,
                first_seq: events.first().map(|event| event.seq),
                last_seq: events.last().map(|event| event.seq),
                events,
            };
            let message = self.message("event.batch", &data, &client);
            // Replay is bounded by what the log holds; only live traffic counts
            // against a slow client.
            if self
                .write(&message, reason != EventBatchReason::Replay)
                .is_err()
            {
                tracing::warn!(
                    session_id = self.session_id.as_deref(),
                    "Event batch exceeds the byte limit for {stream}"
                );
                self.resync();
                return;
            }
        }
    }

    fn beat(&mut self) {
        if self.state != State::Ready {
            return;
        }
        let data = HeartbeatData {
            session_id: self.session_id.clone().unwrap_or_default(),
            sent_at: iso_now(),
        };
        self.send_data("heartbeat", &data);
    }

    fn message<T: Serialize>(&self, kind: &str, data: &T, target: &PeerDescriptor) -> NerveMessage {
        envelope::message(kind, data, &self.config.peer, target)
    }

    /// Sends a message of the session itself to the client.
    fn send_data<T: Serialize>(&mut self, kind: &str, data: &T) {
        let client = self.client.clone().unwrap_or(PeerDescriptor {
            role: PeerRole::Ui,
            id: None,
            name: None,
            instance_id: None,
        });
        let message = self.message(kind, data, &client);
        if let Err(error) = self.write(&message, true) {
            tracing::warn!(
                session_id = self.session_id.as_deref(),
                "Could not send {kind}: {error}"
            );
        }
    }

    fn write(&mut self, message: &NerveMessage, counted: bool) -> Result<(), codec::DecodeError> {
        let frame = codec::encode(message, self.config.limits.max_message_bytes as usize)?;
        let bytes = if counted { frame.len() } else { 0 };
        self.shared.queued.fetch_add(bytes, Ordering::Relaxed);
        // A closed writer means the socket is gone.
        let _ = self.writer.send((Outbound::Text(frame), bytes));
        Ok(())
    }

    fn fail(&mut self, code: NerveErrorCode, message: impl Into<String>) {
        let error = error_data(code, message);
        self.send_data("error", &error);
    }

    /// A message that breaks the session: the conversations channel closes,
    /// the workbench channel only stops handling.
    fn broken(&mut self, reason: &str) {
        tracing::warn!(
            session_id = self.session_id.as_deref(),
            "Protocol session failed: {reason}"
        );
        match self.config.channel {
            Channel::Conversations => self.close(1011, "conversation_channel_error"),
            Channel::Workbench => self.end(),
        }
    }

    fn resync(&mut self) {
        self.close(1013, RESYNC_REQUIRED_CLOSE_REASON);
    }

    /// Says goodbye if a session exists.
    fn goodbye(&mut self, reason: GoodbyeDataReason, message: &str) {
        if self.state == State::Dead {
            return;
        }
        if let Some(session_id) = self.session_id.clone() {
            let data = GoodbyeData {
                session_id: Some(session_id),
                reason,
                message: Some(message.to_string()),
                retry_after_ms: None,
            };
            self.send_data("goodbye", &data);
        }
    }

    fn end(&mut self) {
        self.state = State::Dead;
        self.pending.clear();
        self.covered.clear();
        self.shared.active().clear();
        self.live.take();
        self.notices.take();
    }

    fn close(&mut self, code: u16, reason: &str) {
        if self.closed_socket {
            return;
        }
        self.end();
        self.closed_socket = true;
        let close = Outbound::Close {
            code,
            reason: reason.to_string(),
        };
        let _ = self.writer.send((close, 0));
    }
}

fn error_data(code: NerveErrorCode, message: impl Into<String>) -> ErrorData {
    ErrorData {
        code,
        message: message.into(),
        retryable: false,
        close: None,
        details: None,
        recovery: None,
    }
}
