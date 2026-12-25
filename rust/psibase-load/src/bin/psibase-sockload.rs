// psibase-sockload: WebSockets held, WebSocket messages at a rate, and
// closed-loop HTTP requests, against one psibase node (plan T32, phase 0).
//
//   cargo build -r --offline -p psibase-load --bin psibase-sockload   (in rust/)
//
// Modes (one JSON object per line on stdout; the last line is the result):
//
//   ws    Opens --sockets WebSockets (GET --path on --service's host, which
//         must answer 101: the echo service `x-echo` of WSEcho.psi at /echo),
//         --ramp per second. Prints {"event":"connected",...} when all are
//         open (or have failed), then for --seconds: each socket sends --rate
//         messages a second (0: none, the sockets are only held) of --payload
//         bytes that begin with the time they were sent, and the echo's
//         latency is recorded. With --broadcast-wait the first message any
//         socket receives starts a clock and the result says when each socket
//         had its copy.
//         --hello-hex: a binary message every socket sends once, right after
//         the handshake (a subscription). --fanout: every message that is an
//         `EventSocketMessage` of events (x-events, `/subscribe`: first byte
//         1, the block number at byte 5) is recorded with the time it
//         arrived, and the result has, per block, how many sockets got it
//         and when the first, the median, the 99th percentile and the last
//         of them had it (`epoch_us` + microseconds: wall clock, to set
//         beside the node's log). --stalled K: the first K sockets send
//         their hello and then do not read; the result says how many of
//         them the node had closed by the end.
//   get   --connections keep-alive connections, each sending the next
//         request when the reply to the last is in (closed loop), for
//         --seconds after --warmup.
//
// The transport is a unix socket (--unix, no port range to run out of) or
// TCP (--connect). Nothing but tokio and the standard library: the WebSocket
// framing (RFC 6455, client side: masked frames out, unmasked in) and the
// HTTP/1.1 reply reader are here, so that a connection costs this process
// one task and one small buffer and the client is not what is measured. The
// result carries the client's own CPU time (`client_cpu_s`, `client_cores`)
// to show it.
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::Parser;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq)]
enum Mode {
    Ws,
    Get,
}

/// WebSockets held or driven at a rate, or closed-loop requests, against one node
#[derive(Parser, Debug, Clone)]
struct Args {
    #[clap(long, value_enum)]
    mode: Mode,
    /// The node's unix socket
    #[clap(long)]
    unix: Option<std::path::PathBuf>,
    /// The node's TCP address (IP:PORT)
    #[clap(long)]
    connect: Option<std::net::SocketAddr>,
    /// The node's root host name
    #[clap(long, default_value = "psibase.localhost")]
    host: String,
    /// The service whose subdomain is asked ("" for the root host)
    #[clap(long, default_value = "x-echo")]
    service: String,
    #[clap(long, default_value = "/echo")]
    path: String,
    /// Worker threads of this client
    #[clap(long, default_value_t = 4)]
    threads: usize,
    /// How long the measurement lasts (ws: after all sockets are open)
    #[clap(long, default_value_t = 10.0)]
    seconds: f64,
    /// get: seconds of load before the measurement; ws: seconds of messages
    /// before latencies are recorded
    #[clap(long, default_value_t = 0.0)]
    warmup: f64,

    /// ws: sockets to open
    #[clap(long, default_value_t = 1000)]
    sockets: usize,
    /// ws: sockets opened per second
    #[clap(long, default_value_t = 2000.0)]
    ramp: f64,
    /// ws: connects in progress at once (the listen backlog is small)
    #[clap(long, default_value_t = 64)]
    connecting: usize,
    /// ws: messages per second per socket (0: hold only)
    #[clap(long, default_value_t = 0.0)]
    rate: f64,
    /// ws: bytes per message (at least 16)
    #[clap(long, default_value_t = 32)]
    payload: usize,
    /// ws: wait this many seconds for one message on every socket that the
    /// client did not ask for (a broadcast)
    #[clap(long, default_value_t = 0.0)]
    broadcast_wait: f64,

