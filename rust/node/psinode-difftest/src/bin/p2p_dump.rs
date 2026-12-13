//! `p2p-dump`: reads the recordings `p2p-tap` and `ws-relay` write.
//!
//! * `dump FILE`: one line per record: time, link, direction, the message
//!   in the form the C++ node logs it.
//! * `summary FILE...`: how many of each message type.
//! * `samples FILE...`: the smallest frame of each message type, in hex.
//! * `reduce IN OUT [--max BYTES]`: writes a small recording for the
//!   repository: a message larger than `--max` (default 65536) is replaced
//!   by a record of its size, hash and type.

use anyhow::Result;
use psinode_difftest::capture::{self, Dir, Kind};
use psinode_net::{decode_frame, Frame};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

fn usage() -> ! {
    eprintln!(
        "usage: p2p-dump dump FILE\n       p2p-dump summary FILE...\n       p2p-dump samples FILE...\n       p2p-dump reduce IN OUT [--max BYTES]"
    );
    std::process::exit(2)
}

fn describe(payload: &[u8]) -> (String, String) {
    match decode_frame(payload) {
        Ok(Frame::Native(m)) => (m.name().to_string(), m.to_log_string()),
        Ok(Frame::Service(m)) => (m.name().to_string(), format!("{:?}", m)),
        Ok(Frame::Ignored(t)) => (format!("ignored type {}", t), String::new()),
        Err(e) => ("UNDECODABLE".to_string(), e.to_string()),
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("dump") if args.len() == 2 => {
            let stdout = std::io::stdout();
            let mut out = stdout.lock();
            for record in capture::read(Path::new(&args[1]))? {
                let arrow = match record.dir {
                    Dir::ToClient => "<-",
                    Dir::ToServer => "->",
                };
                let t = record.micros as f64 / 1e6;
                match record.kind {
                    Kind::Note => writeln!(
                        out,
                        "{:10.6} {} -- {}",
                        t,
                        record.link,
                        String::from_utf8_lossy(&record.payload)
                    )?,
                    Kind::Elided => {
                        let e = record.elided().unwrap();
                        writeln!(
                            out,
                            "{:10.6} {} {} elided: type {} {} bytes sha256 {}",
                            t,
                            record.link,
                            arrow,
                            e.type_,
                            e.size,
                            psio::to_hex(e.sha256)
                        )?
                    }
                    Kind::Binary | Kind::Text => {
                        let (name, text) = describe(&record.payload);
                        writeln!(
                            out,
                            "{:10.6} {} {} {:>8} {}: {}",
                            t,
                            record.link,
                            arrow,
                            record.payload.len(),
                            name,
                            text
                        )?
                    }
                }
            }
        }
        Some("summary") if args.len() >= 2 => {
            let mut counts: BTreeMap<String, (u64, u64)> = BTreeMap::new();
            for path in &args[1..] {
                for record in capture::read(Path::new(path))? {
                    if record.is_frame() {
                        let (name, _) = describe(&record.payload);
                        let entry = counts.entry(name).or_default();
                        entry.0 += 1;
                        entry.1 += record.payload.len() as u64;
                    } else if let Some(e) = record.elided() {
                        let entry = counts
                            .entry(format!("elided type {}", e.type_))
                            .or_default();
                        entry.0 += 1;
                        entry.1 += e.size as u64;
                    }
                }
            }
            for (name, (count, bytes)) in counts {
                println!("{:>28} {:>7} messages {:>11} bytes", name, count, bytes);
            }
        }
        Some("samples") if args.len() >= 2 => {
            // The smallest frame of each message type, in hex: the source of
            // the golden frames in psinode-net/tests/golden.rs. Messages in
            // routing envelopes are listed as themselves too.
            let mut smallest: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            let mut offer = |name: String, frame: &[u8]| {
                let entry = smallest.entry(name).or_insert_with(|| frame.to_vec());
                if frame.len() < entry.len() {
                    *entry = frame.to_vec();
                }
            };
            for path in &args[1..] {
                for record in capture::read(Path::new(path))? {
                    if !record.is_frame() {
                        continue;
                    }
                    let (name, _) = describe(&record.payload);
                    offer(name, &record.payload);
                    if let Ok(Frame::Native(psinode_net::Message::RoutingEnvelope(envelope))) =
                        decode_frame(&record.payload)
                    {
                        if let Ok(Some(inner)) = psinode_net::decode_native(&envelope.data) {
                            offer(format!("{} (in an envelope)", inner.name()), &envelope.data);
                        }
                    }
                }
            }
            for (name, frame) in smallest {
                // An enveloped frame is dispatched natively whatever its
                // type (type 64 is a WasmProducerMessage there).
                let text = if name.ends_with("(in an envelope)") {
                    psinode_net::message_to_string(&frame)
                } else {
                    describe(&frame).1
                };
                println!("{}\t{}\t{}", name, psio::to_hex(&frame), text);
            }
        }
        Some("reduce") if args.len() >= 3 => {
            let mut max = 65536usize;
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--max" if i + 1 < args.len() => {
                        max = args[i + 1].parse()?;
                        i += 2;
                    }
                    _ => usage(),
                }
            }
            let records: Vec<_> = capture::read(Path::new(&args[1]))?
                .into_iter()
                .map(|r| {
                    if r.is_frame() && r.payload.len() > max {
                        r.elide()
                    } else {
                        r
                    }
                })
                .collect();
            let bytes = capture::to_bytes(&records);
            let file = std::fs::File::create(&args[2])?;
            if args[2].ends_with(".gz") {
                let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::best());
                encoder.write_all(&bytes)?;
                encoder.finish()?;
            } else {
                let mut file = file;
                file.write_all(&bytes)?;
            }
            println!(
                "{}: {} records, {} bytes",
                args[2],
                records.len(),
                std::fs::metadata(&args[2])?.len()
            );
        }
        _ => usage(),
    }
    Ok(())
}
