//! `ws-relay`: sits between two nodes and records both directions.
//!
//! It listens on a unix socket. A node told to connect to that socket
//! (`POST /connect {"url": "<path>"}` to its `x-peers`) reaches the relay,
//! which opens the same request (`GET /p2p`, same `Host`, same
//! `Authorization`) on the target node's socket and then copies every
//! WebSocket message both ways, recording each. Neither node can tell.
//!
//! Each accepted connection is one link of the recording.
//!
//! **Mutate mode** (`--corrupt KIND@N`, may be repeated): the first block
//! numbered `N` or more that the target sends (and, for `transaction`, that
//! has a transaction) is changed before it is passed on, once. What the
//! target sent is what is recorded; a note says what was changed. Kinds:
//!
//! * `signature`: one bit of the block's signature is flipped;
//! * `header`: the header's `time` is one second later (so the block has
//!   another id, which the signature is not of);
//! * `producer`: the header names a producer that does not exist;
//! * `transaction`: the last byte of the last action's data of the last
//!   transaction is changed; the header, and so the id and the signature,
//!   are as they were. The block is the first with two or more
//!   transactions (a block of this chain always holds the one that
//!   `transact` runs at its start; the last of two or more is a user's);
//! * `startblock`: the same change to the last transaction of the first
//!   block numbered `N` or more, whatever it is.
//!
//! A block is changed in the form it is sent in: as a `BlockMessage`, or
//! in parts (`BlockPartsMessage`), which is what two nodes that both ask
//! for parts send each other.
//!
//! `--corrupt part@N` and `--corrupt snapsig@0` (T26) change a snapshot
//! transfer once: one bit of a row of the N-th `SnapshotPartMessage` the
//! target sends (counted from 0), one bit of the first signature of the
//! `SnapshotVerifyMessage`.
//!
//! `--corrupt aux@N` is different: it is not a corruption of one block but
//! a standing rewrite, for showing what a node accepts as a proof of
//! irreversibility. From block `N` on, in every block that carries a
//! `BlockConfirm` (`auxConsensusData` under BFT), every commit of the proof
//! is replaced by a copy of its first commit (so the proof holds the
//! signature of one producer, as many times as it held signatures), and the
//! bare `PrepareMessage`s and `CommitMessage`s the target sends are not
//! passed on (so the proofs are the receiver's only source of commits).

use anyhow::{anyhow, Result};
use psinode_difftest::capture::{Dir, Kind, Writer};
use psinode_difftest::ws;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{Request, Response};

type Recorder = Arc<Mutex<Writer<std::io::BufWriter<std::fs::File>>>>;

/// A corruption that has not been applied yet.
#[derive(Debug, Clone)]
struct Corruption {
    kind: String,
    block: u32,
}

type Corruptions = Arc<Mutex<Vec<Corruption>>>;

/// What to do with a frame from the target.
enum Verdict {
    Pass,
    Drop(String),
    Replace(Vec<u8>, String),
}

/// The block a frame carries, and whether it came in parts
/// (`BlockPartsMessage`, doc/consensus/block-sections.md, section 12:
/// what nodes that both ask for parts send in place of a `BlockMessage`).
fn block_of(message: &psinode_net::Message) -> Option<(psibase::SignedBlock, bool)> {
    match message {
        psinode_net::Message::Block(message) => Some((message.block.decode().ok()?, false)),
        psinode_net::Message::BlockParts(message) => Some((
            psibase::SignedBlock {
                block: psibase::from_stored(&message.block).ok()?,
                signature: message.signature.clone(),
                auxConsensusData: message.auxConsensusData.clone(),
            },
            true,
        )),
        _ => None,
    }
}

/// The frame of a changed block, in the form the block came in.
fn frame_of(signed: psibase::SignedBlock, parts: bool) -> Vec<u8> {
    use psinode_net::{BlockMessage, BlockPartsMessage, Message};
    if parts {
        Message::BlockParts(BlockPartsMessage {
            block: psibase::to_stored(&signed.block),
            signature: signed.signature,
            auxConsensusData: signed.auxConsensusData,
        })
        .encode()
    } else {
        Message::Block(BlockMessage {
            block: psio::pssz::Nested::unchecked(psio::to_pssz(&signed)),
        })
        .encode()
    }
}

