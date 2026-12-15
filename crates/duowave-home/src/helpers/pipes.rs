//! Pipes (docs/plans/self-host-server-spec.md, 0.3; docs/plans/self-host-stage3.md, 2.2): a client's TCP connection
//! to the relay, carried inside the hub's link to it. The relay announces a pipe (`pipe`), its bytes come as binary
//! pieces whose id has both top bits, and the hub's bytes go back the same way. Each side may have at most the other's
//! window of bytes not yet credited (`pipe-more`), a piece with the end flag closes its sender's side, and
//! `pipe-reset` drops a pipe at once. A link that drops ends every pipe it carried.
//!
//! The hub's end of a pipe is a `PipeStream`, read and written as a socket: the computer's outside listener
//! (duowave-pc, helpers/outside.rs) serves the panel on it, through TLS for our apps or as it is for a browser whose
//! TLS the relay ended. The bytes the pipes send wait in the link's writer within one budget for all of them, so a
//! pipe that sends much never holds the link's pings and answers back (`BUDGET`).

use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use axum::body::Bytes;
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;
use tokio_util::sync::{PollSemaphore, PollSender};

use super::contract::{HelperStatus, PanelDetails};
use super::link::{decode_chunk, encode_chunk, Out, Wire, CHUNK};

/// The upgrade's header: the hub speaks pipes of this version (0.9).
pub const PIPE_HEADER: &str = "x-duowave-link-pipe";
pub const PIPES_VERSION: u32 = 1;
/// Both top bits: a pipe's id, apart from the hub's requests (below `UP_BIT`) and a helper's own (`up`).
pub const PIPE_BITS: u32 = 0xC000_0000;
/// The hub's receive window per pipe, in bytes.
pub const WINDOW: usize = 256 * 1024;
/// Open pipes on one link; one more is refused with `busy`.
pub const OPEN_MAX: usize = 64;
/// A writer that waited this long for credit resets its pipe (`stall`).
pub const STALL: Duration = Duration::from_secs(30);
/// A pipe with no bytes either way this long is reset (`idle`).
pub const IDLE: Duration = Duration::from_secs(600);
/// The pipes' bytes in the link's writer at once: the rest waits in its pipe. At 1 Mbit/s up it is written in about
/// two seconds, far within the writer's `STALL` of five.
const BUDGET: usize = 256 * 1024;
/// The relay's window is taken within these bounds: one too small would never let a piece through.
const RELAY_WINDOW_MIN: usize = 16 * 1024;
const RELAY_WINDOW_MAX: usize = 16 * 1024 * 1024;

/// A pipe's id: both top bits.
pub fn pipe_id(id: u32) -> bool {
    id & PIPE_BITS == PIPE_BITS
}

/// A binary piece of a pipe: its id has both top bits (checked before `up_piece`, whose top bit pipes have too).
pub fn pipe_piece(frame: &Bytes) -> bool {
    frame.first().is_some_and(|byte| byte & 0xC0 == 0xC0)
}

/// What a pipe carries: a client's TLS as it is (`tls`), or the bytes out of a browser's TLS the relay ended (`http`,
/// `edge`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipeKind {
    Tls,
    Http,
}

/// Why a pipe was dropped (`pipe-reset`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The hub: no place for one more pipe.
    Busy,
    /// The hub serves nothing for this ALPN or kind now.
    Off,
    /// The relay: a limit of the home or of the client's address.
    Limit,
    Idle,
    Stall,
    /// Its side's socket broke; a link that dropped.
    Gone,
    Protocol,
}

