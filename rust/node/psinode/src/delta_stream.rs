//! The stream of state deltas (`doc/consensus/state-deltas.md`, "The
//! stream"): one WebSocket at [`STATE_DELTA_STREAM_TARGET`] on the admin
//! host gives a joining node every block's delta in order, each with the
//! header that names it.
//!
//! | Who | Sends |
//! |---|---|
//! | The joiner, once | A text message `{"after": N, "id": "<hex>"}`: the last block whose state it has and that block's id (`{"after": 1}` with no state) |
//! | The node | One binary message for each block after N, in order ([`FRAME_DELTA`]), up to the block below its head as it is when the stream gets there; then one [`FRAME_END`] message. Or a [`FRAME_ERROR`] message, and nothing after it |
//!
//! The stream ends at the head; it does not follow. The joiner closes the
//! socket.
//!
//! A delta message, integers little-endian:
//!
//! | Bytes | Is |
//! |---|---|
//! | 1 | [`FRAME_DELTA`] |
//! | 4 | The block's number |
//! | 32, 8 | The id and the size of its delta, as the next block's header names them |
//! | 4, then that many | The header of the next block (`BlockHeader`, fracpack, without `authCode`) |
//! | The rest | The delta's canonical bytes |
//!
//! # Who waits for whom
//!
//! Each reader has a thread of its own here, with a read session of its
//! own on the database: it reads the block log and the delta files and
//! puts messages on a queue of [`QUEUE`] messages, and waits while the
//! queue is full. The reader's connection takes a message from the queue
//! only when fewer than [`OUTBOX`] wait to be written to its socket
//! (`psinode_http::websocket::LogStream`). A joiner that does not read
//! holds at most `QUEUE + OUTBOX + 1` messages of the node's memory and
//! one thread that sleeps; nothing else of the node waits for it.

use psibase::{Block, BlockHeader, Checksum256, DbId};
use psinode_http::websocket::LogStream;
use psinode_native::db::{Database, SharedDatabaseRef};
use psinode_native::state_deltas;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};

pub const STATE_DELTA_STREAM_TARGET: &str = "/native/admin/rs/state-delta-stream";
/// `GET`: `{"threads": <readers' threads that have not ended>, "read":
/// <delta messages read from the files for all readers so far>}`.
pub const STATE_DELTA_STREAMS_TARGET: &str = "/native/admin/rs/state-delta-streams";

/// The first byte of the last message: the stream is at the node's head.
/// Then 4 bytes: the number of the last block whose delta was sent (the
/// joiner's own `after` if none was).
pub const FRAME_END: u8 = 0;
/// The first byte of a delta's message.
pub const FRAME_DELTA: u8 = 1;
/// The first byte of the message that ends a stream that failed; the rest
/// is the reason, as text.
pub const FRAME_ERROR: u8 = 2;

/// Messages a reader's thread has read ahead of its connection.
pub const QUEUE: usize = 4;
/// Messages a reader's connection holds that are not written yet.
pub const OUTBOX: usize = 4;

/// One delta's message, taken apart.
pub struct DeltaFrame<'a> {
    pub block_num: u32,
    pub reference: psibase::StateDeltaRef,
    pub next_header: BlockHeader,
    pub delta: &'a [u8],
}

pub fn delta_frame(block_num: u32, next_header: &BlockHeader, delta: &[u8]) -> Result<Vec<u8>, String> {
    let Some(reference) = next_header.previousDelta else {
        return Err(format!("the header of block {} names no state delta", next_header.blockNum));
    };
    let mut header = next_header.clone();
    header.authCode = None;
    let header = psio::to_pssz(&header);
    let mut frame = Vec::with_capacity(49 + header.len() + delta.len());
    frame.push(FRAME_DELTA);
    frame.extend_from_slice(&block_num.to_le_bytes());
    frame.extend_from_slice(&reference.id);
    frame.extend_from_slice(&reference.size.to_le_bytes());
    frame.extend_from_slice(&(header.len() as u32).to_le_bytes());
    frame.extend_from_slice(&header);
    frame.extend_from_slice(delta);
    Ok(frame)
}