    /// ws: a binary message (hex) each socket sends once after the handshake
    #[clap(long)]
    hello_hex: Option<String>,
    /// ws: the sockets after the stalled ones, --hello2-count of them, send
    /// this instead of --hello-hex (a subscription as a signed-in account)
    #[clap(long)]
    hello2_hex: Option<String>,
    #[clap(long, default_value_t = 0)]
    hello2_count: usize,
    /// get: requests per second per connection (0: closed loop, the next
    /// request when the reply is in)
    #[clap(long, default_value_t = 0.0)]
    pace: f64,
    /// ws: record per-block event messages (see the head of this file)
    #[clap(long)]
    fanout: bool,
    /// ws: this many sockets send their hello and then never read
    #[clap(long, default_value_t = 0)]
    stalled: usize,

    /// get: keep-alive connections
    #[clap(long, default_value_t = 16)]
    connections: usize,
    /// get: the method; with --body it is sent with --content-type
    #[clap(long, default_value = "GET")]
    method: String,
    #[clap(long)]
    body: Option<String>,
    #[clap(long, default_value = "application/json")]
    content_type: String,
    /// get: one more request header, as `Name: value` (the query budget
    /// of psinode-rs, plan T32)
    #[clap(long)]
    header: Vec<String>,
}

// ---- limits -------------------------------------------------------------------