impl Why {
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Busy => "busy",
            Why::Off => "off",
            Why::Limit => "limit",
            Why::Idle => "idle",
            Why::Stall => "stall",
            Why::Gone => "gone",
            Why::Protocol => "protocol",
        }
    }

    pub fn parse(text: &str) -> Option<Why> {
        Some(match text {
            "busy" => Why::Busy,
            "off" => Why::Off,
            "limit" => Why::Limit,
            "idle" => Why::Idle,
            "stall" => Why::Stall,
            "gone" => Why::Gone,
            "protocol" => Why::Protocol,
            _ => return None,
        })
    }

    /// The error the pipe's reader and writer get.
    fn error(self) -> io::Error {
        let kind = match self {
            Why::Idle | Why::Stall => io::ErrorKind::TimedOut,
            Why::Gone => io::ErrorKind::ConnectionAborted,
            _ => io::ErrorKind::ConnectionReset,
        };
        io::Error::new(kind, format!("the pipe was reset: {}", self.as_str()))
    }
}

/// A new client, as the relay announced it. `from` and `sni` are the relay's word: they name the client, they never
/// make it a home's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipeInfo {
    /// The relay's entry in the list.
    pub entry: String,
    pub id: u32,
    pub kind: PipeKind,
    /// The client's address as the relay saw it.
    pub from: Option<SocketAddr>,
    /// The name the client asked for, lower case.
    pub sni: String,
    /// An `http` pipe's protocol (`http/1.1`).
    pub alpn: Option<String>,
    /// The home's outside names as the relay told them last: the only names a request in this pipe may ask for.
    pub names: Arc<Vec<String>>,
}

/// A pipe as its listener takes it: the stream and what the relay said of it.
pub struct Pipe {
    pub stream: PipeStream,
    pub info: PipeInfo,
}

/// Where a link's pipes go (helpers/mod.rs, `OutsideDoor`): the computer's outside listener.
pub trait PipeDoor: Send + Sync {
    /// Whether this link asks for pipes now: «Внешний пульт» on, the listener there, this relay the home's one.
    fn wanted(&self) -> bool;
    /// Changes whenever `wanted` may have changed.
    fn changes(&self) -> watch::Receiver<u64>;
    /// A new pipe to the listener; back, with the reason, when nothing takes it now.
    fn take(&self, pipe: Pipe) -> Result<(), Box<Refused>>;
}

