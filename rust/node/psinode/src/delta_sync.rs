//! Joining by state deltas (`doc/consensus/state-deltas.md`, section 5):
//! a database with no state, or one that stopped part way through this,
//! is brought to one block below a peer's head by taking every block's
//! delta from the peer and applying it in native code. No service runs.
//! The node then starts on that database and runs blocks from there.
//!
//! Offered as the binary `psinode-rs-delta-sync` (`src/bin/`). The deltas
//! come over the node's stream ([`delta_sync_stream`], `delta_stream.rs`);
//! [`delta_sync`] asks for each with a request of its own
//! (`/native/admin/rs/state-delta/`, `http.rs`) and is kept to measure
//! the stream against.
//!
//! What is checked: the headers link to each other by hash, up to the
//! trusted head if one is given; each delta is the one the next header
//! names; the state after each delta is the state of the block that
//! header builds on (`state_deltas::apply_block_delta`). What is not: the
//! producers' signatures on the headers (light validation). Without a
//! trusted head the chain is the peer's word.

use psibase::{BlockHeader, BlockNum, Checksum256, StatusRow};
use psinode_native::db::{Database, SharedDatabase};
use psinode_native::state_deltas;
use psinode_native::system_context::SystemContext;
use psinode_native::vm_engine::WasmCache;
use psinode_storage::{DatabaseConfig, OpenMode};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// What a sync did.
#[derive(Debug, Clone, Default)]
pub struct Synced {
    /// The head before, if there was one, and after.
    pub from: Option<BlockNum>,
    pub head: Option<(BlockNum, Checksum256)>,
    pub deltas: u64,
    pub delta_bytes: u64,
    /// Records applied, by kind: put, remove, part.
    pub records: [u64; 3],
    pub fetching: Duration,
    pub applying: Duration,
}

/// Fetches what follows [`crate::http::STATE_DELTA_TARGET`]. `None`: the
/// peer does not have it.
pub type Fetch<'a> = &'a mut dyn FnMut(&str) -> Result<Option<Vec<u8>>, String>;

pub fn delta_sync(
    database: &Path,
    fetch: Fetch<'_>,
    trusted_head: Option<Checksum256>,
    notes: &mut Vec<String>,
) -> Result<Synced, String> {
    std::fs::create_dir_all(database).map_err(|e| format!("{}: {e}", database.display()))?;
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let shared = SharedDatabase::open(database, &config, OpenMode::Resize)
        .map_err(|e| format!("{}: {e}", database.display()))?;
    // (a system context to name the store; nothing is ever executed in it)
    let wasm_cache = WasmCache::new(1, None).map_err(|e| e.to_string())?;
    let system_context = Rc::new(SystemContext::new(shared.clone(), wasm_cache));
    let writer = shared.create_writer();
    let store = state_deltas::directory_of(&shared.directory());

    let local_head = {
        let db = Database::new(shared.clone(), shared.get_head());
        let _reading = db.start_read().map_err(|e| e.to_string())?;
        db.kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
            .map_err(|e| e.to_string())?
            .and_then(|status| status.head)
    };
    let mut result = Synced { from: local_head.as_ref().map(|head| head.header.blockNum), ..Default::default() };
    let first = result.from.map_or(2, |n| n + 1);

    // The headers: of block first + 1 and on, each linked to the one before.
    let started = Instant::now();
    let mut headers: Vec<BlockHeader> = Vec::new();
    let mut found_trusted = false;
    loop {
        let number = first + headers.len() as u32;
        let Some(bytes) = fetch(&format!("{number}/next-header"))? else {
            break;
        };
        let header: BlockHeader =
            psio::from_pssz(&bytes).map_err(|e| format!("the header of block {}: {e}", number + 1))?;
        if header.blockNum != number + 1 {
            return Err(format!("asked for the header of block {}, given that of block {}", number + 1, header.blockNum));
        }
        if let Some(before) = headers.last() {
            if psibase::block_id(before) != header.previous {
                return Err(format!("the header of block {} does not build on the header of block {}", header.blockNum, number));
            }
        } else if let Some(head) = &local_head {
            if head.blockId != header.previous {
                return Err(format!("the peer's block {} does not build on this database's head", header.blockNum));
            }
        }
        let is_trusted = trusted_head.is_some_and(|id| id == psibase::block_id(&header));
        headers.push(header);
        if is_trusted {
            found_trusted = true;
            break;
        }
    }
    match trusted_head {
        Some(id) if !found_trusted => {
            return Err(format!("the peer's chain does not reach the trusted block {}", psio::hex::to_hex(&id)));
        }
        Some(_) => {}
        None => notes.push(
            "no trusted head was given: the headers are linked to each other and taken on the peer's word".to_string(),
        ),
    }
    result.fetching += started.elapsed();

    let mut head = None;
    for (i, next) in headers.iter().enumerate() {
        let number = first + i as u32;
        let started = Instant::now();
        let Some(bytes) = fetch(&number.to_string())? else {
            return Err(format!("the peer has the header of block {} and not the state delta of block {number}", number + 1));
        };
        result.fetching += started.elapsed();
        let started = Instant::now();
        let joined = state_deltas::apply_block_delta(&system_context, &writer, &bytes, next, Some(&store))
            .map_err(|e| format!("block {number}: {e}"))?;
        result.applying += started.elapsed();
        result.deltas += 1;
        result.delta_bytes += bytes.len() as u64;
        for (sum, n) in result.records.iter_mut().zip(joined.applied.records) {
            *sum += n;
        }
        head = Some(joined.head);
    }
    if let Some(head) = &head {
        state_deltas::finish_join(&system_context, &writer, head).map_err(|e| e.to_string())?;
    }
    result.head = head.or(local_head).map(|head| (head.header.blockNum, head.blockId));
    Ok(result)
}

