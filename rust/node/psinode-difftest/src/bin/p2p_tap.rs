//! `p2p-tap`: a minimal peer that only listens.
//!
//! It opens a peer connection to a node the way another node would
//! (`GET /p2p` on the node's HTTP listener, WebSocket upgrade), sends an
//! `InitMessage` and one `HelloRequest` for "I have no chain" (zero id,
//! block number 1), and records every message the node sends: the hellos,
//! one `BlockMessage` per block from 2 to the head, then every new block
//! and state checksum for as long as it stays connected. It never answers,
//! so it never changes what the node does for other peers.
//!
//! The node must accept peers (`--p2p`).

use anyhow::{bail, Result};
use psinode_difftest::capture::{Dir, Kind, Writer};
use psinode_difftest::ws;
use psinode_net::{
    decode_frame, ExtendedBlockId, Frame, HelloRequest, InitMessage, Message, PROTOCOL_VERSION,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct Args {
    socket: PathBuf,
    out: PathBuf,
    host: String,
    seconds: u64,
    until_block: Option<u32>,
    linger: u64,
}

fn usage() -> ! {
    eprintln!(
        "usage: p2p-tap --socket PATH --out FILE [--host HOST] [--seconds N] [--until-block N] [--linger N]\n\
         \n\
         --socket       the node's unix socket\n\
         --out          the recording to write\n\
         --host         the Host header (default x-peers.psibase.localhost)\n\
         --seconds      stop after this long (default 60)\n\
         --until-block  stop once a block with this number has arrived\n\
         --linger       after --until-block, keep recording this many seconds (default 2)"
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut args = Args {
        socket: PathBuf::new(),
        out: PathBuf::new(),
        host: "x-peers.psibase.localhost".to_string(),
        seconds: 60,
        until_block: None,
        linger: 2,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "--socket" => args.socket = value().into(),
            "--out" => args.out = value().into(),
            "--host" => args.host = value(),
            "--seconds" => args.seconds = value().parse().unwrap_or_else(|_| usage()),
            "--until-block" => args.until_block = Some(value().parse().unwrap_or_else(|_| usage())),
            "--linger" => args.linger = value().parse().unwrap_or_else(|_| usage()),
            _ => usage(),
        }
    }
    if args.socket.as_os_str().is_empty() || args.out.as_os_str().is_empty() {
        usage();
    }
    args
}

fn main() -> Result<()> {
    let args = parse_args();
    let mut deadline = Instant::now() + Duration::from_secs(args.seconds);
    let mut socket = ws::connect_p2p(&args.socket, &args.host, "/p2p")?;
    let mut writer = Writer::new(std::io::BufWriter::new(std::fs::File::create(&args.out)?))?;
    writer.note(
        0,
        &format!("p2p-tap open {} host {}", args.socket.display(), args.host),
    )?;

    let init = Message::Init(InitMessage {
        version: PROTOCOL_VERSION,
        proofs: true,
        compressed: false,
    })
    .encode();
    // A node with no chain: block number 1, zero id.
    let hello = Message::Hello(HelloRequest {
        xid: ExtendedBlockId {
            _id: [0u8; 32].into(),
            _num: 1,
        },
        committed: true,
    })
    .encode();
    for frame in [init, hello] {
        writer.write(Kind::Binary, 0, Dir::ToServer, &frame)?;
        socket.send(tungstenite::Message::Binary(frame.into()))?;
    }

    let mut frames = 0u64;
    let mut blocks = 0u64;
    let mut head = 0u32;
    let mut reached = false;
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let message = match ws::read_timeout(
            &mut socket,
            (deadline - now).min(Duration::from_millis(200)),
        ) {
            Ok(Some(message)) => message,
            Ok(None) => continue,
            Err(e) => {
                writer.note(0, &format!("closed: {}", e))?;
                break;
            }
        };
        let (kind, payload): (Kind, Vec<u8>) = match message {
            tungstenite::Message::Binary(data) => (Kind::Binary, data.to_vec()),
            tungstenite::Message::Text(text) => (Kind::Text, text.as_bytes().to_vec()),
            tungstenite::Message::Close(frame) => {
                writer.note(0, &format!("close frame: {:?}", frame))?;
                break;
            }
            _ => continue,
        };
        writer.write(kind, 0, Dir::ToClient, &payload)?;
        frames += 1;
        if let Ok(Frame::Native(Message::Block(block))) = decode_frame(&payload) {
            blocks += 1;
            if let Ok(signed) = block.block.decode() {
                head = signed.block.header.blockNum;
                if !reached && matches!(args.until_block, Some(n) if head >= n) {
                    reached = true;
                    deadline = deadline.min(Instant::now() + Duration::from_secs(args.linger));
                }
            }
        }
    }
    writer.note(0, "p2p-tap done")?;
    let _ = socket.close(None);
    writer.finish()?;
    eprintln!(
        "p2p-tap: {} messages, {} blocks, last block {}",
        frames, blocks, head
    );
    if let Some(n) = args.until_block {
        if !reached {
            bail!("block {} did not arrive (last block {})", n, head);
        }
    }
    Ok(())
}
