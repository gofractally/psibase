//! A provider: a node of the network that this program asks, over plain
//! HTTP (there is no TLS client in this program yet, as in `forward.rs`).
//!
//! Three things are asked of it, and none is believed:
//!
//! * the `merkle` account's query service, for proofs ([`crate::chain`]
//!   checks them);
//! * the `ipfs` account's, for blocks by content id ([`crate::content`]
//!   hashes them);
//! * everything else a page asks, passed on as it came
//!   ([`crate::serve`]), and marked unverified.
//!
//! The network's name is what the provider answers to: a request for the
//! app `forum` carries `Host: forum.<network>`, wherever the connection
//! goes.

use crate::content::Source;
use ipfs_core::{Cid, Digest, Entry};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    /// Where the connection goes: `host:port`.
    pub address: String,
    /// The network's name, with the port a `Host` header carries if it is
    /// not 80.
    pub network: String,
}

#[derive(Debug, Clone, Default)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

/// The head of an HTTP message: its first line and its headers.
pub fn parse_head(head: &str) -> Option<(String, Vec<(String, String)>)> {
    let mut lines = head.split("\r\n");
    let first = lines.next()?.to_string();
    let headers = lines.filter(|line| !line.is_empty()).filter_map(|line| line.split_once(':').map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))).collect();
    Some((first, headers))
}

fn dechunk(mut body: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let end = body.windows(2).position(|pair| pair == b"\r\n")?;
        let size = usize::from_str_radix(std::str::from_utf8(&body[..end]).ok()?.split(';').next()?.trim(), 16).ok()?;
        body = &body[end + 2..];
        if size == 0 {
            return Some(out);
        }
        out.extend_from_slice(body.get(..size)?);
        body = body.get(size + 2..)?;
    }
}

/// The most this program reads of one answer to a question of its own.
const MAX_ANSWER: u64 = 64 * 1024 * 1024;

impl Provider {
    /// Of a peer as it is named on the command line
    /// (`http://psibase.localhost:8080`). `None`: not plain HTTP.
    pub fn of_peer(peer: &str, network: &str) -> Option<Provider> {
        let rest = match peer.split_once("://") {
            Some(("http", rest)) => rest,
            Some(_) => return None,
            None => peer,
        };
        let authority = rest.split(['/', '?', '#']).next()?;
        if authority.is_empty() || authority.contains('@') {
            return None;
        }
        let port = match authority.rsplit_once(':') {
            Some((_, port)) if !port.contains(']') => port.parse::<u16>().ok()?,
            _ => 80,
        };
        let address = if authority.rsplit_once(':').is_some_and(|(_, port)| !port.contains(']')) { authority.to_string() } else { format!("{authority}:80") };
        // The provider's own name for the network is the one it was named
        // by; named by a number, it is taken to answer to `network`.
        let host = authority.rsplit_once(':').filter(|(_, port)| !port.contains(']')).map_or(authority, |(host, _)| host);
        let numbered = host.starts_with('[') || host.parse::<std::net::Ipv4Addr>().is_ok();
        let name = if numbered { network.to_ascii_lowercase() } else { host.to_ascii_lowercase() };
        let network = if port == 80 { name } else { format!("{name}:{port}") };
        Some(Provider { address, network })
    }

    /// The provider's name for the network, without a port.
    pub fn name(&self) -> &str {
        self.network.rsplit_once(':').map_or(self.network.as_str(), |(name, _)| name)
    }

    pub fn connect(&self) -> Result<TcpStream, String> {
        use std::net::ToSocketAddrs;
        let mut last = "no address".to_string();
        for address in self.address.to_socket_addrs().map_err(|e| format!("{}: {e}", self.address))? {
            match TcpStream::connect_timeout(&address, Duration::from_secs(10)) {
                Ok(stream) => return Ok(stream),
                Err(e) => last = e.to_string(),
            }
        }
        Err(format!("{}: {last}", self.address))
    }