/// A pipe the door did not take, and why: its stream comes back so that only the reason is sent.
pub struct Refused {
    pub pipe: Pipe,
    pub why: Why,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn frame_id(value: &Value) -> Option<u32> {
    value.get("id").and_then(Value::as_u64).and_then(|id| u32::try_from(id).ok())
}

/// One pipe's state, shared by its stream and the link's table.
struct Shared {
    id: u32,
    state: Mutex<State>,
}

struct State {
    /// The relay's bytes not read yet.
    inbound: VecDeque<Bytes>,
    /// Bytes received and not credited yet: at most `WINDOW`.
    outstanding: usize,
    /// Bytes read since the last credit.
    passed: usize,
    their_end: bool,
    reader: Option<Waker>,
    /// Bytes the hub may still send.
    credit: usize,
    our_end: bool,
    writer: Option<Waker>,
    /// Since when the writer waits for credit.
    waiting: Option<Instant>,
    /// Reset (either way) or the link gone: every read and write fails with it.
    ended: Option<Why>,
    /// The last bytes either way.
    last: Instant,
}

impl Shared {
    fn new(id: u32, credit: usize) -> Shared {
        Shared {
            id,
            state: Mutex::new(State {
                inbound: VecDeque::new(),
                outstanding: 0,
                passed: 0,
                their_end: false,
                reader: None,
                credit,
                our_end: false,
                writer: None,
                waiting: None,
                ended: None,
                last: Instant::now(),
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        locked(&self.state)
    }

    /// Ended for `why` (the first reason stays), its reader and writer woken to fail.
    fn end(&self, why: Why) {
        let (reader, writer) = {
            let mut state = self.state();
            state.ended.get_or_insert(why);
            (state.reader.take(), state.writer.take())
        };
        reader.into_iter().chain(writer).for_each(Waker::wake);
    }
}

/// The pipes of one link while it is up: its table, its writer, the door the pipes go through.
pub struct Pipes {
    entry: String,
    out: Out,
    door: Arc<dyn PipeDoor>,
    budget: Arc<Semaphore>,
    table: Mutex<Table>,
}

struct Table {
    open: HashMap<u32, Arc<Shared>>,
    /// What the hub told the relay last: off until it says on.
    on: bool,
    /// The relay's receive window per pipe: each new pipe's first credit.
    window: usize,
    /// The home's outside names the relay told last.
    names: Arc<Vec<String>>,
}

impl Pipes {
    pub fn new(entry: &str, out: Out, door: Arc<dyn PipeDoor>) -> Arc<Pipes> {
        Arc::new(Pipes {
            entry: entry.to_string(),
            out,
            door,
            budget: Arc::new(Semaphore::new(BUDGET)),
            table: Mutex::new(Table { open: HashMap::new(), on: false, window: WINDOW, names: Arc::default() }),
        })
    }

    pub fn door(&self) -> &Arc<dyn PipeDoor> {
        &self.door
    }

    /// The pipes the hub asks for now, told to the relay when that changed: on while the door wants them and the
    /// relay's status declares `panel` with a pipe version. Off while the door wants none (the switch went off): every
    /// open pipe is reset with `off` too, so a page left open outside stops at once.
    pub fn say(&self, status: Option<&Value>) {
        let details = status.and_then(HelperStatus::read).and_then(|status| PanelDetails::of(&status.contract));
        let wanted = self.door.wanted();
        let on = wanted && details.as_ref().is_some_and(|details| details.pipes >= PIPES_VERSION);
        let (changed, dropped) = {
            let mut table = locked(&self.table);
            if let Some(details) = &details {
                table.window = (details.window as usize).clamp(RELAY_WINDOW_MIN, RELAY_WINDOW_MAX);
                if *table.names != details.names {
                    table.names = Arc::new(details.names.clone());
                }
            }
            let changed = table.on != on;
            table.on = on;
            let dropped: Vec<(u32, Arc<Shared>)> = if wanted { Vec::new() } else { table.open.drain().collect() };
            (changed, dropped)
        };
        if changed {
            self.out.control(Wire::json(&json!({ "t": "pipes", "on": on, "window": WINDOW, "through": false })));
        }
        for (id, shared) in dropped {
            shared.end(Why::Off);
            self.reset_frame(id, Why::Off);
        }
    }

    /// Whether the relay was told to send pipes.
    pub fn on(&self) -> bool {
        locked(&self.table).on
    }

    /// The pipes open now.
    pub fn open_count(&self) -> usize {
        locked(&self.table).open.len()
    }

    /// `pipe`: a new client. Refused with `protocol` for an id that is no pipe's or is open already, `off` while the
    /// hub asked for none, `busy` past `OPEN_MAX`; else its stream goes through the door, `off` or `busy` when the
    /// door takes none now.
    pub fn open(self: &Arc<Self>, value: &Value) {
        let Some(id) = frame_id(value) else { return };
        let kind = match value.get("kind").and_then(Value::as_str) {
            Some("tls") => Some(PipeKind::Tls),
            Some("http") => Some(PipeKind::Http),
            _ => None,
        };
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
        let refused = {
            let mut table = locked(&self.table);
            if table.open.contains_key(&id) {
                drop(table);
                // The same id twice: both are dropped.
                self.reset(id, Why::Protocol);
                return;
            }
            match kind {
                _ if !pipe_id(id) => Some(Why::Protocol),
                None => Some(Why::Protocol),
                Some(_) if !table.on => Some(Why::Off),
                Some(_) if table.open.len() >= OPEN_MAX => Some(Why::Busy),
                Some(_) => {
                    let shared = Arc::new(Shared::new(id, table.window));
                    table.open.insert(id, shared);
                    None
                }
            }
        };
        if let Some(why) = refused {
            self.reset_frame(id, why);
            return;
        }
        let (shared, names) = {
            let table = locked(&self.table);
            let Some(shared) = table.open.get(&id).cloned() else { return };
            (shared, table.names.clone())
        };
        let info = PipeInfo {
            entry: self.entry.clone(),
            id,
            kind: kind.unwrap_or(PipeKind::Tls),
            from: text("from").and_then(|from| from.parse().ok()),
            sni: text("sni").map(|sni| sni.trim_end_matches('.').to_ascii_lowercase()).unwrap_or_default(),
            alpn: text("alpn").map(|alpn| alpn.chars().take(64).collect()),
            names,
        };
        let stream = PipeStream::new(self, shared);
        if let Err(refused) = self.door.take(Pipe { stream, info }) {
            self.reset(id, refused.why);
        }
    }

    /// A piece of a pipe. A piece of a pipe not open — reset, done, never announced — is passed by; one over the
    /// window, after its sender's end, or with other flags than the end resets its pipe (`protocol`). False only when
    /// the piece does not read at all: the link's own protocol error.
    pub fn feed(&self, frame: &Bytes) -> bool {
        let Some((id, end, data)) = decode_chunk(frame) else { return false };
        let Some(shared) = locked(&self.table).open.get(&id).cloned() else { return true };
        let flags = frame[4];
        let (fault, done) = {
            let mut state = shared.state();
            if flags & !1 != 0 || state.their_end || state.outstanding + data.len() > WINDOW {
                (true, false)
            } else {
                state.outstanding += data.len();
                if !data.is_empty() {
                    state.inbound.push_back(data);
                    state.last = Instant::now();
                }
                state.their_end |= end;
                if let Some(reader) = state.reader.take() {
                    reader.wake();
                }
                (false, state.their_end && state.our_end)
            }
        };
        if fault {
            self.reset(id, Why::Protocol);
        } else if done {
            self.forget(id);
        }
        true
    }

    /// `pipe-more`: the relay passed on this many bytes, the writer may send as many more.
    pub fn more(&self, value: &Value) {
        let (Some(id), Some(bytes)) = (frame_id(value), value.get("bytes").and_then(Value::as_u64)) else { return };
        let Some(shared) = locked(&self.table).open.get(&id).cloned() else { return };
        let writer = {
            let mut state = shared.state();
            let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
            state.credit = state.credit.saturating_add(bytes).min(RELAY_WINDOW_MAX);
            state.waiting = None;
            state.writer.take()
        };
        if let Some(writer) = writer {
            writer.wake();
        }
    }

    /// `pipe-reset` from the relay: the pipe dropped at once.
    pub fn reset_by_relay(&self, value: &Value) {
        let Some(id) = frame_id(value) else { return };
        let why = value.get("why").and_then(Value::as_str).and_then(Why::parse).unwrap_or(Why::Gone);
        if let Some(shared) = locked(&self.table).open.remove(&id) {
            shared.end(why);
        }
    }

    /// At each ping: a writer that waited for credit `STALL`, and a pipe without a byte either way `IDLE`, are reset.
    pub fn sweep(&self) {
        let now = Instant::now();
        let ended: Vec<(u32, Why)> = locked(&self.table)
            .open
            .iter()
            .filter_map(|(id, shared)| {
                let state = shared.state();
                if state.waiting.is_some_and(|since| now.duration_since(since) >= STALL) {
                    Some((*id, Why::Stall))
                } else if now.duration_since(state.last) >= IDLE {
                    Some((*id, Why::Idle))
                } else {
                    None
                }
            })
            .collect();
        for (id, why) in ended {
            self.reset(id, why);
        }
    }

    /// The link dropped: every pipe ends at once, nothing more is sent.
    pub fn fail_all(&self) {
        let open: Vec<Arc<Shared>> = locked(&self.table).open.drain().map(|(_, shared)| shared).collect();
        for shared in open {
            shared.end(Why::Gone);
        }
        self.budget.close();
    }

    /// The hub drops a pipe: its stream ended, `pipe-reset` with the reason.
    pub fn reset(&self, id: u32, why: Why) {
        if let Some(shared) = locked(&self.table).open.remove(&id) {
            shared.end(why);
        }
        self.reset_frame(id, why);
    }

    fn reset_frame(&self, id: u32, why: Why) {
        self.out.control(Wire::json(&json!({ "t": "pipe-reset", "id": id, "why": why.as_str() })));
    }

    /// A pipe done: out of the table, nothing sent.
    fn forget(&self, id: u32) {
        locked(&self.table).open.remove(&id);
    }
}

/// Ends every pipe of a link when its session ends, however it ends.
pub struct PipesEnd(pub Arc<Pipes>);

impl Drop for PipesEnd {
    fn drop(&mut self) {
        self.0.fail_all();
    }
}

/// A pipe's piece whose bytes hold their place in the budget until the writer has taken them.
struct Piece {
    frame: Vec<u8>,
    _budget: OwnedSemaphorePermit,
}

impl AsRef<[u8]> for Piece {
    fn as_ref(&self) -> &[u8] {
        &self.frame
    }
}

/// The hub's end of a pipe: read and written as a socket. Its reads credit the relay as they pass bytes on; its writes
/// wait for the relay's credit, the budget and a place in the link's writer. Shut down, it sends its end; dropped
/// before that, it resets the pipe (`gone`).
pub struct PipeStream {
    shared: Arc<Shared>,
    pipes: Weak<Pipes>,
    out: Out,
    budget: PollSemaphore,
    queue: PollSender<Wire>,
    /// The budget taken for the piece being written.
    held: Option<OwnedSemaphorePermit>,
}

/// A pipe's handle beside its stream: its listener resets it with a reason after the stream went into a TLS acceptor.
#[derive(Clone)]
pub struct PipeHandle {
    shared: Arc<Shared>,
    pipes: Weak<Pipes>,
}

impl PipeHandle {
    /// The pipe dropped with `why` (`off`: nothing serves this ALPN now).
    pub fn reset(&self, why: Why) {
        match self.pipes.upgrade() {
            Some(pipes) => pipes.reset(self.shared.id, why),
            None => self.shared.end(why),
        }
    }
}

fn gone() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "the link is gone")
}

impl PipeStream {
    fn new(pipes: &Arc<Pipes>, shared: Arc<Shared>) -> PipeStream {
        PipeStream {
            shared,
            pipes: Arc::downgrade(pipes),
            out: pipes.out.clone(),
            budget: PollSemaphore::new(pipes.budget.clone()),
            queue: pipes.out.poll_sender(),
            held: None,
        }
    }

