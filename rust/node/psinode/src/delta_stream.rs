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
//! A joiner with no state may ask for a delta set first (`"set": true`,
//! [`FRAME_SET`]): the newest the node has, or with `"before": N` the
//! newest whose checkpoint is below block N (a joiner that stops at a
//! block the operator named needs a set from before it).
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
//! only when fewer than [`OUTBOX`] wait to be written to its socket, the
//! one being written among them (`psinode_http::websocket::LogStream`).
//! A joiner that does not read holds at most `QUEUE + OUTBOX + 2`
//! messages of the node's memory (10: the queue, the outbox, the message
//! the thread waits to put on the queue, and one the connection took
//! from the queue when its outbox was full) and one thread that sleeps;
//! nothing else of the node waits for it.

use psibase::{BlockHeader, Checksum256};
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
/// The first byte of the message that begins a stream from a delta set
/// (the joiner asked with `"set": true` and the node has a set). Then 4
/// bytes: the checkpoint; 32: the set id; 4 and that many: the set's
/// directory block; the rest: the state of the node's merge at that
/// checkpoint as text (`state_delta_set::Schedule::to_text`: the kinds of
/// the set's deltas and the merges that are decided, which the joiner
/// needs to go on merging). Unattested: the joiner takes the id on the
/// node's word.
pub const FRAME_SET: u8 = 3;
/// The first byte of a message with a piece of a delta of the set. Then
/// 4 bytes: the entry's place in the set; 4: the chunk's place in the
/// delta's file; the rest: the chunk, 1 MiB or less (only an entry's last
/// is less). Entries in order, chunks in order.
pub const FRAME_CHUNK: u8 = 4;

/// Messages a reader's thread has read ahead of its connection.
pub const QUEUE: usize = 4;
/// Messages a reader's connection holds that are not written yet.
pub const OUTBOX: usize = 4;

/// One delta's message, taken apart.
pub struct DeltaFrame<'a> {
    pub block_num: u32,
    pub reference: psibase::StateDeltaRef,
    pub next_header: BlockHeader,
    /// P: the id of the next block, of the header's bytes as the message
    /// has them (not of the header packed again).
    pub next_id: Checksum256,
    pub delta: &'a [u8],
}

pub fn delta_frame(
    block_num: u32,
    next_header: &BlockHeader,
    delta: &[u8],
) -> Result<Vec<u8>, String> {
    let Some(reference) = next_header.previousDelta else {
        return Err(format!(
            "the header of block {} names no state delta",
            next_header.blockNum
        ));
    };
    // (the bytes the next block's id is the hash of: header-v2.md, L1)
    let header = psibase::header_without_auth_code(&psio::to_pssz(next_header))
        .map_err(|e| e.to_string())?
        .into_owned();
    let mut frame = Vec::with_capacity(49 + header.len() + delta.len());
    frame.push(FRAME_DELTA);
    frame.extend_from_slice(&block_num.to_le_bytes());
    frame.extend_from_slice(&reference.id[..]);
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
    let next_header: BlockHeader = psibase::exact_pssz(&rest[..header_len])
        .map_err(|e| format!("the header of block {}: {e}", block_num.wrapping_add(1)))?;
    let next_id = psibase::packed_header_block_id(&rest[..header_len])
        .map_err(|e| format!("the header of block {}: {e}", block_num.wrapping_add(1)))?;
    Ok(DeltaFrame {
        block_num,
        reference: psibase::StateDeltaRef { id, size },
        next_header,
        next_id,
        delta: &rest[header_len..],
    })
}

/// What a joiner asks for: its one text message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// The last block whose state the joiner has; 1 with no state.
    pub after: u32,
    /// That block's id.
    pub id: Option<Checksum256>,
    /// A delta set first, if the node has one. Only with no state.
    pub set: bool,
    /// With `set`: the newest set whose checkpoint is below this block,
    /// not the newest of all.
    pub before: Option<u32>,
}