    /// One request to the app `app` of the network, and its whole answer.
    pub fn request(&self, method: &str, app: &str, target: &str, content_type: Option<&str>, body: &[u8]) -> Result<Response, String> {
        let mut stream = self.connect()?;
        let limit = Some(Duration::from_secs(30));
        stream.set_read_timeout(limit).map_err(|e| e.to_string())?;
        stream.set_write_timeout(limit).map_err(|e| e.to_string())?;
        // (`X-Forwarded-Proto`: under a name that is not a local one a
        // node sends a plain request on to its TLS door, which this
        // program does not use. These are this program's own questions:
        // every answer is checked by a signature or a hash, whatever it
        // came over, and no cookie or key of a person's goes with them.)
        let mut head = format!("{method} {target} HTTP/1.1\r\nHost: {app}.{}\r\nAccept: */*\r\nX-Forwarded-Proto: https\r\nConnection: close\r\n", self.network);
        if let Some(content_type) = content_type {
            head.push_str(&format!("Content-Type: {content_type}\r\nContent-Length: {}\r\n", body.len()));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
        stream.write_all(body).map_err(|e| e.to_string())?;
        let mut answer = Vec::new();
        stream.take(MAX_ANSWER).read_to_end(&mut answer).map_err(|e| e.to_string())?;
        let split = answer.windows(4).position(|four| four == b"\r\n\r\n").ok_or("no answer")?;
        let (first, headers) = parse_head(&String::from_utf8_lossy(&answer[..split])).ok_or("no answer")?;
        let status = first.split(' ').nth(1).and_then(|code| code.parse().ok()).ok_or("no answer")?;
        let mut response = Response { status, headers, body: answer[split + 4..].to_vec() };
        if response.header("transfer-encoding").is_some_and(|value| value.eq_ignore_ascii_case("chunked")) {
            response.body = dechunk(&response.body).ok_or("an answer cut short")?;
        } else if let Some(length) = response.header("content-length").and_then(|value| value.parse::<usize>().ok()) {
            if response.body.len() < length {
                return Err("an answer cut short".to_string());
            }
            response.body.truncate(length);
        }
        Ok(response)
    }

    /// A GraphQL question to an app's query service: its `data`.
    pub fn graphql(&self, app: &str, query: &str) -> Result<serde_json::Value, String> {
        let response = self.request("POST", app, "/graphql", Some("application/graphql"), query.as_bytes())?;
        if response.status != 200 {
            return Err(format!("{app} answered {}", response.status));
        }
        let mut value: serde_json::Value = serde_json::from_slice(&response.body).map_err(|_| format!("{app} did not answer in JSON"))?;
        if let Some(error) = value.get("errors").and_then(|errors| errors.get(0)).and_then(|error| error.get("message")).and_then(|m| m.as_str()) {
            return Err(error.to_string());
        }
        Ok(value.get_mut("data").map(serde_json::Value::take).unwrap_or_default())
    }

    // ---- the merkle account's query service ----

    /// The network's own word about itself: its chain id, the head it
    /// says is irreversible, the length of a range. Told, not proven.
    pub fn identity(&self) -> Result<Identity, String> {
        identity_of(&self.graphql("merkle", "{identity{chain head irreversible range bft changePending}}")?)
    }

    /// The claim and proof that the producers descend from the chain id.
    pub fn descent(&self) -> Result<Proven, String> {
        proven_of(self.graphql("merkle", "{descent{claim proof}}")?.get("descent"))
    }

    /// The claim and proof of one checkpoint.
    pub fn checkpoint(&self, number: u32, changes_known: u32) -> Result<Proven, String> {
        proven_of(self.graphql("merkle", &format!("{{checkpoint(number:{number},changesKnown:{changes_known}){{claim proof}}}}"))?.get("checkpoint"))
    }

    /// On a crash-tolerant chain: the claim and proof that block `number`
    /// is final by its leader's word (`relay_core::LeaderProof`).
    pub fn leader(&self, number: u32, changes_known: u32) -> Result<Proven, String> {
        proven_of(self.graphql("merkle", &format!("{{blockSigned(number:{number},changesKnown:{changes_known}){{claim proof}}}}"))?.get("blockSigned"))
    }

    /// The latest event of `emitter` under `key`, the proof that it is in
    /// its block, and (unless the block is among `held`) that the block
    /// is final.
    pub fn event(&self, emitter: &str, key: &[u8], changes_known: u32, held: &[u32]) -> Result<EventAnswer, String> {
        let held: Vec<String> = held.iter().map(u32::to_string).collect();
        let query = format!(
            "{{blockProofs(relay:\"{emitter}\",keys:[\"{}\"],changesKnown:{changes_known},blocksHeld:[{}]){{found{{key block event value}} proven{{block keys claim proof}} waiting{{key why}} checkpoints{{number claim proof}} checkpointsWaiting{{number why}}}}}}",
            crate::hex(key),
            held.join(",")
        );
        event_answer_of(&self.graphql("merkle", &query)?, key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub chain: [u8; 32],
    pub head: u32,
    pub irreversible: u32,
    pub range: u32,
    pub bft: bool,
}

/// A packed claim and its packed proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proven {
    pub claim: Vec<u8>,
    pub proof: Vec<u8>,
}

/// What a provider answers about the latest event under a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventAnswer {
    /// It says there is none (its word: the absence of an event cannot be proven).
    None(String),
    Found {
        block: u32,
        value: Vec<u8>,
        /// That the event is in the block.
        events: Proven,
        /// That the block is final. `Err`: why the provider cannot prove
        /// it, or that it was told the block is held.
        block_final: Result<Proven, String>,
    },
}

fn proven_of(value: Option<&serde_json::Value>) -> Result<Proven, String> {
    let hex = |name: &str| value.and_then(|v| v.get(name)).and_then(|v| v.as_str()).and_then(crate::unhex).ok_or("the provider's answer has no proof");
    Ok(Proven { claim: hex("claim")?, proof: hex("proof")? })
}

pub fn identity_of(data: &serde_json::Value) -> Result<Identity, String> {
    let identity = data.get("identity").ok_or("the provider did not say what network it is of")?;
    let number = |name: &str| identity.get(name).and_then(|v| v.as_u64()).map(|n| n as u32).ok_or("the provider did not say what network it is of");
    Ok(Identity {
        chain: identity.get("chain").and_then(|v| v.as_str()).and_then(crate::unhex32).ok_or("the provider did not say what network it is of")?,
        head: number("head")?,
        irreversible: number("irreversible")?,
        range: number("range")?,
        bft: identity.get("bft").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

pub fn event_answer_of(data: &serde_json::Value, key: &[u8]) -> Result<EventAnswer, String> {
    let answer = data.get("blockProofs").ok_or("the provider's answer has no proof")?;
    let list = |name: &str| answer.get(name).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let key = crate::hex(key);
    let text = |value: &serde_json::Value, name: &str| value.get(name).and_then(|v| v.as_str()).map(str::to_string);
    let Some(found) = list("found").into_iter().find(|found| text(found, "key").as_deref() == Some(&key)) else {
        let why = list("waiting").iter().find_map(|waiting| text(waiting, "why")).unwrap_or_else(|| "the provider named no event".to_string());
        return Ok(EventAnswer::None(why));
    };
    let block = found.get("block").and_then(|v| v.as_u64()).ok_or("the provider's answer names no block")? as u32;
    let value = text(&found, "value").and_then(|hex| crate::unhex(&hex)).ok_or("the provider's answer has no event")?;
    let events = list("proven").into_iter().find(|proven| proven.get("block").and_then(|v| v.as_u64()) == Some(block as u64));
    let events = proven_of(events.as_ref())?;
    let block_final = match list("checkpoints").into_iter().find(|proven| proven.get("number").and_then(|v| v.as_u64()) == Some(block as u64)) {
        Some(proven) => Ok(proven_of(Some(&proven))?),
        None => Err(list("checkpointsWaiting").iter().find_map(|waiting| text(waiting, "why")).unwrap_or_else(|| "the provider gave no proof that the block is final".to_string())),
    };
    Ok(EventAnswer::Found { block, value, events, block_final })
}

fn escape(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The entries of one page of a listing (`GET /ipfs/<id>` on the Files
/// app's host) with each one's `Tsize` from `stat`.
pub fn entries_of(listing: &serde_json::Value, tsize_of: &dyn Fn(&str) -> Option<u64>) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    for entry in listing.get("entries").and_then(|v| v.as_array()).ok_or("not a folder's listing")? {
        let text = |name: &str| entry.get(name).and_then(|v| v.as_str()).ok_or("not a folder's listing");
        let handle = text("handle")?;
        let cid = Cid::parse(handle).ok_or("a listing names something that is not a content id")?;
        let kind = match text("kind")? {
            "file" => ipfs_core::FILE,
            "folder" => ipfs_core::FOLDER,
            _ => return Err("a listing names something that is neither a file nor a folder".to_string()),
        };
        let encoding = match text("encoding")? {
            "" => ipfs_core::PLAIN,
            "br" => ipfs_core::BR,
            _ => return Err("a listing names a file stored in a way this program does not know".to_string()),
        };
        let tsize = match cid.is_raw() {
            true => entry.get("size").and_then(|v| v.as_u64()),
            false => tsize_of(handle),
        }
        .ok_or("a listing does not say how large an entry is")?;
        out.push(Entry { name: text("name")?.to_string(), cid, tsize, kind, encoding });
    }
    Ok(out)
}

impl Source for Provider {
    fn name(&self) -> String {
        format!("The provider {}", self.address)
    }

    fn chunk(&self, cid: &Cid) -> Result<Vec<u8>, String> {
        let response = self.request("POST", "ipfs", "/graphql", Some("application/x-ipfs-chunk"), cid.to_string().as_bytes())?;
        match response.status {
            200 => Ok(response.body),
            status => Err(format!("it answered {status}")),
        }
    }

    fn folder(&self, cid: &Cid) -> Result<Vec<Entry>, String> {
        let mut entries = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let target = match &after {
                Some(after) => format!("/ipfs/{cid}?first=200&after={}", escape(after)),
                None => format!("/ipfs/{cid}?first=200"),
            };
            let response = self.request("GET", "ipfs", &target, None, &[])?;
            if response.status != 200 {
                return Err(format!("it answered {}", response.status));
            }
            let listing: serde_json::Value = serde_json::from_slice(&response.body).map_err(|_| "not a folder's listing")?;
            // The size of everything under an entry that is not one chunk
            // is not in a listing: `stat` has it.
            let handles: Vec<String> = listing
                .get("entries")
                .and_then(|v| v.as_array())
                .map(|list| list.iter().filter_map(|e| e.get("handle").and_then(|v| v.as_str())).filter(|h| Cid::parse(h).is_some_and(|cid| !cid.is_raw())).map(str::to_string).collect())
                .unwrap_or_default();
            let mut sizes = std::collections::HashMap::new();
            if !handles.is_empty() {
                let quoted: Vec<String> = handles.iter().map(|handle| format!("\"{handle}\"")).collect();
                let stat = self.graphql("ipfs", &format!("{{stat(handles:[{}]){{stored tsize}}}}", quoted.join(",")))?;
                for (handle, stat) in handles.iter().zip(stat.get("stat").and_then(|v| v.as_array()).cloned().unwrap_or_default()) {
                    if let Some(tsize) = stat.get("tsize").and_then(|v| v.as_u64()) {
                        sizes.insert(handle.clone(), tsize);
                    }
                }
            }
            entries.extend(entries_of(&listing, &|handle| sizes.get(handle).copied())?);
            if listing.get("hasNextPage").and_then(|v| v.as_bool()) != Some(true) || entries.len() > ipfs_core::MAX_ENTRIES {
                return Ok(entries);
            }
            after = Some(listing.get("endCursor").and_then(|v| v.as_str()).ok_or("not a folder's listing")?.to_string());
        }
    }

    fn file(&self, cid: &Cid) -> Result<Vec<(Digest, u32)>, String> {
        let mut chunks = Vec::new();
        let mut page = 0u64;
        loop {
            let response = self.request("GET", "ipfs", &format!("/ipfs/{cid}?chunks={page}"), None, &[])?;
            if response.status != 200 {
                return Err(format!("it answered {}", response.status));
            }
            let value: serde_json::Value = serde_json::from_slice(&response.body).map_err(|_| "not a file's chunks")?;
            for chunk in value.get("chunks").and_then(|v| v.as_array()).ok_or("not a file's chunks")? {
                let digest = chunk.get("hash").and_then(|v| v.as_str()).and_then(crate::unhex32).ok_or("not a file's chunks")?;
                let size = chunk.get("size").and_then(|v| v.as_u64()).ok_or("not a file's chunks")?;
                chunks.push((digest, size as u32));
            }
            page += 1;
            if page >= value.get("pages").and_then(|v| v.as_u64()).unwrap_or(1) || page > 64 {
                return Ok(chunks);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peer_is_plain_http() {
        let at = |address: &str, network: &str| Some(Provider { address: address.to_string(), network: network.to_string() });
        assert_eq!(Provider::of_peer("http://127.0.0.1:8391", "psinet.example"), at("127.0.0.1:8391", "psinet.example:8391"));
        assert_eq!(Provider::of_peer("http://node.example/", "psinet.example"), at("node.example:80", "node.example"));
        assert_eq!(Provider::of_peer("node.example:8080", "psinet.example"), at("node.example:8080", "node.example:8080"));
        assert_eq!(Provider::of_peer("node.example:8080", "psinet.example").unwrap().name(), "node.example");
        assert_eq!(Provider::of_peer("http://node.example/", "psinet.example").unwrap().name(), "node.example");
        for other in ["https://node.example", "http://", "http://a@b:1", "http://x:notaport", "/tmp/socket"] {
            assert_eq!(Provider::of_peer(other, "psinet.example"), None, "{other}");
        }
    }

    #[test]
    fn a_chunked_answer() {
        assert_eq!(dechunk(b"5\r\nhello\r\n1\r\n!\r\n0\r\n\r\n"), Some(b"hello!".to_vec()));
        assert_eq!(dechunk(b"5\r\nhel"), None);
    }
}