/// Raises the descriptor limit as far as the machine lets this process.
/// Returns (soft before, soft now, hard).
fn raise_nofile() -> (u64, u64, u64) {
    let mut lim = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: getrlimit/setrlimit with a valid pointer to a local.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) != 0 {
            return (0, 0, 0);
        }
    }
    let before = lim.rlim_cur;
    let want = lim.rlim_max;
    // macOS refuses more than kern.maxfilesperproc whatever the hard limit says.
    #[cfg(target_os = "macos")]
    let want = {
        let mut per_proc: libc::c_int = 0;
        let mut len = std::mem::size_of::<libc::c_int>();
        let name = b"kern.maxfilesperproc\0";
        // SAFETY: sysctlbyname with a NUL-terminated name and a buffer of the
        // size given.
        let ok = unsafe {
            libc::sysctlbyname(
                name.as_ptr().cast(),
                (&mut per_proc as *mut libc::c_int).cast(),
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if ok == 0 && per_proc > 0 {
            want.min(per_proc as u64)
        } else {
            want
        }
    };
    if want > lim.rlim_cur {
        let new = libc::rlimit {
            rlim_cur: want,
            rlim_max: lim.rlim_max,
        };
        // SAFETY: as above.
        unsafe {
            if libc::setrlimit(libc::RLIMIT_NOFILE, &new) == 0 {
                lim.rlim_cur = want;
            }
        }
    }
    // (`rlim_t` is not `u64` on every platform)
    #[allow(clippy::unnecessary_cast)]
    let result = (before as u64, lim.rlim_cur as u64, lim.rlim_max as u64);
    result
}

/// User + system CPU seconds of this process so far.
fn cpu_seconds() -> f64 {
    // SAFETY: getrusage fills the struct it is given.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    let tv = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    tv(usage.ru_utime) + tv(usage.ru_stime)
}

// ---- latency histogram ----------------------------------------------------------

/// Microseconds in buckets of 1/16 of a power of two: exact below 16 us,
/// within 6.25 % above. Fixed size, no allocation while recording.
#[derive(Clone)]
struct Histogram {
    buckets: Vec<u64>,
    count: u64,
    max_us: u64,
}

impl Histogram {
    const SIZE: usize = 16 * 40;
    fn new() -> Histogram {
        Histogram {
            buckets: vec![0; Self::SIZE],
            count: 0,
            max_us: 0,
        }
    }
    fn index(us: u64) -> usize {
        if us < 16 {
            return us as usize;
        }
        let top = 63 - us.leading_zeros() as usize; // >= 4
        let sub = ((us >> (top - 4)) & 15) as usize;
        ((top - 3) * 16 + sub).min(Self::SIZE - 1)
    }
    fn value(index: usize) -> u64 {
        if index < 16 {
            return index as u64;
        }
        let top = index / 16 + 3;
        let sub = (index % 16) as u64;
        // the upper edge of the bucket
        ((16 + sub + 1) << (top - 4)) - 1
    }
    fn record(&mut self, us: u64) {
        self.buckets[Self::index(us)] += 1;
        self.count += 1;
        self.max_us = self.max_us.max(us);
    }
    fn merge(&mut self, other: &Histogram) {
        for (a, b) in self.buckets.iter_mut().zip(&other.buckets) {
            *a += b;
        }
        self.count += other.count;
        self.max_us = self.max_us.max(other.max_us);
    }
    fn percentile(&self, p: f64) -> u64 {
        if self.count == 0 {
            return 0;
        }
        let rank = ((self.count as f64) * p / 100.0).ceil().max(1.0) as u64;
        let mut seen = 0;
        for (i, n) in self.buckets.iter().enumerate() {
            seen += n;
            if seen >= rank {
                return Self::value(i).min(self.max_us);
            }
        }
        self.max_us
    }
    fn json(&self) -> String {
        format!(
            r#"{{"count":{},"p50_us":{},"p90_us":{},"p99_us":{},"p999_us":{},"max_us":{}}}"#,
            self.count,
            self.percentile(50.0),
            self.percentile(90.0),
            self.percentile(99.0),
            self.percentile(99.9),
            self.max_us
        )
    }
}

// ---- transport ------------------------------------------------------------------

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

async fn connect(args: &Args) -> io::Result<Box<dyn Stream>> {
    // A full listen backlog refuses a unix connect at once (macOS: 128
    // pending by default): try again, a little later each time.
    let mut wait = Duration::from_millis(2);
    for attempt in 0.. {
        let result: io::Result<Box<dyn Stream>> = match (&args.unix, &args.connect) {
            (Some(path), _) => tokio::net::UnixStream::connect(path)
                .await
                .map(|s| Box::new(s) as Box<dyn Stream>),
            (None, Some(addr)) => match tokio::net::TcpStream::connect(addr).await {
                Ok(s) => {
                    let _ = s.set_nodelay(true);
                    Ok(Box::new(s) as Box<dyn Stream>)
                }
                Err(e) => Err(e),
            },
            (None, None) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "--unix or --connect",
                ))
            }
        };
        match result {
            Ok(stream) => return Ok(stream),
            Err(e)
                if attempt < 40
                    && matches!(
                        e.kind(),
                        io::ErrorKind::ConnectionRefused
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::ConnectionReset
                    ) =>
            {
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(Duration::from_millis(250));
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

fn host_header(args: &Args) -> String {
    if args.service.is_empty() {
        args.host.clone()
    } else {
        format!("{}.{}", args.service, args.host)
    }
}

/// Reads until the buffer holds a whole reply head; returns its length.
async fn read_head(stream: &mut dyn Stream, buf: &mut Vec<u8>) -> io::Result<usize> {
    loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            return Ok(pos + 4);
        }
        if buf.len() > 64 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "reply head too large",
            ));
        }
        let n = stream.read_buf(buf).await?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
}

// ---- WebSocket --------------------------------------------------------------------

struct Shared {
    start: Instant,
    connected: AtomicU64,
    failed: AtomicU64,
    closed: AtomicU64,
    sent: AtomicU64,
    received: AtomicU64,
    /// Latencies are recorded from here on (microseconds since `start`).
    record_from_us: AtomicU64,
    stop: AtomicBool,
    /// Cleared at the end of the run: no socket sends any more, the echoes
    /// that are on their way are still read.
    sending: AtomicBool,
    /// Microseconds since `start` of the first unsolicited message (0: none yet).
    broadcast_first_us: AtomicU64,
    first_error: Mutex<Option<String>>,
    histogram: Mutex<Histogram>,
    broadcast: Mutex<Histogram>,
    hello: Vec<u8>,
    hello2: Vec<u8>,
    /// (block, microseconds since `start`) of every event message, added
    /// by each socket when it ends.
    fanout: Mutex<Vec<(u32, u64)>>,
    stalled_closed: AtomicU64,
    stalled_open: AtomicU64,
    /// Event messages the --hello2 sockets received.
    second_messages: AtomicU64,
}