/// A [`FRAME_DELTA`] message (its first byte is not looked at).
pub fn read_delta_frame(frame: &[u8]) -> Result<DeltaFrame<'_>, String> {
    let short = || "a state delta message that is cut short".to_string();
    if frame.len() < 49 {
        return Err(short());
    }
    let block_num = u32::from_le_bytes(frame[1..5].try_into().expect("4"));
    let id: Checksum256 = frame[5..37].try_into().expect("32");
    let size = u64::from_le_bytes(frame[37..45].try_into().expect("8"));
    let header_len = u32::from_le_bytes(frame[45..49].try_into().expect("4")) as usize;
    let rest = &frame[49..];
    if rest.len() < header_len {
        return Err(short());
    }
    let next_header: BlockHeader = psio::from_pssz(&rest[..header_len])
        .map_err(|e| format!("the header of block {}: {e}", block_num.wrapping_add(1)))?;
    Ok(DeltaFrame {
        block_num,
        reference: psibase::StateDeltaRef { id, size },
        next_header,
        delta: &rest[header_len..],
    })
}

type Wake = Arc<dyn Fn() + Send + Sync>;

struct Reader {
    wake: Wake,
    frames: Option<Receiver<Vec<u8>>>,
    /// Taken from the queue and not taken by the connection.
    held: Option<Vec<u8>>,
}

/// The stream as the HTTP server takes it (`HttpConfig::extra_streams`).
/// `directory`: where the node keeps its deltas.
pub fn http_delta_stream(database: SharedDatabaseRef, directory: PathBuf) -> Arc<LogStream> {
    let readers: Arc<Mutex<HashMap<u64, Reader>>> = Arc::default();
    fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(|e| e.into_inner())
    }
    let (open, configure, deliver, close) = (readers.clone(), readers.clone(), readers.clone(), readers);
    Arc::new(LogStream {
        open: Box::new(move |id, wake| {
            locked(&open).insert(id, Reader { wake: Arc::from(wake), frames: None, held: None });
        }),
        configure: Box::new(move |id, text| {
            use psio::json::{IJson, JsonValue};
            let json = psio::json::decode::<IJson, JsonValue>(text).map_err(|_| "not JSON".to_string())?;
            let after = json
                .find("after")
                .and_then(JsonValue::as_number)
                .and_then(|n| n.as_u64())
                .and_then(|n| u32::try_from(n).ok())
                .ok_or("after: not a block number")?;
            let block_id = match json.find("id") {
                Some(text) => Some(
                    text.as_str()
                        .and_then(|text| psio::hex::from_hex(text).ok())
                        .and_then(|bytes| Checksum256::try_from(bytes).ok())
                        .ok_or("id: not a block id")?,
                ),
                None => None,
            };
            let mut readers = locked(&configure);
            let Some(reader) = readers.get_mut(&id) else {
                return Err("no such reader".to_string());
            };
            if reader.frames.is_some() {
                return Err("the stream has begun".to_string());
            }
            let (sender, receiver) = sync_channel(QUEUE);
            reader.frames = Some(receiver);
            let (database, directory, wake) = (database.clone(), directory.clone(), reader.wake.clone());
            std::thread::Builder::new()
                .name("state-delta-stream".to_string())
                .spawn(move || source(database, directory, after, block_id, sender, wake))
                .map_err(|e| e.to_string())?;
            Ok(())
        }),
        deliver: Box::new(move |id, send| {
            let mut readers = locked(&deliver);
            let Some(reader) = readers.get_mut(&id) else {
                return;
            };
            loop {
                let frame = match reader.held.take() {
                    Some(frame) => frame,
                    None => match reader.frames.as_ref().map(Receiver::try_recv) {
                        Some(Ok(frame)) => frame,
                        _ => return,
                    },
                };
                if !send(&frame) {
                    reader.held = Some(frame);
                    return;
                }
            }
        }),
        // (the reader's thread ends at its next message: the queue is gone)
        close: Box::new(move |id| {
            locked(&close).remove(&id);
        }),
        binary: true,
        outbox: OUTBOX,
    })
}