/// How [`delta_sync_stream`] groups what it applies: the deltas received
/// are applied, and the state published, when this many wait or their
/// bytes reach this (and at the end of the stream).
#[derive(Debug, Clone, Copy)]
pub struct Batch {
    pub deltas: usize,
    pub bytes: usize,
}

impl Default for Batch {
    fn default() -> Batch {
        Batch { deltas: 64, bytes: 8 << 20 }
    }
}

trait Link: std::io::Read + std::io::Write {}
impl<T: std::io::Read + std::io::Write> Link for T {}

/// [`delta_sync`] over the stream of the node at `address` (`host:port`
/// of its HTTP listener, or the path of its unix socket;
/// `crate::delta_stream`): one WebSocket, every delta as it comes. Each
/// is checked and applied as [`delta_sync`] does, in groups ([`Batch`]):
/// a group is applied whole, with the move of the head, or not at all, so
/// a joiner that is stopped at any point goes on from its head when it is
/// run again.
///
/// Unlike [`delta_sync`] the headers are not all there before the first
/// delta is applied: a stream that does not reach `trusted_head` is found
/// out at its end, and the database then holds a state nobody vouched
/// for (the error says so).
///
/// `progress`: called after each group with the head and the deltas
/// applied so far.
pub fn delta_sync_stream(
    database: &Path,
    address: &str,
    host: &str,
    trusted_head: Option<Checksum256>,
    batch: Batch,
    notes: &mut Vec<String>,
    progress: &mut dyn FnMut(BlockNum, u64),
) -> Result<Synced, String> {
    use crate::delta_stream::{read_delta_frame, FRAME_DELTA, FRAME_END, FRAME_ERROR, STATE_DELTA_STREAM_TARGET};
    use psinode_http::tungstenite::{self, protocol::WebSocketConfig, Message};
    std::fs::create_dir_all(database).map_err(|e| format!("{}: {e}", database.display()))?;
    let config = DatabaseConfig::with_sizes(32 * 1024 * 1024);
    let shared = SharedDatabase::open(database, &config, OpenMode::Resize)
        .map_err(|e| format!("{}: {e}", database.display()))?;
    let wasm_cache = WasmCache::new(1, None).map_err(|e| e.to_string())?;
    let system_context = Rc::new(SystemContext::new(shared.clone(), wasm_cache));
    let writer = shared.create_writer();
    let store = state_deltas::directory_of(&shared.directory());
    let local_head = {
        let db = Database::new(shared.clone(), shared.get_head());
        let _reading = db.start_read().map_err(|e| e.to_string())?;
        db.kv_get::<StatusRow, _>(StatusRow::DB, &psibase::status_key())
            .map_err(|e| e.to_string())?
            .and_then(|status| status.head)
    };
    let mut result = Synced { from: local_head.as_ref().map(|head| head.header.blockNum), ..Default::default() };

    let error = |e: std::io::Error| format!("{address}: {e}");
    let link: Box<dyn Link> = if address.contains('/') {
        Box::new(std::os::unix::net::UnixStream::connect(address).map_err(error)?)
    } else {
        let link = std::net::TcpStream::connect(address).map_err(error)?;
        let _ = link.set_nodelay(true);
        Box::new(link)
    };
    // (a delta is one message; the largest is as large as the largest block's writes)
    let limits = WebSocketConfig::default().max_message_size(Some(1 << 30)).max_frame_size(Some(1 << 30));
    let (mut socket, _) =
        tungstenite::client::client_with_config(format!("ws://{host}{STATE_DELTA_STREAM_TARGET}"), link, Some(limits))
            .map_err(|e| format!("{address}: {e}"))?;
    let position = match &local_head {
        Some(head) => format!("{{\"after\":{},\"id\":\"{}\"}}", head.header.blockNum, psio::hex::to_hex(&head.blockId)),
        None => "{\"after\":1}".to_string(),
    };
    socket.send(Message::Text(position.into())).map_err(|e| format!("{address}: {e}"))?;

    let mut expected = result.from.map_or(2, |n| n + 1);
    // The id of the last header received: the next one builds on it.
    let mut last_header: Option<Checksum256> = None;
    let mut waiting: Vec<(Vec<u8>, BlockHeader)> = Vec::new();
    let mut waiting_bytes = 0usize;
    let mut head = None;
    let mut found_trusted = false;
    let mut failed: Option<String> = None;
    let mut since = Instant::now();
    let mut apply = |waiting: &mut Vec<(Vec<u8>, BlockHeader)>, result: &mut Synced| -> Result<(), String> {
        if waiting.is_empty() {
            return Ok(());
        }
        let started = Instant::now();
        let group: Vec<(&[u8], &BlockHeader)> = waiting.iter().map(|(bytes, header)| (&bytes[..], header)).collect();
        let first = group[0].1.blockNum - 1;
        let joined = state_deltas::apply_block_deltas(&system_context, &writer, &group, Some(&store))
            .map_err(|e| format!("blocks {first} to {}: {e}", first + group.len() as u32 - 1))?;
        result.applying += started.elapsed();
        result.deltas += group.len() as u64;
        for (sum, n) in result.records.iter_mut().zip(joined.applied.records) {
            *sum += n;
        }
        progress(joined.head.header.blockNum, result.deltas);
        head = Some(joined.head);
        waiting.clear();
        Ok(())
    };
    loop {
        let message = socket.read().map_err(|e| format!("{address}: the stream ended before its end: {e}"))?;
        let Message::Binary(frame) = message else {
            if let Message::Close(reason) = &message {
                return Err(format!(
                    "{address}: the node closed the stream{}",
                    reason.as_ref().map(|r| format!(": {}", r.reason)).unwrap_or_default()
                ));
            }
            continue;
        };
        match frame.first() {
            Some(&FRAME_DELTA) => {
                let delta = read_delta_frame(&frame)?;
                if delta.block_num != expected {
                    return Err(format!("the stream gave block {} where block {expected} comes", delta.block_num));
                }
                if delta.next_header.blockNum != expected + 1
                    || delta.next_header.previousDelta != Some(delta.reference)
                {
                    return Err(format!("block {expected}: the message's header does not name the message's delta"));
                }
                if last_header.is_some_and(|id| id != delta.next_header.previous) {
                    return Err(format!("the header of block {} does not build on the header of block {expected}", expected + 1));
                }
                let id = psibase::block_id(&delta.next_header);
                last_header = Some(id);
                result.delta_bytes += delta.delta.len() as u64;
                waiting_bytes += delta.delta.len();
                waiting.push((delta.delta.to_vec(), delta.next_header));
                expected += 1;
                found_trusted = trusted_head.is_some_and(|trusted| trusted == id);
                result.fetching += since.elapsed();
                if found_trusted || waiting.len() >= batch.deltas || waiting_bytes >= batch.bytes {
                    apply(&mut waiting, &mut result)?;
                    waiting_bytes = 0;
                }
                since = Instant::now();
                if found_trusted {
                    break;
                }
            }
            Some(&FRAME_END) => break,
            Some(&FRAME_ERROR) => {
                failed = Some(format!("{address}: {}", String::from_utf8_lossy(&frame[1..])));
                break;
            }
            _ => return Err(format!("{address}: not a message of the state delta stream")),
        }
    }
    result.fetching += since.elapsed();
    apply(&mut waiting, &mut result)?;
    drop(apply);
    let _ = socket.close(None);
    if let Some(head) = &head {
        state_deltas::finish_join(&system_context, &writer, head).map_err(|e| e.to_string())?;
    }
    result.head = head.or(local_head).map(|head| (head.header.blockNum, head.blockId));
    if let Some(e) = failed {
        return Err(e);
    }
    match trusted_head {
        Some(id) if !found_trusted && result.head.is_none_or(|(_, head)| head != id) => Err(format!(
            "the stream did not reach the trusted block {}: the state applied (to block {}) is the peer's word",
            psio::hex::to_hex(&id),
            result.head.map_or(0, |(n, _)| n)
        )),
        Some(_) => Ok(result),
        None => {
            notes.push("no trusted head was given: the headers are linked to each other and taken on the peer's word".to_string());
            Ok(result)
        }
    }
}