fn now_us(shared: &Shared) -> u64 {
    shared.start.elapsed().as_micros() as u64
}

/// One masked client frame into `out` (cleared first).
fn client_frame(out: &mut Vec<u8>, opcode: u8, payload: &[u8], mask: [u8; 4]) {
    out.clear();
    out.push(0x80 | opcode);
    match payload.len() {
        n if n < 126 => out.push(0x80 | n as u8),
        n if n < 65536 => {
            out.push(0x80 | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    out.extend_from_slice(&mask);
    out.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
}

/// A whole server frame at the start of `buf`: (opcode, payload range, frame length).
fn server_frame(buf: &[u8]) -> Option<(u8, std::ops::Range<usize>, usize)> {
    if buf.len() < 2 {
        return None;
    }
    let opcode = buf[0] & 0x0f;
    let masked = buf[1] & 0x80 != 0;
    let (len, mut at) = match buf[1] & 0x7f {
        126 => {
            if buf.len() < 4 {
                return None;
            }
            (u16::from_be_bytes([buf[2], buf[3]]) as usize, 4)
        }
        127 => {
            if buf.len() < 10 {
                return None;
            }
            (u64::from_be_bytes(buf[2..10].try_into().ok()?) as usize, 10)
        }
        n => (n as usize, 2),
    };
    if masked {
        at += 4;
    }
    if buf.len() < at + len {
        return None;
    }
    Some((opcode, at..at + len, at + len))
}

async fn websocket(args: Arc<Args>, shared: Arc<Shared>, index: usize) {
    let result = websocket_run(&args, &shared, index).await;
    if let Err(e) = result {
        let mut first = shared.first_error.lock().unwrap();
        if first.is_none() {
            *first = Some(e.to_string());
        }
    }
}

async fn websocket_run(args: &Args, shared: &Shared, index: usize) -> io::Result<()> {
    let opened = async {
        let mut stream = connect(args).await?;
        let request = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
            args.path,
            host_header(args)
        );
        stream.write_all(request.as_bytes()).await?;
        let mut buf = Vec::with_capacity(512);
        let head = read_head(&mut *stream, &mut buf).await?;
        if !buf.starts_with(b"HTTP/1.1 101") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "no upgrade: {}",
                    String::from_utf8_lossy(&buf[..head.min(120)])
                ),
            ));
        }
        buf.drain(..head);
        Ok::<_, io::Error>((stream, buf))
    }
    .await;
    let (mut stream, mut buf) = match opened {
        Ok(opened) => {
            shared.connected.fetch_add(1, Relaxed);
            opened
        }
        Err(e) => {
            shared.failed.fetch_add(1, Relaxed);
            return Err(e);
        }
    };

    let mask = (index as u32).wrapping_mul(0x9e37_79b9).to_be_bytes();
    let second = index >= args.stalled && index < args.stalled + args.hello2_count;
    let hello = if second {
        &shared.hello2
    } else {
        &shared.hello
    };
    if !hello.is_empty() {
        let mut frame = Vec::with_capacity(hello.len() + 14);
        client_frame(&mut frame, 0x2, hello, mask);
        stream.write_all(&frame).await?;
    }
    if index < args.stalled {
        // Does not read. At the end: was it closed? (What the kernel
        // buffered is read off first; then the end of the stream, a close
        // frame or an error says the node gave up on this socket.)
        while shared.sending.load(Relaxed) && !shared.stop.load(Relaxed) {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let mut closed = false;
        let drain = async {
            loop {
                buf.clear();
                match stream.read_buf(&mut buf).await {
                    Ok(0) | Err(_) => return true,
                    Ok(_) => {}
                }
            }
        };
        if let Ok(end) = tokio::time::timeout(Duration::from_millis(1200), drain).await {
            closed = end;
        }
        if closed {
            shared.stalled_closed.fetch_add(1, Relaxed);
        } else {
            shared.stalled_open.fetch_add(1, Relaxed);
        }
        return Ok(());
    }
    let mut events: Vec<(u32, u64)> = Vec::new();
    let mut local = Histogram::new();
    let mut broadcast_us: Option<u64> = None;
    let mut payload = vec![b'.'; args.payload.max(16)];
    let mut frame = Vec::with_capacity(payload.len() + 14);
    let period = (args.rate > 0.0).then(|| Duration::from_secs_f64(1.0 / args.rate));
    // Each socket starts at its own point of the period, so that the load is
    // even and not a burst a second.
    let mut next_send = period
        .map(|p| tokio::time::Instant::now() + p.mul_f64((index as f64 * 0.618_033_988_75) % 1.0));
    let mut outstanding = 0u64;
    let result: io::Result<()> = loop {
        if shared.stop.load(Relaxed) {
            break Ok(());
        }
        // Frames that are already in the buffer
        while let Some((opcode, range, len)) = server_frame(&buf) {
            match opcode {
                0x1 | 0x2 => {
                    shared.received.fetch_add(1, Relaxed);
                    let now = now_us(shared);
                    let body = &buf[range.clone()];
                    if outstanding > 0 && body.len() >= 16 && &body[8..16] == b"sockload" {
                        outstanding -= 1;
                        let sent = u64::from_le_bytes(body[..8].try_into().expect("8 bytes"));
                        if sent >= shared.record_from_us.load(Relaxed) {
                            local.record(now.saturating_sub(sent));
                        }
                    } else if args.fanout {
                        if body.len() >= 9 && body[0] == 1 {
                            let block = u32::from_le_bytes(body[5..9].try_into().expect("4 bytes"));
                            // One entry per block and socket: the first
                            // message of the block.
                            if events.last().map(|e| e.0) != Some(block) {
                                events.push((block, now));
                            }
                            if second {
                                shared.second_messages.fetch_add(1, Relaxed);
                            }
                        }
                    } else if broadcast_us.is_none() {
                        let _ = shared.broadcast_first_us.compare_exchange(
                            0,
                            now.max(1),
                            Relaxed,
                            Relaxed,
                        );
                        broadcast_us = Some(now);
                    }
                }
                0x9 => {
                    let body = buf[range.clone()].to_vec();
                    client_frame(&mut frame, 0xA, &body, mask);
                    stream.write_all(&frame).await?;
                }
                0x8 => {
                    shared.closed.fetch_add(1, Relaxed);
                    shared.fanout.lock().unwrap().append(&mut events);
                    return finish(shared, &local, broadcast_us, Ok(()));
                }
                _ => {}
            }
            buf.drain(..len);
        }
        let tick = async {
            match next_send {
                Some(at) if shared.sending.load(Relaxed) => tokio::time::sleep_until(at).await,
                _ => std::future::pending().await,
            }
        };
        tokio::select! {
            read = stream.read_buf(&mut buf) => match read {
                Ok(0) => {
                    shared.closed.fetch_add(1, Relaxed);
                    break Ok(());
                }
                Ok(_) => {}
                Err(e) => {
                    shared.closed.fetch_add(1, Relaxed);
                    break Err(e);
                }
            },
            _ = tick => {
                payload[..8].copy_from_slice(&now_us(shared).to_le_bytes());
                payload[8..16].copy_from_slice(b"sockload");
                client_frame(&mut frame, 0x2, &payload, mask);
                if let Err(e) = stream.write_all(&frame).await {
                    shared.closed.fetch_add(1, Relaxed);
                    break Err(e);
                }
                outstanding += 1;
                shared.sent.fetch_add(1, Relaxed);
                next_send = next_send.zip(period).map(|(at, p)| at + p);
            }
            // Look at `stop` now and then even when nothing arrives.
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
        }
    };
    shared.fanout.lock().unwrap().append(&mut events);
    finish(shared, &local, broadcast_us, result)
}

