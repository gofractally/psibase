//! TEST TOOL. The node's door: JSON-RPC over plain HTTP on `127.0.0.1`,
//! one request a connection, answered to any origin (a page of any address
//! may ask; there is nothing here to keep from anybody). Where the node
//! has a test beacon chain (`serve --beacon`), a GET of a light client's
//! route is answered from it (`beacon`). And the small client the two
//! commands ask with.
use crate::{node::Node, rpc};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The most a request's body may be. (A wallet keeps a batch under 1 MiB.)
pub const BODY: usize = 4 << 20;
/// How long a connection may take to say its request.
const PATIENCE: Duration = Duration::from_secs(10);

/// Any origin may ask, with any header: the node holds nothing private.
const CORS: &str = "Access-Control-Allow-Origin: *\r\n\
Access-Control-Allow-Headers: *\r\n\
Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
Access-Control-Max-Age: 600\r\n";

/// The time, in seconds.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// THE NODE'S CLOCK: the machine's; or, FOR A TEST THAT MOVES THE TIME
/// ITSELF (`serve --clock <file>`), the seconds that file says, read anew
/// at every request. A block is dated by it and the test beacon chain's
/// slot is counted from it, so such a test waits for nothing and is the
/// same however long the machine takes over it.
#[derive(Clone, Default)]
pub struct Clock {
    file: Option<PathBuf>,
    /// What the file last said (while it is written anew it may say
    /// nothing for a moment: the time is then what it was).
    last: Arc<AtomicU64>,
}

impl Clock {
    /// The clock a file says. `Err`: it says none, in words.
    pub fn of_file(file: &str) -> Result<Self, String> {
        let clock = Clock {
            file: Some(file.into()),
            last: Arc::default(),
        };
        match clock.said() {
            Some(_) => Ok(clock),
            None => Err(format!(
                "{file} does not say a time: seconds since 1970, in digits"
            )),
        }
    }

    fn said(&self) -> Option<u64> {
        let said: u64 = std::fs::read_to_string(self.file.as_ref()?)
            .ok()?
            .trim()
            .parse()
            .ok()?;
        self.last.store(said, Ordering::SeqCst);
        Some(said)
    }

    /// The time, in seconds.
    pub fn now(&self) -> u64 {
        match &self.file {
            None => now(),
            Some(_) => self
                .said()
                .unwrap_or_else(|| self.last.load(Ordering::SeqCst)),
        }
    }
}

/// Listens on `127.0.0.1:port` (0: a port the system picks).
pub fn listen(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
}

/// Answers every connection, each on a thread of its own, until the
/// program ends.
pub fn serve(listener: TcpListener, node: Arc<Mutex<Node>>, clock: Clock) {
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let (node, clock) = (node.clone(), clock.clone());
        std::thread::spawn(move || {
            // A connection that breaks is its caller's to notice.
            let _ = answer(stream, &node, &clock);
        });
    }
}