/// One `GET` of `target` from the HTTP listener at `address` (`host:port`,
/// or the path of a unix socket), with `Connection: close`. `None` for
/// 404.
pub fn http_get(address: &str, host: &str, target: &str) -> Result<Option<Vec<u8>>, String> {
    use std::io::{Read, Write};
    let error = |e: std::io::Error| format!("{address}: {e}");
    let request = format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    let mut stream: Box<dyn Read> = if address.contains('/') {
        let mut stream = std::os::unix::net::UnixStream::connect(address).map_err(error)?;
        stream.write_all(request.as_bytes()).map_err(error)?;
        Box::new(stream)
    } else {
        let mut stream = std::net::TcpStream::connect(address).map_err(error)?;
        stream.write_all(request.as_bytes()).map_err(error)?;
        Box::new(stream)
    };
    let mut response = Vec::new();
    stream.read_to_end(&mut response).map_err(error)?;
    let Some(end) = response.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err(format!("{address}: not an HTTP response"));
    };
    let head = String::from_utf8_lossy(&response[..end]).to_ascii_lowercase();
    let status = head.split_whitespace().nth(1).unwrap_or("");
    if head.contains("transfer-encoding: chunked") {
        return Err(format!("{address}{target}: a chunked response"));
    }
    match status {
        "200" => {
            let body = response.split_off(end + 4);
            if let Some(length) = head.lines().find_map(|line| line.strip_prefix("content-length:")) {
                if length.trim().parse::<usize>().ok() != Some(body.len()) {
                    return Err(format!("{address}{target}: the response was cut short"));
                }
            }
            Ok(Some(body))
        }
        "404" => Ok(None),
        other => Err(format!("{address}{target}: HTTP status {other}")),
    }
}