fn finish(
    shared: &Shared,
    local: &Histogram,
    broadcast_us: Option<u64>,
    result: io::Result<()>,
) -> io::Result<()> {
    if local.count > 0 {
        shared.histogram.lock().unwrap().merge(local);
    }
    if let Some(at) = broadcast_us {
        let first = shared.broadcast_first_us.load(Relaxed);
        shared
            .broadcast
            .lock()
            .unwrap()
            .record(at.saturating_sub(first));
    }
    result
}

async fn run_ws(args: Arc<Args>) {
    let shared = Arc::new(Shared {
        start: Instant::now(),
        connected: AtomicU64::new(0),
        failed: AtomicU64::new(0),
        closed: AtomicU64::new(0),
        sent: AtomicU64::new(0),
        received: AtomicU64::new(0),
        record_from_us: AtomicU64::new(u64::MAX),
        stop: AtomicBool::new(false),
        sending: AtomicBool::new(true),
        broadcast_first_us: AtomicU64::new(0),
        first_error: Mutex::new(None),
        histogram: Mutex::new(Histogram::new()),
        broadcast: Mutex::new(Histogram::new()),
        hello: args.hello_hex.as_deref().map(unhex).unwrap_or_default(),
        hello2: args.hello2_hex.as_deref().map(unhex).unwrap_or_default(),
        fanout: Mutex::new(Vec::new()),
        stalled_closed: AtomicU64::new(0),
        stalled_open: AtomicU64::new(0),
        second_messages: AtomicU64::new(0),
    });
    let epoch_us = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as u64);
    let gate = Arc::new(tokio::sync::Semaphore::new(args.connecting.max(1)));
    let mut tasks = Vec::with_capacity(args.sockets);
    let begin = Instant::now();
    for index in 0..args.sockets {
        // The ramp: socket `index` is not started before its time.
        let due = Duration::from_secs_f64(index as f64 / args.ramp.max(1.0));
        if let Some(wait) = due.checked_sub(begin.elapsed()) {
            tokio::time::sleep(wait).await;
        }
        let permit = gate.clone().acquire_owned().await.expect("open");
        let (args, shared) = (args.clone(), shared.clone());
        tasks.push(tokio::spawn(async move {
            // The permit is given back when the handshake is over: it is
            // dropped by a watcher that sees the count change.
            let before = shared.connected.load(Relaxed) + shared.failed.load(Relaxed);
            let watcher = {
                let shared = shared.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    for _ in 0..20_000 {
                        if shared.connected.load(Relaxed) + shared.failed.load(Relaxed) > before {
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                })
            };
            websocket(args, shared, index).await;
            watcher.abort();
        }));
    }
    // All handshakes over?
    let deadline = Instant::now() + Duration::from_secs(120);
    while (shared.connected.load(Relaxed) + shared.failed.load(Relaxed)) < args.sockets as u64
        && Instant::now() < deadline
    {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let connect_s = begin.elapsed().as_secs_f64();
    println!(
        r#"{{"event":"connected","sockets":{},"connected":{},"failed":{},"closed":{},"connect_s":{:.3},"first_error":{}}}"#,
        args.sockets,
        shared.connected.load(Relaxed),
        shared.failed.load(Relaxed),
        shared.closed.load(Relaxed),
        connect_s,
        serde_json::to_string(&*shared.first_error.lock().unwrap()).unwrap()
    );
    use std::io::Write;
    let _ = std::io::stdout().flush();

    let cpu0 = cpu_seconds();
    let window = Instant::now();
    tokio::time::sleep(Duration::from_secs_f64(args.warmup)).await;
    shared.record_from_us.store(now_us(&shared), Relaxed);
    let (sent0, received0) = (shared.sent.load(Relaxed), shared.received.load(Relaxed));
    let measured = Instant::now();
    tokio::time::sleep(Duration::from_secs_f64(args.seconds)).await;
    let measured_s = measured.elapsed().as_secs_f64();
    let (sent1, received1) = (shared.sent.load(Relaxed), shared.received.load(Relaxed));
    if args.broadcast_wait > 0.0 {
        let until = Instant::now() + Duration::from_secs_f64(args.broadcast_wait);
        while Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    // No more messages; let the last echoes come in before the sockets go.
    // (A socket waiting for its next send looks at `sending` within 500 ms.)
    shared.sending.store(false, Relaxed);
    if args.rate > 0.0 || args.stalled > 0 {
        tokio::time::sleep(Duration::from_millis(1800)).await;
    }
    let cpu = cpu_seconds() - cpu0;
    let wall = window.elapsed().as_secs_f64();
    let still_open = shared.connected.load(Relaxed) - shared.closed.load(Relaxed);
    let unanswered = shared.sent.load(Relaxed) as i64 - shared.received.load(Relaxed) as i64;
    shared.stop.store(true, Relaxed);
    for task in tasks {
        let _ = tokio::time::timeout(Duration::from_secs(5), task).await;
    }
    // Per block: who had its message, and when.
    let mut events = std::mem::take(&mut *shared.fanout.lock().unwrap());
    events.sort_unstable();
    let mut blocks = Vec::new();
    let mut at = 0;
    while at < events.len() {
        let block = events[at].0;
        let end = at + events[at..].iter().take_while(|e| e.0 == block).count();
        let times: Vec<u64> = events[at..end].iter().map(|e| e.1).collect();
        let pick =
            |p: f64| times[(((times.len() as f64) * p).ceil() as usize).clamp(1, times.len()) - 1];
        blocks.push(format!(
            r#"{{"block":{block},"sockets":{},"first_us":{},"p50_us":{},"p99_us":{},"last_us":{}}}"#,
            times.len(),
            times[0],
            pick(0.5),
            pick(0.99),
            times[times.len() - 1]
        ));
        at = end;
    }
    println!(
        r#"{{"event":"fanout","epoch_us":{epoch_us},"hello2_messages":{},"stalled":{},"stalled_closed":{},"stalled_open":{},"blocks":[{}]}}"#,
        shared.second_messages.load(Relaxed),
        args.stalled,
        shared.stalled_closed.load(Relaxed),
        shared.stalled_open.load(Relaxed),
        blocks.join(",")
    );
    println!(
        r#"{{"event":"result","mode":"ws","sockets":{},"connected":{},"failed":{},"closed_by_node":{},"open_at_end":{},"connect_s":{:.3},"rate_per_socket":{},"seconds":{:.3},"sent":{},"received":{},"sent_per_s":{:.1},"received_per_s":{:.1},"unanswered":{},"latency":{},"broadcast_spread":{},"client_cpu_s":{:.3},"client_cores":{:.3},"client_threads":{},"first_error":{}}}"#,
        args.sockets,
        shared.connected.load(Relaxed),
        shared.failed.load(Relaxed),
        shared.closed.load(Relaxed),
        still_open,
        connect_s,
        args.rate,
        measured_s,
        sent1 - sent0,
        received1 - received0,
        (sent1 - sent0) as f64 / measured_s,
        (received1 - received0) as f64 / measured_s,
        unanswered,
        shared.histogram.lock().unwrap().json(),
        shared.broadcast.lock().unwrap().json(),
        cpu,
        cpu / wall,
        args.threads,
        serde_json::to_string(&*shared.first_error.lock().unwrap()).unwrap()
    );
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("hex"))
        .collect()
}