impl Request {
    pub fn from_text(text: &str) -> Result<Request, String> {
        use psio::json::{IJson, JsonValue};
        let json =
            psio::json::decode::<IJson, JsonValue>(text).map_err(|_| "not JSON".to_string())?;
        let number = |name: &str| -> Result<Option<u32>, String> {
            match json.find(name) {
                Some(value) => value
                    .as_number()
                    .and_then(|n| n.as_u64())
                    .and_then(|n| u32::try_from(n).ok())
                    .map(Some)
                    .ok_or(format!("{name}: not a block number")),
                None => Ok(None),
            }
        };
        let after = number("after")?.ok_or("after: not a block number")?;
        let id = match json.find("id") {
            Some(text) => Some(
                text.as_str()
                    .and_then(|text| psio::hex::from_hex(text).ok())
                    .and_then(|bytes| Checksum256::try_from(bytes).ok())
                    .ok_or("id: not a block id")?,
            ),
            None => None,
        };
        let set = json
            .find("set")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false);
        if set && after != 1 {
            return Err("set: only a joiner with no state is given a set".to_string());
        }
        let before = number("before")?;
        if before.is_some() && !set {
            return Err("before: only with set".to_string());
        }
        Ok(Request {
            after,
            id,
            set,
            before,
        })
    }

    pub fn to_text(&self) -> String {
        let mut text = format!("{{\"after\":{}", self.after);
        if let Some(id) = &self.id {
            text += &format!(",\"id\":\"{}\"", psio::hex::to_hex(id));
        }
        if self.set {
            text += ",\"set\":true";
        }
        if let Some(before) = self.before {
            text += &format!(",\"before\":{before}");
        }
        text + "}"
    }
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
    let (open, configure, deliver, close) =
        (readers.clone(), readers.clone(), readers.clone(), readers);
    Arc::new(LogStream {
        open: Box::new(move |id, wake| {
            locked(&open).insert(
                id,
                Reader {
                    wake: Arc::from(wake),
                    frames: None,
                    held: None,
                },
            );
        }),
        configure: Box::new(move |id, text| {
            let request = Request::from_text(text)?;
            let mut readers = locked(&configure);
            let Some(reader) = readers.get_mut(&id) else {
                return Err("no such reader".to_string());
            };
            if reader.frames.is_some() {
                return Err("the stream has begun".to_string());
            }
            let (sender, receiver) = sync_channel(QUEUE);
            reader.frames = Some(receiver);
            let (database, directory, wake) =
                (database.clone(), directory.clone(), reader.wake.clone());
            std::thread::Builder::new()
                .name("state-delta-stream".to_string())
                .spawn(move || source(database, directory, request, sender, wake))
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
    format!(
        "{{\"threads\":{},\"read\":{}}}",
        THREADS.load(Ordering::Relaxed),
        READ.load(Ordering::Relaxed)
    )
    .into_bytes()
}

/// A reader's thread: the messages of the blocks after `after`.
fn source(
    database: SharedDatabaseRef,
    directory: PathBuf,
    request: Request,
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
    // (waits while the queue is full; false: the reader is gone)
    let put = |frame: Vec<u8>| {
        let sent = frames.send(frame).is_ok();
        wake();
        sent
    };
    match database.attach() {
        Ok(shared) => serve(
            &shared,
            &directory,
            &request,
            &put,
            std::time::Duration::from_secs(30),
        ),
        Err(e) => {
            let mut frame = vec![FRAME_ERROR];
            frame.extend_from_slice(e.to_string().as_bytes());
            put(frame);
        }
    }
}

/// Every message of the stream a joiner that sent `request` is given, in
/// order, each handed to `put` (`false`: the joiner is gone). `shared`:
/// a handle of the calling thread on the node's database. `directory`:
/// where the node keeps its deltas. `head_wait`: how long the delta of a
/// set's last block is waited for when that block is the node's head.
pub fn serve(
    shared: &psinode_native::db::SharedDatabase,
    directory: &std::path::Path,
    request: &Request,
    put: &dyn Fn(Vec<u8>) -> bool,
    head_wait: std::time::Duration,
) {
    let Request {
        after,
        id,
        set: from_set,
        before,
    } = *request;
    let fail = |reason: String| {
        let mut frame = vec![FRAME_ERROR];
        frame.extend_from_slice(reason.as_bytes());
        put(frame);
    };
    let mut number = match after.checked_add(1) {
        Some(number) if number >= 2 => number,
        _ => return fail("after: not a block number".to_string()),
    };
    // What this stream gives is not removed while it gives it
    // (`state_delta_prune.rs`): the blocks' deltas from here on, and the
    // set, which `send_set` holds for itself.
    use psinode_native::state_delta_prune::{lease, Lease};
    let held = lease(
        directory,
        Lease {
            set: None,
            from_block: number,
        },
    );
    let mut first = true;
    // The set first, if it is asked for and there is one: its block, then
    // every delta it names, a chunk a message, read from the files. The
    // stream of block deltas then begins at the checkpoint's own (which
    // the joiner keeps and does not apply).
    // The delta of the set's last block must follow the set: the joiner
    // has to name it when it runs the next block. If that block is the
    // node's head, no header names its delta yet: the stream waits for
    // the next block (30 s at most).
    let mut keep: Option<u32> = None;
    let mut waited = 0;
    if from_set {
        match send_set(directory, before, put) {
            Ok(Some((checkpoint, set_held))) => {
                number = checkpoint;
                first = false;
                keep = Some(checkpoint);
                held.moved_to(Lease {
                    set: None,
                    from_block: checkpoint,
                });
                drop(set_held);
            }
            Ok(None) => {}
            Err(Some(reason)) => return fail(reason),
            Err(None) => return,
        }
    }
    loop {
        // A run of blocks with one read of the head: the blocks made since
        // the run before are seen.
        let reading = Database::new(shared.clone(), shared.get_head());
        let session = match reading.start_read() {
            Ok(session) => session,
            Err(e) => return fail(e.to_string()),
        };
        // (rows of the block log are stored blocks: the header is read, nothing inflated)
        let header_of = |n: u32| reading.get_block_header(n);
        let mut sent = 0;
        while sent < 256 {
            if first {
                first = false;
                match (header_of(number), id, after >= 2) {
                    (Err(e), ..) => return fail(e.to_string()),
                    (Ok(Some(header)), Some(id), true) if header.previous != id => {
                        return fail(format!(
                            "block {after} of this node's chain is not the block the joiner is at"
                        ));
                    }
                    (Ok(Some(_)), None, true) => {
                        return fail("id: the joiner's block has none".to_string())
                    }
                    _ => {}
                }
            }
            let next = match number.checked_add(1).map(header_of) {
                Some(Ok(Some(header))) => header,
                Some(Err(e)) => return fail(e.to_string()),
                _ => break,
            };
            // (the id of the block is what the next header builds on)
            let delta = match state_deltas::read_stored(directory, &next.previous) {
                Ok(Some(delta)) => delta,
                Ok(None) => {
                    return fail(format!(
                        "this node does not have the state delta of block {number}"
                    ))
                }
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
        if sent == 0 && keep == Some(number) && waited < head_wait.as_millis() / 100 {
            waited += 1;
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }
        if sent == 0 {
            let mut frame = vec![FRAME_END];
            frame.extend_from_slice(&(number - 1).to_le_bytes());
            put(frame);
            return;
        }
    }
}

/// The set of the node's last finished checkpoint, from the merge
/// thread's files (they are whole when they are named, and nothing here
/// waits for that thread). `Ok(None)`: the node has no set yet.
/// `Err(None)`: the reader is gone.
///
/// `before`: the newest set whose checkpoint is below that block, from the
/// schedules kept beside the sets (`state_delta_set::keep_schedule`);
/// a set an attested one has replaced is there for its grace time, and
/// for as long as a stream holds it: the stream holds the set it has
/// chosen and then looks whether it is still there (a removal takes the
/// schedule first), and chooses again if not. With the checkpoint, what
/// holds the set: the caller lets go of it when it holds the blocks'
/// deltas from the checkpoint on.
fn send_set(
    directory: &std::path::Path,
    before: Option<u32>,
    put: &dyn Fn(Vec<u8>) -> bool,
) -> Result<Option<(u32, psinode_native::state_delta_prune::LeaseGuard)>, Option<String>> {
    use psinode_native::state_delta_merger::{merged_directory, sets_directory, state_file};
    use psinode_native::state_delta_prune::{lease, Lease};
    use psinode_native::state_delta_set::schedule_file;
    use psinode_native::state_delta_set::{
        file_of, schedule_before, set_directory, set_id, Schedule,
    };
    use std::io::Read;
    let sets = sets_directory(directory);
    let mut tries = 0;
    let (schedule, checkpoint, held) = loop {
        let schedule = match before {
            Some(before) => match schedule_before(&sets, before) {
                Some(schedule) => schedule,
                // (a node that has made no set yet gives the blocks' deltas alone)
                None if schedule_before(&sets, u32::MAX).is_none() => return Ok(None),
                None => {
                    // Whether this node removed sets (since it started:
                    // the pruner's count), or never had one that old.
                    let removed = psinode_native::state_delta_prune::shared(directory)
                        .lock()
                        .map(|shared| shared.held.removed_files)
                        .unwrap_or(0);
                    let oldest = psinode_native::state_delta_prune::kept_schedules(&sets)
                        .keys()
                        .next()
                        .copied();
                    return Err(Some(match (removed, oldest) {
                        (0, Some(oldest)) => format!(
                            "this node has no delta set below block {before}: its oldest is the one at block {oldest}, and it has removed none since it started. There is no older set to join from here"
                        ),
                        _ => format!(
                            "this node's delta sets below block {before} have been removed: a newer set is attested and has replaced them"
                        ),
                    }));
                }
            },
            None => {
                let Ok(text) = std::fs::read_to_string(state_file(directory)) else {
                    return Ok(None);
                };
                // (the lines about merges that are done before their place are the node's own)
                Schedule::from_text(&text, |_| Some(())).map_err(Some)?
            }
        };
        let Some(checkpoint) = schedule.checkpoint else {
            return Ok(None);
        };
        let held = lease(
            directory,
            Lease {
                set: Some(checkpoint),
                from_block: checkpoint,
            },
        );
        if schedule_file(&sets, checkpoint).exists() {
            break (schedule, checkpoint, held);
        }
        tries += 1;
        if tries == 8 {
            return Err(Some(format!(
                "the delta set at block {checkpoint} has been removed"
            )));
        }
    };
    let block = set_directory(&schedule.entries);
    let mut frame = vec![FRAME_SET];
    frame.extend_from_slice(&checkpoint.to_le_bytes());
    frame.extend_from_slice(&set_id(&block)[..]);
    frame.extend_from_slice(&(block.len() as u32).to_le_bytes());
    frame.extend_from_slice(&block);
    frame.extend_from_slice(schedule.to_text().as_bytes());
    if !put(frame) {
        return Err(None);
    }
    let merged = merged_directory(directory);
    for (index, entry) in schedule.entries.iter().enumerate() {
        let path = file_of(&merged, &entry.made.reference.id);
        let fault = |e: std::io::Error| {
            Some(format!(
                "the delta of blocks {} to {}: {e}",
                entry.first, entry.last
            ))
        };
        let mut file = std::fs::File::open(&path).map_err(fault)?;
        let mut left = entry.made.reference.size;
        let mut chunk = 0u32;
        loop {
            let take = left.min(psinode_native::state_delta::CHUNK as u64) as usize;
            let mut frame = Vec::with_capacity(9 + take);
            frame.push(FRAME_CHUNK);
            frame.extend_from_slice(&(index as u32).to_le_bytes());
            frame.extend_from_slice(&chunk.to_le_bytes());
            frame.resize(9 + take, 0);
            file.read_exact(&mut frame[9..]).map_err(fault)?;
            if !put(frame) {
                return Err(None);
            }
            left -= take as u64;
            chunk += 1;
            if left == 0 {
                break;
            }
        }
    }
    Ok(Some((checkpoint, held)))
}