/// The standing rewrite `aux@N`.
fn rewrite_aux(frame: &[u8], from: u32) -> Verdict {
    use psinode_net::{BlockConfirm, Frame, Message};
    match psinode_net::decode_frame(frame) {
        Ok(Frame::Native(Message::Prepare(_))) => Verdict::Drop("prepare not passed on".into()),
        Ok(Frame::Native(Message::Commit(_))) => Verdict::Drop("commit not passed on".into()),
        Ok(Frame::Native(message @ (Message::Block(_) | Message::BlockParts(_)))) => {
            let Some((mut signed, parts)) = block_of(&message) else {
                return Verdict::Pass;
            };
            let num = signed.block.header.blockNum;
            let Some(aux) = &signed.auxConsensusData else {
                return Verdict::Pass;
            };
            if num < from {
                return Verdict::Pass;
            }
            let Ok(mut confirm) = psio::from_pssz::<BlockConfirm>(aux) else {
                return Verdict::Pass;
            };
            let before = confirm.commits.len();
            let Some(first) = confirm.commits.first().cloned() else {
                return Verdict::Pass;
            };
            for commit in &mut confirm.commits {
                *commit = first.clone();
            }
            if let Some(next) = &mut confirm.nextCommits {
                if let Some(first) = next.first().cloned() {
                    for commit in next.iter_mut() {
                        *commit = first.clone();
                    }
                }
            }
            signed.auxConsensusData = Some(psio::to_pssz(&confirm));
            let what = format!(
                "aux rewritten in block {num}: proof of block {}: {before} commits, all now the commit of {}",
                confirm.blockNum, first.producer
            );
            Verdict::Replace(frame_of(signed, parts), what)
        }
        _ => Verdict::Pass,
    }
}

/// Applies the first pending corruption that fits this frame. Returns the
/// changed frame and what was done.
fn corrupt(frame: &[u8], pending: &Corruptions) -> Verdict {
    let aux = pending
        .lock()
        .unwrap()
        .iter()
        .find(|c| c.kind == "aux")
        .map(|c| c.block);
    if let Some(from) = aux {
        return rewrite_aux(frame, from);
    }
    match corrupt_once(frame, pending) {
        Some((frame, what)) => Verdict::Replace(frame, what),
        None => Verdict::Pass,
    }
}

fn corrupt_once(frame: &[u8], pending: &Corruptions) -> Option<(Vec<u8>, String)> {
    use psinode_net::{Frame, Message};
    let mut pending = pending.lock().unwrap();
    if pending.is_empty() {
        return None;
    }
    let decoded = psinode_net::decode_frame(frame);
    // Snapshot transfer (T26). `part@N`: one bit of a row of the N-th
    // snapshot part the target sends (counted from 0), once. `snapsig@0`:
    // one bit of the first signature of the snapshot verify message, once.
    if let Ok(Frame::Native(Message::SnapshotPart(part))) = &decoded {
        let index = pending.iter().position(|c| c.kind == "part")?;
        if pending[index].block > 0 {
            pending[index].block -= 1;
            return None;
        }
        let mut part = part.clone();
        let row = part.rows.iter_mut().find(|row| !row.value.is_empty())?;
        let key = psio::hex::to_hex(&row.key);
        *row.value.last_mut()? ^= 1;
        pending.remove(index);
        let what = format!(
            "corrupted snapshot part: db {} [{},{}): one bit of the row with key {key}",
            part.db,
            psio::hex::to_hex(&part.lowKey),
            psio::hex::to_hex(&part.highKey)
        );
        return Some((Message::SnapshotPart(part).encode(), what));
    }
    if let Ok(Frame::Native(Message::SnapshotVerify(verify))) = &decoded {
        let index = pending.iter().position(|c| c.kind == "snapsig")?;
        let mut verify = verify.clone();
        let signature = verify.signatures.first_mut()?;
        let account = signature.account;
        *signature.rawData.last_mut()? ^= 1;
        pending.remove(index);
        let what = format!("corrupted snapshot verify: one bit of the signature of {account}");
        return Some((Message::SnapshotVerify(verify).encode(), what));
    }
    let Ok(Frame::Native(message)) = decoded else {
        return None;
    };
    let (mut signed, parts) = block_of(&message)?;
    let num = signed.block.header.blockNum;
    let index = pending.iter().position(|c| {
        num >= c.block
            && match c.kind.as_str() {
                "part" | "snapsig" => false,
                "transaction" => signed.block.transactions.len() >= 2,
                "startblock" => !signed.block.transactions.is_empty(),
                _ => true,
            }
    })?;
    let kind = pending[index].kind.clone();
    let id_before = psibase::block_id(&signed.block.header);
    match kind.as_str() {
        "signature" => match signed.signature.last_mut() {
            Some(byte) => *byte ^= 1,
            None => signed.signature.push(1),
        },
        "header" => {
            signed.block.header.time =
                psibase::TimePointUSec::from_ticks(signed.block.header.time.ticks() + 1_000_000)
        }
        "producer" => signed.block.header.producer = "nosuchprod".parse().expect("a name"),
        "transaction" | "startblock" => {
            let trx = signed.block.transactions.last_mut()?;
            let mut inner: psibase::Transaction = trx.decode().ok()?;
            let action = inner.actions.last_mut()?;
            match action.rawData.last_mut() {
                Some(byte) => *byte ^= 1,
                None => action.rawData.push(1),
            }
            *trx = psio::pssz::Nested::unchecked(psio::to_pssz(&inner));
        }
        _ => return None,
    }
    pending.remove(index);
    let id_after = psibase::block_id(&signed.block.header);
    let what = format!(
        "corrupted block {num}: {kind}; id {} -> {}",
        psio::hex::to_hex(id_before),
        psio::hex::to_hex(id_after)
    );
    Some((frame_of(signed, parts), what))
}