fn answer(mut stream: TcpStream, node: &Mutex<Node>, clock: &Clock) -> std::io::Result<()> {
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let (status, kind, body) = match request(&mut stream) {
        Ok((method, _, _)) if method == "OPTIONS" => ("204 No Content", "", vec![]),
        Ok((method, _, body)) if method == "POST" => {
            let mut node = node.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            (
                "200 OK",
                "application/json",
                rpc::handle(&mut node, &body, clock.now()),
            )
        }
        Ok((method, target, _)) if method == "GET" => {
            let mut node = node.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let Node { chain, beacon, .. } = &mut *node;
            // A light client's route, where the node has a test beacon
            // chain; anything else is told what the node is.
            let of_beacon = beacon
                .as_mut()
                .and_then(|beacon| beacon.answer(&chain.blocks, &target, clock.now()));
            match of_beacon {
                Some((status, answer)) => (
                    status,
                    "application/json",
                    serde_json::to_vec(&answer).expect("an answer is JSON"),
                ),
                None => (
                    "200 OK",
                    "text/plain; charset=utf-8",
                    b"eth-devnode: a TEST TOOL. Ethereum's JSON-RPC is asked with POST.\n".to_vec(),
                ),
            }
        }
        Ok(_) => ("405 Method Not Allowed", "", vec![]),
        Err(status) => (status, "", vec![]),
    };
    let mut head = format!("HTTP/1.1 {status}\r\n{CORS}Connection: close\r\n");
    if !kind.is_empty() {
        head.push_str(&format!("Content-Type: {kind}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body)?;
    stream.flush()
}

/// Reads one request: its method, what it asks for (the path, with what
/// follows a `?`) and its body. `Err`: the status to answer.
fn request(stream: &mut TcpStream) -> Result<(String, String, Vec<u8>), &'static str> {
    const BAD: &str = "400 Bad Request";
    let mut bytes = vec![];
    let mut chunk = [0u8; 8192];
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        if bytes.len() > 64 << 10 {
            return Err("431 Request Header Fields Too Large");
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(BAD),
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
        }
    };
    let head = std::str::from_utf8(&bytes[..end]).map_err(|_| BAD)?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().ok_or(BAD)?.split(' ');
    let method = first.next().ok_or(BAD)?.to_string();
    let target = first.next().ok_or(BAD)?.to_string();
    let mut length = None;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(BAD)?;
        if name.eq_ignore_ascii_case("content-length") {
            length = Some(value.trim().parse::<usize>().map_err(|_| BAD)?);
        }
    }
    let mut body = bytes[end + 4..].to_vec();
    if method != "POST" {
        return Ok((method, target, vec![]));
    }
    let length = length.ok_or("411 Length Required")?;
    if length > BODY {
        return Err("413 Content Too Large");
    }
    while body.len() < length {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(BAD),
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    body.truncate(length);
    Ok((method, target, body))
}

/// One HTTP request of the node at `127.0.0.1:port`: the answer's status
/// line, its headers (lower case, one a line) and its body.
pub fn ask(port: u16, method: &str, body: &[u8]) -> Result<(String, String, Vec<u8>), String> {
    ask_at(port, method, "/", body)
}

/// The same, of `target`: a path, with what follows a `?`.
pub fn ask_at(
    port: u16,
    method: &str,
    target: &str,
    body: &[u8],
) -> Result<(String, String, Vec<u8>), String> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .map_err(|e| format!("the node at 127.0.0.1:{port} did not answer: {e}"))?;
    let broke = |e: std::io::Error| format!("the connection to the node broke: {e}");
    stream.set_read_timeout(Some(PATIENCE)).map_err(broke)?;
    let head = format!(
        "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).map_err(broke)?;
    stream.write_all(body).map_err(broke)?;
    let mut answer = vec![];
    stream.read_to_end(&mut answer).map_err(broke)?;
    let end = answer
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("the node's answer is not HTTP")?;
    let head = String::from_utf8_lossy(&answer[..end]).to_string();
    let (status, headers) = head.split_once("\r\n").unwrap_or((&head, ""));
    Ok((
        status.to_string(),
        headers.to_ascii_lowercase(),
        answer[end + 4..].to_vec(),
    ))
}

/// One JSON-RPC call of the node at `127.0.0.1:port`: its result. `Err`:
/// the node's refusal, in its words.
pub fn call(port: u16, method: &str, params: Value) -> Result<Value, String> {
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let (status, _, body) = ask(port, "POST", request.to_string().as_bytes())?;
    if !status.contains(" 200 ") && !status.ends_with(" 200") {
        return Err(format!("the node answered {status}"));
    }
    let mut answer: Value =
        serde_json::from_slice(&body).map_err(|_| "the node's answer is not JSON".to_string())?;
    if let Some(error) = answer.get("error") {
        return Err(error["message"]
            .as_str()
            .unwrap_or("the node refused")
            .to_string());
    }
    Ok(answer["result"].take())
}
