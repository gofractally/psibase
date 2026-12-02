//! `ws-relay`: sits between two nodes and records both directions.
//!
//! It listens on a unix socket. A node told to connect to that socket
//! (`POST /connect {"url": "<path>"}` to its `x-peers`) reaches the relay,
//! which opens the same request (`GET /p2p`, same `Host`, same
//! `Authorization`) on the target node's socket and then copies every
//! WebSocket message both ways, recording each. Neither node can tell.
//!
//! Each accepted connection is one link of the recording.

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

fn usage() -> ! {
    eprintln!(
        "usage: ws-relay --listen PATH --target PATH --out FILE [--seconds N]\n\
         \n\
         --listen   the unix socket to accept connections on (created)\n\
         --target   the unix socket of the node to forward to\n\
         --out      the recording to write\n\
         --seconds  exit after this long (default 600)"
    );
    std::process::exit(2)
}

fn relay(
    downstream: UnixStream,
    target: PathBuf,
    link: u8,
    recorder: Recorder,
    deadline: Instant,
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
    let (mut up, _) = tungstenite::client::client_with_config(request, upstream, Some(ws::config()))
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
                        recorder.lock().unwrap().write(Kind::Binary, link, dir, &data)?;
                        to.send(tungstenite::Message::Binary(data))?;
                    }
                    tungstenite::Message::Text(text) => {
                        recorder
                            .lock()
                            .unwrap()
                            .write(Kind::Text, link, dir, text.as_bytes())?;
                        to.send(tungstenite::Message::Text(text))?;
                    }
                    tungstenite::Message::Close(frame) => {
                        recorder
                            .lock()
                            .unwrap()
                            .note(link, &format!("close frame from {:?} side: {:?}", dir, frame))?;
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
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "--listen" => listen = value().into(),
            "--target" => target = value().into(),
            "--out" => out = value().into(),
            "--seconds" => seconds = value().parse().unwrap_or_else(|_| usage()),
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
    let next_link = AtomicU8::new(0);
    let mut workers = Vec::new();
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false)?;
                let link = next_link.fetch_add(1, Ordering::SeqCst);
                let target = target.clone();
                let recorder = recorder.clone();
                workers.push(std::thread::spawn(move || {
                    if let Err(e) = relay(stream, target, link, recorder.clone(), deadline) {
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