// ---- closed-loop requests ---------------------------------------------------------

struct GetShared {
    start: Instant,
    record: AtomicBool,
    stop: AtomicBool,
    errors: AtomicU64,
    statuses: Mutex<std::collections::BTreeMap<u16, u64>>,
    histogram: Mutex<Histogram>,
    first_error: Mutex<Option<String>>,
}

async fn get_connection(args: Arc<Args>, shared: Arc<GetShared>) {
    let mut local = Histogram::new();
    let mut statuses = std::collections::BTreeMap::<u16, u64>::new();
    let body = args.body.clone().unwrap_or_default();
    let mut request = format!(
        "{} {} HTTP/1.1\r\nHost: {}\r\n",
        args.method,
        args.path,
        host_header(&args)
    );
    if args.body.is_some() {
        request.push_str(&format!(
            "Content-Type: {}\r\nContent-Length: {}\r\n",
            args.content_type,
            body.len()
        ));
    }
    for header in &args.header {
        request.push_str(header);
        request.push_str("\r\n");
    }
    request.push_str("\r\n");
    request.push_str(&body);
    let result: io::Result<()> = async {
        let mut stream = connect(&args).await?;
        let mut buf = Vec::with_capacity(8192);
        while !shared.stop.load(Relaxed) {
            let sent = Instant::now();
            stream.write_all(request.as_bytes()).await?;
            let head = read_head(&mut *stream, &mut buf).await?;
            let text = std::str::from_utf8(&buf[..head])
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "reply head"))?;
            let status: u16 = text.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
            let mut length = 0usize;
            for line in text.split("\r\n").skip(1) {
                if let Some((name, value)) = line.split_once(':') {
                    if name.eq_ignore_ascii_case("content-length") {
                        length = value.trim().parse().unwrap_or(0);
                    }
                }
            }
            while buf.len() < head + length {
                if stream.read_buf(&mut buf).await? == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
            buf.drain(..head + length);
            if shared.record.load(Relaxed) {
                local.record(sent.elapsed().as_micros() as u64);
                *statuses.entry(status).or_default() += 1;
            }
            if args.pace > 0.0 {
                let period = Duration::from_secs_f64(1.0 / args.pace);
                if let Some(wait) = period.checked_sub(sent.elapsed()) {
                    tokio::time::sleep(wait).await;
                }
            }
        }
        Ok(())
    }
    .await;
    if let Err(e) = result {
        shared.errors.fetch_add(1, Relaxed);
        let mut first = shared.first_error.lock().unwrap();
        if first.is_none() {
            *first = Some(e.to_string());
        }
    }
    shared.histogram.lock().unwrap().merge(&local);
    let mut all = shared.statuses.lock().unwrap();
    for (status, n) in statuses {
        *all.entry(status).or_default() += n;
    }
}