    pub fn id(&self) -> u32 {
        self.shared.id
    }

    pub fn handle(&self) -> PipeHandle {
        PipeHandle { shared: self.shared.clone(), pipes: self.pipes.clone() }
    }

    /// The budget for `want` bytes, at most: what is held already is used first, its extra given back.
    fn poll_budget(&mut self, cx: &mut Context<'_>, want: usize) -> Poll<io::Result<usize>> {
        if self.held.is_none() {
            let permits = u32::try_from(want).unwrap_or(u32::MAX);
            match self.budget.poll_acquire_many(cx, permits) {
                Poll::Ready(Some(permit)) => self.held = Some(permit),
                Poll::Ready(None) => return Poll::Ready(Err(gone())),
                Poll::Pending => return Poll::Pending,
            }
        }
        let Some(held) = self.held.as_mut() else { return Poll::Ready(Err(gone())) };
        let have = held.num_permits();
        if have > want {
            drop(held.split(have - want));
        }
        Poll::Ready(Ok(have.min(want)))
    }
}

impl AsyncRead for PipeStream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        let credit = {
            let mut state = this.shared.state();
            if let Some(why) = state.ended {
                return Poll::Ready(Err(why.error()));
            }
            if buf.remaining() == 0 {
                return Poll::Ready(Ok(()));
            }
            let Some(front) = state.inbound.front_mut() else {
                if state.their_end {
                    return Poll::Ready(Ok(()));
                }
                state.reader = Some(cx.waker().clone());
                return Poll::Pending;
            };
            let count = front.len().min(buf.remaining());
            buf.put_slice(&front[..count]);
            *front = front.slice(count..);
            if front.is_empty() {
                state.inbound.pop_front();
            }
            state.passed += count;
            state.last = Instant::now();
            if state.passed >= WINDOW / 4 {
                let credit = std::mem::take(&mut state.passed);
                state.outstanding = state.outstanding.saturating_sub(credit);
                Some(credit)
            } else {
                None
            }
        };
        if let Some(bytes) = credit {
            this.out.control(Wire::json(&json!({ "t": "pipe-more", "id": this.shared.id, "bytes": bytes })));
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for PipeStream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let room = {
            let mut state = this.shared.state();
            if let Some(why) = state.ended {
                return Poll::Ready(Err(why.error()));
            }
            if state.our_end {
                return Poll::Ready(Err(io::Error::new(io::ErrorKind::BrokenPipe, "the pipe's end was sent")));
            }
            if state.credit == 0 {
                state.waiting.get_or_insert_with(Instant::now);
                state.writer = Some(cx.waker().clone());
                return Poll::Pending;
            }
            state.credit
        };
        let want = buf.len().min(room).min(CHUNK);
        let count = match this.poll_budget(cx, want) {
            Poll::Ready(Ok(count)) => count,
            Poll::Ready(Err(error)) => return Poll::Ready(Err(error)),
            Poll::Pending => return Poll::Pending,
        };
        match this.queue.poll_reserve(cx) {
            Poll::Ready(Ok(())) => {}
            Poll::Ready(Err(_)) => return Poll::Ready(Err(gone())),
            Poll::Pending => return Poll::Pending,
        }
        {
            let mut state = this.shared.state();
            if let Some(why) = state.ended {
                this.queue.abort_send();
                return Poll::Ready(Err(why.error()));
            }
            // Credit only grows meanwhile: `count` still fits.
            state.credit = state.credit.saturating_sub(count);
            state.waiting = None;
            state.last = Instant::now();
        }
        let Some(budget) = this.held.take() else { return Poll::Ready(Err(gone())) };
        let frame = encode_chunk(this.shared.id, false, &buf[..count]).to_vec();
        let piece = Bytes::from_owner(Piece { frame, _budget: budget });
        if this.queue.send_item(Wire::Binary(piece)).is_err() {
            return Poll::Ready(Err(gone()));
        }
        Poll::Ready(Ok(count))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.shared.state().ended {
            Some(why) => Poll::Ready(Err(why.error())),
            None => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        {
            let state = this.shared.state();
            if state.our_end {
                return Poll::Ready(Ok(()));
            }
            if let Some(why) = state.ended {
                return Poll::Ready(Err(why.error()));
            }
        }
        this.held = None;
        match this.queue.poll_reserve(cx) {
            Poll::Ready(Ok(())) => {}
            Poll::Ready(Err(_)) => return Poll::Ready(Err(gone())),
            Poll::Pending => return Poll::Pending,
        }
        let done = {
            let mut state = this.shared.state();
            if let Some(why) = state.ended {
                this.queue.abort_send();
                return Poll::Ready(Err(why.error()));
            }
            state.our_end = true;
            state.their_end
        };
        if this.queue.send_item(Wire::Binary(encode_chunk(this.shared.id, true, &[]))).is_err() {
            return Poll::Ready(Err(gone()));
        }
        if done {
            if let Some(pipes) = this.pipes.upgrade() {
                pipes.forget(this.shared.id);
            }
        }
        Poll::Ready(Ok(()))
    }
}

impl Drop for PipeStream {
    fn drop(&mut self) {
        let reset = {
            let mut state = self.shared.state();
            let reset = state.ended.is_none() && !state.our_end;
            state.ended.get_or_insert(Why::Gone);
            reset
        };
        if let Some(pipes) = self.pipes.upgrade() {
            pipes.forget(self.shared.id);
            if reset {
                pipes.reset_frame(self.shared.id, Why::Gone);
            }
        }
    }
}

#[cfg(test)]
#[path = "pipes_tests.rs"]
mod tests;