/// Readers' threads that have not ended, and the delta messages all of
/// them have read from the files so far.
static THREADS: AtomicU64 = AtomicU64::new(0);
static READ: AtomicU64 = AtomicU64::new(0);

/// What [`STATE_DELTA_STREAMS_TARGET`] answers.
pub fn streams_status() -> Vec<u8> {
    format!("{{\"threads\":{},\"read\":{}}}", THREADS.load(Ordering::Relaxed), READ.load(Ordering::Relaxed)).into_bytes()
}

/// A reader's thread: the messages of the blocks after `after`.
fn source(
    database: SharedDatabaseRef,
    directory: PathBuf,
    after: u32,
    id: Option<Checksum256>,
    frames: SyncSender<Vec<u8>>,
    wake: Wake,
) {
    struct Counted;
    impl Drop for Counted {
        fn drop(&mut self) {
            THREADS.fetch_sub(1, Ordering::Relaxed);
        }
    }
    THREADS.fetch_add(1, Ordering::Relaxed);
    let _counted = Counted;
    read_for(database, directory, after, id, frames, wake)
}

fn read_for(
    database: SharedDatabaseRef,
    directory: PathBuf,
    after: u32,
    id: Option<Checksum256>,
    frames: SyncSender<Vec<u8>>,
    wake: Wake,
) {
    // (waits while the queue is full; false: the reader is gone)
    let put = |frame: Vec<u8>| {
        let sent = frames.send(frame).is_ok();
        wake();
        sent
    };
    let fail = |reason: String| {
        let mut frame = vec![FRAME_ERROR];
        frame.extend_from_slice(reason.as_bytes());
        put(frame);
    };
    let shared = match database.attach() {
        Ok(shared) => shared,
        Err(e) => return fail(e.to_string()),
    };
    let mut number = match after.checked_add(1) {
        Some(number) if number >= 2 => number,
        _ => return fail("after: not a block number".to_string()),
    };
    let mut first = true;
    loop {
        // A run of blocks with one read of the head: the blocks made since
        // the run before are seen.
        let reading = Database::new(shared.clone(), shared.get_head());
        let session = match reading.start_read() {
            Ok(session) => session,
            Err(e) => return fail(e.to_string()),
        };
        let block_of = |n: u32| reading.kv_get::<Block, _>(DbId::BlockLog, &n);
        let mut sent = 0;
        while sent < 256 {
            if first {
                first = false;
                match (block_of(number), id, after >= 2) {
                    (Err(e), ..) => return fail(e.to_string()),
                    (Ok(Some(block)), Some(id), true) if block.header.previous != id => {
                        return fail(format!("block {after} of this node's chain is not the block the joiner is at"));
                    }
                    (Ok(Some(_)), None, true) => return fail("id: the joiner's block has none".to_string()),
                    _ => {}
                }
            }
            let next = match number.checked_add(1).map(block_of) {
                Some(Ok(Some(block))) => block.header,
                Some(Err(e)) => return fail(e.to_string()),
                _ => break,
            };
            // (the id of the block is what the next header builds on)
            let delta = match state_deltas::read_stored(&directory, &next.previous) {
                Ok(Some(delta)) => delta,
                Ok(None) => return fail(format!("this node does not have the state delta of block {number}")),
                Err(e) => return fail(e.to_string()),
            };
            match delta_frame(number, &next, &delta) {
                Ok(frame) => {
                    READ.fetch_add(1, Ordering::Relaxed);
                    if !put(frame) {
                        return;
                    }
                }
                Err(e) => return fail(e),
            }
            number += 1;
            sent += 1;
        }
        drop(session);
        if sent == 0 {
            let mut frame = vec![FRAME_END];
            frame.extend_from_slice(&(number - 1).to_le_bytes());
            put(frame);
            return;
        }
    }
}