async fn run_get(args: Arc<Args>) {
    let shared = Arc::new(GetShared {
        start: Instant::now(),
        record: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        errors: AtomicU64::new(0),
        statuses: Mutex::new(Default::default()),
        histogram: Mutex::new(Histogram::new()),
        first_error: Mutex::new(None),
    });
    let tasks: Vec<_> = (0..args.connections)
        .map(|_| tokio::spawn(get_connection(args.clone(), shared.clone())))
        .collect();
    tokio::time::sleep(Duration::from_secs_f64(args.warmup)).await;
    let cpu0 = cpu_seconds();
    shared.record.store(true, Relaxed);
    let measured = Instant::now();
    tokio::time::sleep(Duration::from_secs_f64(args.seconds)).await;
    shared.record.store(false, Relaxed);
    let seconds = measured.elapsed().as_secs_f64();
    let cpu = cpu_seconds() - cpu0;
    shared.stop.store(true, Relaxed);
    for task in tasks {
        let _ = tokio::time::timeout(Duration::from_secs(10), task).await;
    }
    let histogram = shared.histogram.lock().unwrap().clone();
    let statuses: Vec<String> = shared
        .statuses
        .lock()
        .unwrap()
        .iter()
        .map(|(status, n)| format!(r#""{status}":{n}"#))
        .collect();
    let _ = shared.start;
    println!(
        r#"{{"event":"result","mode":"get","connections":{},"seconds":{:.3},"requests":{},"per_s":{:.1},"latency":{},"statuses":{{{}}},"connection_errors":{},"client_cpu_s":{:.3},"client_cores":{:.3},"client_threads":{},"first_error":{}}}"#,
        args.connections,
        seconds,
        histogram.count,
        histogram.count as f64 / seconds,
        histogram.json(),
        statuses.join(","),
        shared.errors.load(Relaxed),
        cpu,
        cpu / seconds,
        args.threads,
        serde_json::to_string(&*shared.first_error.lock().unwrap()).unwrap()
    );
}

fn main() {
    let args = Arc::new(Args::parse());
    let (before, now, hard) = raise_nofile();
    println!(
        r#"{{"event":"limits","nofile_before":{before},"nofile":{now},"nofile_hard":{hard}}}"#
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(args.threads.max(1))
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        match args.mode {
            Mode::Ws => run_ws(args.clone()).await,
            Mode::Get => run_get(args.clone()).await,
        }
    });
    runtime.shutdown_timeout(Duration::from_secs(2));
}