fn usage() -> ! {
    eprintln!(
        "usage: ws-relay --listen PATH --target PATH --out FILE [--seconds N] [--corrupt KIND@N ...]\n\
         \n\
         --listen   the unix socket to accept connections on (created)\n\
         --target   the unix socket of the node to forward to\n\
         --out      the recording to write\n\
         --seconds  exit after this long (default 600)\n\
         --corrupt  change the first block numbered N or more that the target sends, once:\n\
         \x20          signature@N, header@N, producer@N, transaction@N, startblock@N\n\
         \x20          aux@N: from block N on, every irreversibility proof holds one\n\
         \x20          producer's commit repeated, and bare prepares and commits are dropped\n\
         \x20          part@N: one bit of a row of the N-th snapshot part (from 0), once\n\
         \x20          snapsig@0: one bit of the first signature of a snapshot, once"
    );
    std::process::exit(2)
}

fn relay(
    downstream: UnixStream,
    target: PathBuf,
    link: u8,
    recorder: Recorder,
    deadline: Instant,
    corruptions: Corruptions,
) -> Result<()> {
    downstream.set_read_timeout(Some(Duration::from_secs(30)))?;
    downstream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut host = String::new();
    let mut path = String::new();
    let mut authorization = None;
    // The callback's type is tungstenite's: its error is an HTTP response.
    #[allow(clippy::result_large_err)]
    let callback = |request: &Request, response: Response| {
        path = request
            .uri()
            .path_and_query()
            .map(|p| p.as_str().to_string())
            .unwrap_or_else(|| "/".to_string());
        if let Some(h) = request.headers().get("host").and_then(|h| h.to_str().ok()) {
            host = h.to_string();
        }
        authorization = request
            .headers()
            .get("authorization")
            .and_then(|h| h.to_str().ok())
            .map(|h| h.to_string());
        Ok(response)
    };
    let mut down = tungstenite::accept_hdr_with_config(downstream, callback, Some(ws::config()))
        .map_err(|e| anyhow!("accept: {}", e))?;
    recorder
        .lock()
        .unwrap()
        .note(link, &format!("open {} host {}", path, host))?;

    let upstream = UnixStream::connect(&target)?;
    upstream.set_read_timeout(Some(Duration::from_secs(30)))?;
    upstream.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut request =
        tungstenite::ClientRequestBuilder::new(format!("ws://{}{}", host, path).parse()?);
    if let Some(value) = authorization {
        request = request.with_header("Authorization", value);
    }
    let (mut up, _) =
        tungstenite::client::client_with_config(request, upstream, Some(ws::config()))
            .map_err(|e| anyhow!("handshake with {}: {}", target.display(), e))?;

    let poll = Duration::from_millis(2);
    let mut result = Ok(());
    'pump: while Instant::now() < deadline {
        for dir in [Dir::ToServer, Dir::ToClient] {
            let (from, to) = match dir {
                Dir::ToServer => (&mut down, &mut up),
                Dir::ToClient => (&mut up, &mut down),
            };
            // Drain what is ready from this side before turning round.
            loop {
                let message = match ws::read_timeout(from, poll) {
                    Ok(Some(message)) => message,
                    Ok(None) => break,
                    Err(e) => {
                        recorder
                            .lock()
                            .unwrap()
                            .note(link, &format!("closed by {:?} side: {}", dir, e))?;
                        break 'pump;
                    }
                };
                match message {
                    tungstenite::Message::Binary(data) => {
                        recorder
                            .lock()
                            .unwrap()
                            .write(Kind::Binary, link, dir, &data)?;
                        let verdict = match dir {
                            Dir::ToClient => corrupt(&data, &corruptions),
                            Dir::ToServer => Verdict::Pass,
                        };
                        match verdict {
                            Verdict::Replace(frame, what) => {
                                recorder.lock().unwrap().note(link, &what)?;
                                eprintln!("ws-relay link {}: {}", link, what);
                                to.send(tungstenite::Message::Binary(frame.into()))?;
                            }
                            Verdict::Drop(what) => {
                                recorder.lock().unwrap().note(link, &what)?;
                            }
                            Verdict::Pass => to.send(tungstenite::Message::Binary(data))?,
                        }
                    }
                    tungstenite::Message::Text(text) => {
                        recorder
                            .lock()
                            .unwrap()
                            .write(Kind::Text, link, dir, text.as_bytes())?;
                        to.send(tungstenite::Message::Text(text))?;
                    }
                    tungstenite::Message::Close(frame) => {
                        recorder.lock().unwrap().note(
                            link,
                            &format!("close frame from {:?} side: {:?}", dir, frame),
                        )?;
                        result = Ok(());
                        break 'pump;
                    }
                    // Pings are answered by each end of each connection.
                    _ => {}
                }
            }
        }
    }
    let _ = down.close(None);
    let _ = up.close(None);
    result
}

