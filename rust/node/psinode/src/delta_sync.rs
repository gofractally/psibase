//! Joining by state deltas (`doc/consensus/state-deltas.md`, section 5):
//! a database with no state, or one that stopped part way through this,
//! is brought to one block below a peer's head by fetching every block's
//! delta and applying it in native code. No service runs. The node then
//! starts on that database and runs blocks from there.
//!
//! Offered as the binary `psinode-rs-delta-sync` (`src/bin/`). What is
//! fetched comes from a node's `/native/admin/rs/state-delta/` (`http.rs`).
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