fn main() -> Result<()> {
    let mut listen = PathBuf::new();
    let mut target = PathBuf::new();
    let mut out = PathBuf::new();
    let mut seconds = 600u64;
    let mut corruptions = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "--listen" => listen = value().into(),
            "--target" => target = value().into(),
            "--out" => out = value().into(),
            "--seconds" => seconds = value().parse().unwrap_or_else(|_| usage()),
            "--corrupt" => {
                let spec = value();
                let Some((kind, block)) = spec.split_once('@') else {
                    usage()
                };
                if ![
                    "signature",
                    "header",
                    "producer",
                    "transaction",
                    "startblock",
                    "aux",
                    "part",
                    "snapsig",
                ]
                .contains(&kind)
                {
                    usage();
                }
                corruptions.push(Corruption {
                    kind: kind.to_string(),
                    block: block.parse().unwrap_or_else(|_| usage()),
                });
            }
            _ => usage(),
        }
    }
    if listen.as_os_str().is_empty() || target.as_os_str().is_empty() || out.as_os_str().is_empty()
    {
        usage();
    }
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let _ = std::fs::remove_file(&listen);
    let listener = UnixListener::bind(&listen)?;
    listener.set_nonblocking(true)?;
    let recorder: Recorder = Arc::new(Mutex::new(Writer::new(std::io::BufWriter::new(
        std::fs::File::create(&out)?,
    ))?));
    recorder.lock().unwrap().note(
        0,
        &format!("ws-relay {} -> {}", listen.display(), target.display()),
    )?;
    let corruptions: Corruptions = Arc::new(Mutex::new(corruptions));
    let next_link = AtomicU8::new(0);
    let mut workers = Vec::new();
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                let link = next_link.fetch_add(1, Ordering::SeqCst);
                let target = target.clone();
                let recorder = recorder.clone();
                let corruptions = corruptions.clone();
                workers.push(std::thread::spawn(move || {
                    if let Err(e) = relay(
                        stream,
                        target,
                        link,
                        recorder.clone(),
                        deadline,
                        corruptions,
                    ) {
                        let _ = recorder
                            .lock()
                            .unwrap()
                            .note(link, &format!("relay error: {}", e));
                        eprintln!("ws-relay link {}: {}", link, e);
                    }
                }));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e.into()),
        }
    }
    for worker in workers {
        let _ = worker.join();
    }
    let _ = std::fs::remove_file(&listen);
    Ok(())
}
