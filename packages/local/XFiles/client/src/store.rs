//! A HOST AS A STORE, FROM A PLUGIN: blocks by content id and the one
//! root, for the app this plugin is, with no page asking; and on them the
//! logs of `crate::logs`. The same wasm does this in the dock and under
//! clpsi: how a request leaves is `Transport` (`Outside`: the platform's
//! one way out for a plugin, in an envelope, `XFILES.md` `POST /v1/as`).
//!
//! The app seals (`Seal`): this crate has no key for an app's blocks.

use crate::logs::{self, Log, Manifest, Memory, Segment};
use crate::{host_hello, host_open, host_root, host_seen, sign_drop};
use psibase_client_plugin::host::{self, OutsideRequest};
use psibase_client_plugin::{Error, Result};
use xfiles_client_api::state;
use xfiles_wire as wire;

/// The words a failure of the store begins with (`word(&error)`): an app says each in its own.
pub mod kind {
    /// Nothing more is stored: the host's room for the account is used
    /// up, or the account owes more than it has paid and may run up.
    pub const FULL: &str = "files-full";
    /// The host answered with an older copy than this device has seen.
    pub const WENT_BACK: &str = "went-back";
    /// The host is not who the chain says, or its answer does not check.
    pub const NOT_VERIFIED: &str = "not-verified";
    /// Other devices kept moving the root: tried `TRIES` times.
    pub const BUSY: &str = "files-busy";
}

/// The word a failure of this crate begins with (`kind::*`), or "" for
/// another failure. (The platform's own kinds are `Error::kind`'s; these
/// are the store's, which the platform does not know.)
pub fn word(error: &Error) -> &str {
    error
        .message()
        .split_once(": ")
        .map_or("", |(word, _)| word)
}

/// How many times a refused root move is merged and asked again.
pub const TRIES: usize = 6;
/// The most a block may be when it goes in an envelope (the platform
/// caps a plugin's exchange at 1 MiB each way).
pub const MAX_BLOCK: usize = 1_040_000;

/// How one request reaches the node at a domain.
#[allow(async_fn_in_trait)]
pub trait Transport {
    async fn send(&self, domain: &str, asked: wire::Enveloped) -> Result<wire::EnvelopedAnswer>;
}

/// THE PLATFORM'S WAY OUT FOR A PLUGIN (`host::outside`): to
/// `https://x-files.<domain>/v1/as` and nowhere else. The person's list
/// must have `x-files.<domain>` for this app (a terminal asks and
/// remembers; a browser's supervisor refuses until it is added there):
/// the failure kind is the platform's `not-allowed`, passed on as it is.
pub struct Outside;

impl Transport for Outside {
    async fn send(&self, domain: &str, asked: wire::Enveloped) -> Result<wire::EnvelopedAnswer> {
        let request = OutsideRequest {
            method: "POST".into(),
            path: format!("{}/as", wire::PATH),
            content_type: "application/octet-stream".into(),
            body: psio::to_pssz(&asked),
        };
        let answer = host::outside(format!("{}.{domain}", wire::SERVICE), request).await?;
        if answer.status != 200 {
            return Err(Error::new(format!(
                "the node at {domain} does not take enveloped requests ({})",
                answer.status
            )));
        }
        psio::from_pssz(&answer.body)
            .map_err(|_| Error::new(format!("the node at {domain} answered something else")))
    }
}

/// The root as the host holds it, checked (both signatures).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RootNow {
    /// The top block's content id; empty: the account has stored nothing.
    pub root: Vec<u8>,
    pub sequence: u64,
    /// `RootAck` bytes: the account's signature and the host's
    /// counter-signature. Empty with no root.
    pub ack: Vec<u8>,
}

/// What a root move came to.
pub enum Moved {
    /// Taken: the host's counter-signed answer (`RootAck` bytes).
    Taken(RootNow),
    /// Another device moved it first: read, merge, ask again.
    Stale,
}

/// Room at the host, asked BEFORE a write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Room {
    /// Bytes kept for the account in this app, and the most the host keeps.
    pub used: u64,
    pub quota: u64,
    /// `balance + grace - owed`, not below zero (the token's smallest unit).
    pub left: u64,
    pub unlimited: bool,
}

impl Room {
    /// Whether `more` bytes can be stored now.
    pub fn takes(&self, more: u64) -> bool {
        self.used.saturating_add(more) <= self.quota && (self.unlimited || self.left > 0)
    }
}

pub struct Store<T: Transport> {
    pub domain: String,
    /// The host's account, as verified.
    pub host: String,
    transport: T,
    token: Vec<u8>,
    last: RootNow,
    read: bool,
    /// Blocks put down to be dropped, not yet gone (`delete`, `flush`).
    pub garbage: Vec<Vec<u8>>,
    /// How many wait before the order for them is signed and sent (1: at once).
    pub drop_at: usize,
}

fn fault(domain: &str, doing: &str, answer: &wire::EnvelopedAnswer) -> Error {
    let said = String::from_utf8_lossy(&answer.body[..answer.body.len().min(200)]).to_string();
    match (answer.status, answer.state.as_str()) {
        (507, _) | (429, wire::state::OVER_ALLOWANCE) => Error::of(kind::FULL, said),
        (503, word) if !word.is_empty() => Error::of(word, said),
        _ => Error::new(format!("{domain}, {doing}: {} {said}", answer.status)),
    }
}

impl<T: Transport> Store<T> {
    /// VERIFIES THE HOST AND OPENS A SESSION for this app, with no page
    /// asking: the node's signed answer against the Hosts registry on
    /// chain, then the person's signature in this app (the vault's).
    pub async fn open(domain: &str, transport: T) -> Result<Store<T>> {
        let hello = host_hello(domain.to_string()).await?;
        let ask = |path: &str, body: Vec<u8>| wire::Enveloped {
            method: "POST".into(),
            path: path.into(),
            body,
            ..Default::default()
        };
        let answer = transport
            .send(domain, ask("/challenge", hello.body))
            .await?;
        if answer.status != 200 {
            return Err(fault(domain, "asking who it is", &answer));
        }
        let opening = host_open(domain.to_string(), answer.body).await?;
        if opening.state != state::OK {
            return Err(Error::of(
                if opening.state == state::NOT_VERIFIED {
                    kind::NOT_VERIFIED
                } else {
                    opening.state.as_str()
                },
                opening.why,
            ));
        }
        let answer = transport
            .send(domain, ask("/session", opening.body))
            .await?;
        if answer.status != 200 {
            return Err(fault(domain, "opening a session", &answer));
        }
        let session: wire::SessionAnswer = psio::from_pssz(&answer.body)
            .map_err(|_| Error::new("the node's session is not one"))?;
        Ok(Store {
            domain: domain.to_string(),
            host: opening.host,
            transport,
            token: session.token,
            last: RootNow::default(),
            read: false,
            garbage: Vec::new(),
            drop_at: 1,
        })
    }

    async fn call(
        &self,
        method: &str,
        path: String,
        body: Vec<u8>,
        range: String,
    ) -> Result<wire::EnvelopedAnswer> {
        self.transport
            .send(
                &self.domain,
                wire::Enveloped {
                    token: self.token.clone(),
                    method: method.into(),
                    path,
                    range,
                    json: false,
                    body,
                },
            )
            .await
    }

    /// Stores a block (opaque bytes): its content id. `files-full` where
    /// the host takes no more.
    pub async fn put(&self, block: &[u8]) -> Result<Vec<u8>> {
        if block.len() > MAX_BLOCK {
            return Err(Error::new(
                "a block from a plugin is at most 1,040,000 bytes",
            ));
        }
        let cid = wire::cid_bytes(0x55, &wire::sha256(block));
        let answer = self
            .call(
                "POST",
                format!("/block/{}", wire::cid_text(&cid)),
                block.to_vec(),
                String::new(),
            )
            .await?;
        if answer.status != 200 && answer.status != 201 {
            return Err(fault(&self.domain, "storing a block", &answer));
        }
        Ok(cid)
    }

    /// A block, whole, checked to be the bytes its id names.
    pub async fn get(&self, cid: &[u8]) -> Result<Vec<u8>> {
        let answer = self
            .call(
                "GET",
                format!("/block/{}", wire::cid_text(cid)),
                Vec::new(),
                String::new(),
            )
            .await?;
        if answer.status != 200 {
            return Err(fault(&self.domain, "reading a block", &answer));
        }
        if wire::cid_bytes(0x55, &wire::sha256(&answer.body)) != cid {
            return Err(Error::of(
                kind::NOT_VERIFIED,
                format!(
                    "{} answered bytes that are not the block asked for",
                    self.domain
                ),
            ));
        }
        Ok(answer.body)
    }

    /// Bytes `first..=last` of a block, and the block's whole size. NOT
    /// checked against the id (a part cannot be): the app's seal is what
    /// tells, where the app seals parts on their own.
    pub async fn get_range(&self, cid: &[u8], first: u64, last: u64) -> Result<(Vec<u8>, u64)> {
        let answer = self
            .call(
                "GET",
                format!("/block/{}", wire::cid_text(cid)),
                Vec::new(),
                format!("bytes={first}-{last}"),
            )
            .await?;
        if answer.status != 206 && answer.status != 200 {
            return Err(fault(&self.domain, "reading part of a block", &answer));
        }
        let size = answer.size.unwrap_or(answer.body.len() as u64);
        Ok((answer.body, size))
    }

    /// BLOCKS NOTHING NAMES ANY MORE are put down to be dropped. They go
    /// with the account's signed order (`sign_drop`: one signature for
    /// all that wait), sent at once, or when `drop_at` of them wait (a log
    /// that rewrites its open segment at every append does not sign a
    /// drop for each). Until then they cost room, never a record.
    pub async fn delete(&mut self, cids: &[Vec<u8>]) -> Result<()> {
        for cid in cids {
            if !self.garbage.contains(cid) {
                self.garbage.push(cid.clone());
            }
        }
        if self.garbage.len() >= self.drop_at {
            self.flush().await?;
        }
        Ok(())
    }

    /// Sends the order for what waits: how many blocks went. THE ORDER IS
    /// MADE AT THE ROOT THIS STORE LAST READ and the host takes it only
    /// while that is its root. After another device moved the root
    /// nothing is dropped (0): the caller reads the root again, takes out
    /// of `garbage` whatever the new root names, and the order is signed
    /// anew. Nobody ever drops "whatever is unnamed now" on the host's
    /// reckoning.
    pub async fn flush(&mut self) -> Result<u32> {
        if self.garbage.is_empty() || !self.read {
            return Ok(0);
        }
        let mut gone = 0;
        while !self.garbage.is_empty() {
            let batch: Vec<Vec<u8>> = self.garbage.iter().take(wire::LIST_PAGE).cloned().collect();
            let order = sign_drop(self.domain.clone(), self.last.sequence, batch.clone()).await?;
            let answer = self
                .call("POST", "/drop".into(), order, String::new())
                .await?;
            if answer.status == 409 {
                self.read = false;
                return Ok(gone);
            }
            if answer.status != 200 {
                return Err(fault(&self.domain, "dropping blocks", &answer));
            }
            gone += psio::from_pssz::<wire::Dropped>(&answer.body).map_or(0, |d| d.blocks);
            self.garbage.retain(|cid| !batch.contains(cid));
        }
        Ok(gone)
    }

    /// The root the host holds now, both signatures checked.
    pub async fn root(&mut self) -> Result<RootNow> {
        let answer = self
            .call("GET", "/root".into(), Vec::new(), String::new())
            .await?;
        self.last = match answer.status {
            404 => {
                // "No root here" is believed only where this device never saw one (the plugin's own table).
                let seen = host_seen(self.domain.clone(), Vec::new(), Vec::new()).await?;
                if seen.state != state::OK {
                    return Err(Error::of(kind::WENT_BACK, seen.why));
                }
                RootNow::default()
            }
            200 => {
                let seen = host_seen(self.domain.clone(), Vec::new(), answer.body.clone()).await?;
                if seen.state == state::WENT_BACK {
                    return Err(Error::of(kind::WENT_BACK, seen.why));
                }
                if seen.state != state::OK {
                    return Err(Error::of(
                        kind::NOT_VERIFIED,
                        format!(
                            "{} answered a root that does not check: {}",
                            self.domain, seen.why
                        ),
                    ));
                }
                RootNow {
                    root: seen.root,
                    sequence: seen.sequence,
                    ack: answer.body,
                }
            }
            _ => return Err(fault(&self.domain, "reading the root", &answer)),
        };
        self.read = true;
        Ok(self.last.clone())
    }

    /// WHETHER THE ROOT MOVED since `sequence`: one small request (the
    /// look a quiet device makes). The new root is then `self.root()`'s.
    pub async fn moved_since(&mut self, sequence: u64) -> Result<bool> {
        Ok(self.root().await?.sequence != sequence)
    }

    /// Asks the host to move the root from the one last read to `root`
    /// (a block stored already): ONE signature of the person's key in
    /// this app. `bytes`, `files`: what the account says it keeps.
    pub async fn move_root(&mut self, root: &[u8], bytes: u64, files: u32) -> Result<Moved> {
        if !self.read {
            self.root().await?;
        }
        let update = match host_root(
            self.domain.clone(),
            self.last.ack.clone(),
            root.to_vec(),
            bytes,
            files,
        )
        .await
        {
            Ok(update) => update,
            // (This device has seen a later root than this store read: as if the host had refused it.)
            Err(error) if word(&error) == state::STALE => {
                self.read = false;
                return Ok(Moved::Stale);
            }
            Err(error) => return Err(error),
        };
        let answer = self
            .call("POST", "/root".into(), update.clone(), String::new())
            .await?;
        if answer.status == 409 {
            self.read = false;
            return Ok(Moved::Stale);
        }
        if answer.status != 200 {
            return Err(fault(&self.domain, "moving the root", &answer));
        }
        let seen = host_seen(self.domain.clone(), update, answer.body.clone()).await?;
        if seen.state != state::OK {
            return Err(Error::of(
                kind::NOT_VERIFIED,
                format!("{} did not confirm the root: {}", self.domain, seen.why),
            ));
        }
        self.last = RootNow {
            root: seen.root,
            sequence: seen.sequence,
            ack: answer.body,
        };
        Ok(Moved::Taken(self.last.clone()))
    }

    /// What is used and what may be: asked BEFORE a write.
    pub async fn room(&self) -> Result<Room> {
        let answer = self
            .call("GET", "/stats".into(), Vec::new(), String::new())
            .await?;
        if answer.status != 200 {
            return Err(fault(&self.domain, "reading the numbers", &answer));
        }
        let s: wire::Stats = psio::from_pssz(&answer.body)
            .map_err(|_| Error::new("the node's numbers are not numbers"))?;
        let may = s.balance.unwrap_or(0).saturating_add(s.grace);
        Ok(Room {
            used: s.bytes,
            quota: s.quota,
            left: may.saturating_sub(s.owed),
            unlimited: s.unlimited,
        })
    }

    /// EVERY BLOCK THE HOST KEEPS FOR THE ACCOUNT IN THIS APP, as the
    /// host lists them (by pages), and the host's clock at the last page.
    pub async fn kept(&self) -> Result<(Vec<wire::BlockRef>, u64)> {
        let mut all: Vec<wire::BlockRef> = Vec::new();
        loop {
            let path = match all.last() {
                None => "/blocks".to_string(),
                Some(last) => format!("/blocks?after={}", wire::cid_text(&last.cid)),
            };
            let answer = self.call("GET", path, Vec::new(), String::new()).await?;
            if answer.status != 200 {
                return Err(fault(&self.domain, "listing blocks", &answer));
            }
            let page: wire::BlockList = psio::from_pssz(&answer.body)
                .map_err(|_| Error::new("the node's list of blocks is not one"))?;
            let now_ms = page.now_ms;
            // (A page that names nothing new ends the list, whatever it says of more.)
            let before = all.len();
            for block in page.blocks {
                if wire::cid_parts(&block.cid).is_some() && !all.iter().any(|b| b.cid == block.cid)
                {
                    all.push(block);
                }
            }
            if !page.more || all.len() == before {
                return Ok((all, now_ms));
            }
        }
    }

    /// THE SWEEP OF BLOCKS NO ROOT NAMES (`wire::sweep`): drops what the
    /// host keeps that `named` does not name, except blocks stored within
    /// 24 hours, blocks an outbox permission holds and blocks somebody
    /// was let read. `named` MUST BE EVERYTHING THE ROOT THIS STORE LAST
    /// READ NAMES, the root's own block included: the caller read the
    /// root and its manifest just before (`Logs::sweep` and `Files::sweep`
    /// do). The order is the account's ordinary signed drop, at that
    /// root. `Some(n)`: n blocks went. `None`: the root had moved, nothing
    /// (more) was dropped; read it again and sweep again. Never on the
    /// send path: at open or when idle (`wire::sweep::due`).
    pub async fn sweep(&mut self, named: &[Vec<u8>]) -> Result<Option<u32>> {
        if !self.read {
            return Ok(None);
        }
        let (kept, now_ms) = self.kept().await?;
        let candidates = wire::sweep::candidates(&kept, named, now_ms);
        let mut gone = 0;
        for batch in candidates.chunks(wire::LIST_PAGE) {
            let order = sign_drop(self.domain.clone(), self.last.sequence, batch.to_vec()).await?;
            let answer = self
                .call("POST", "/drop".into(), order, String::new())
                .await?;
            if answer.status == 409 {
                self.read = false;
                return Ok(None);
            }
            if answer.status != 200 {
                return Err(fault(&self.domain, "sweeping blocks", &answer));
            }
            gone += psio::from_pssz::<wire::Dropped>(&answer.body).map_or(0, |d| d.blocks);
            self.garbage.retain(|cid| !batch.contains(cid));
        }
        Ok(Some(gone))
    }
}

/// THE APP'S SEAL: the library hands over plain bytes and a block's
/// place, and gets back what is stored; and the reverse.
pub trait Seal {
    fn seal(&self, place: &[u8], plain: &[u8]) -> Result<Vec<u8>>;
    fn open(&self, place: &[u8], block: &[u8]) -> Result<Vec<u8>>;
}

/// What an append came to: the record is in a root the host signed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Appended {
    pub sequence: u64,
    /// `RootAck` bytes: the host's counter-signature of that root.
    pub ack: Vec<u8>,
    /// How many of the log's records are in closed and open segments now.
    pub records: u64,
    /// This call closed a segment.
    pub closed: bool,
}

/// How many superseded blocks of a log wait before the order to drop them
/// is signed (an append supersedes two: the open segment's earlier copy
/// and the earlier manifest): one more signature every eight appends, not
/// one an append. Up to that many blocks cost room meanwhile.
pub const DROP_AT: usize = 16;

/// THE LOGS OF AN APP AT A HOST, for one device.
pub struct Logs<T: Transport, S: Seal> {
    pub store: Store<T>,
    seal: S,
    /// This device's id: the name of the one log it appends to.
    pub device: String,
    /// A closed segment holds about this many bytes of records.
    pub close_at: usize,
    /// The open segment is sealed when its records reach this many bytes
    /// (`logs::TAIL_AT`). Smaller than `close_at`: it is sealed as a small
    /// tail, and tails are merged into a closed segment later (`merge`).
    /// Not smaller: it is sealed as a closed segment at `close_at`.
    pub tail_at: usize,
    /// The manifest of the root last read or written.
    pub manifest: Manifest,
    /// This device's open segment, as records.
    open: Vec<Vec<u8>>,
    opened: bool,
}

/// What an `append` is given beside its records.
pub type Extra = Option<(Vec<u8>, Vec<Vec<u8>>)>;

impl<T: Transport, S: Seal> Logs<T, S> {
    pub fn new(store: Store<T>, seal: S, device: &str, close_at: usize) -> Self {
        let mut store = store;
        store.drop_at = DROP_AT;
        Logs {
            store,
            seal,
            device: device.to_string(),
            close_at,
            tail_at: logs::TAIL_AT,
            manifest: Manifest {
                version: logs::VERSION,
                ..Manifest::default()
            },
            open: Vec::new(),
            opened: false,
        }
    }

    /// READS THE ROOT AND ITS MANIFEST, against what this device has seen
    /// (`memory`, which the app keeps and stores again afterwards):
    /// `went-back` where the host answers with less.
    pub async fn refresh(&mut self, memory: &mut Memory) -> Result<RootNow> {
        let now = self.store.root().await?;
        let manifest = if now.root.is_empty() {
            Manifest {
                version: logs::VERSION,
                ..Manifest::default()
            }
        } else {
            let plain = self.seal.open(
                &logs::manifest_place(now.sequence),
                &self.store.get(&now.root).await?,
            )?;
            psio::from_pssz::<Manifest>(&plain)
                .ok()
                .filter(|m| m.version == logs::VERSION)
                .ok_or_else(|| {
                    Error::of(
                        kind::NOT_VERIFIED,
                        "the top block is not this app's manifest",
                    )
                })?
        };
        logs::remember(memory, now.sequence, &manifest)
            .map_err(|back| Error::of(kind::WENT_BACK, back.0))?;
        // What waits to be dropped is looked at again against THIS root: whatever it names stays.
        let named = logs::named(&manifest);
        self.store
            .garbage
            .retain(|cid| !named.contains(cid) && *cid != now.root);
        self.manifest = manifest;
        Ok(now)
    }

    /// Drops now what waits to be dropped (an app calls it when it is idle, or after the person deleted something).
    pub async fn flush(&mut self) -> Result<u32> {
        self.store.flush().await
    }

    /// THE SWEEP (`Store::sweep`) for an app's logs: reads the root and
    /// its manifest, and drops what the host keeps that the manifest of
    /// NO device names, less what is not a sweep's to take. How many
    /// blocks went. It needs nothing of the device that left them. Call
    /// it at open or when idle, when `wire::sweep::due` says so (the app
    /// keeps when it last did), never while sending.
    pub async fn sweep(&mut self, memory: &mut Memory) -> Result<u32> {
        for _ in 0..TRIES {
            let now = self.refresh(memory).await?;
            let mut named = logs::named(&self.manifest);
            if !now.root.is_empty() {
                named.push(now.root);
            }
            if let Some(gone) = self.store.sweep(&named).await? {
                return Ok(gone);
            }
        }
        Err(Error::of(
            kind::BUSY,
            "the root kept moving: nothing more was swept",
        ))
    }

    /// The sequence of the root whose manifest this is.
    pub fn manifest_sequence(&self) -> u64 {
        self.store.last.sequence
    }

    fn mine(&self) -> Log {
        self.manifest
            .logs
            .iter()
            .find(|l| l.device == self.device)
            .cloned()
            .unwrap_or(Log {
                device: self.device.clone(),
                ..Log::default()
            })
    }

    /// The records of one segment of a log: `index` in the log's order
    /// (its closed segments, then its sealed tails, then the open one).
    pub async fn segment(&self, device: &str, index: usize) -> Result<Vec<Vec<u8>>> {
        let Some(log) = self.manifest.logs.iter().find(|l| l.device == device) else {
            return Ok(Vec::new());
        };
        let Some((id, count, start)) = log.segments().into_iter().nth(index) else {
            return Ok(Vec::new());
        };
        let plain = self.seal.open(
            &logs::segment_place(device, start),
            &self.store.get(&id).await?,
        )?;
        logs::unframe(&plain, count)
            .ok_or_else(|| Error::of(kind::NOT_VERIFIED, "a segment that is not its records"))
    }

    /// A log's records from record number `from` on, NEWEST SEGMENT FIRST
    /// (each segment's records in their order): `(first record's number,
    /// records)` for each segment that holds any.
    pub async fn since(&self, device: &str, from: u64) -> Result<Vec<(u64, Vec<Vec<u8>>)>> {
        let Some(log) = self.manifest.logs.iter().find(|l| l.device == device) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for (index, (_, count, start)) in log.segments().into_iter().enumerate().rev() {
            if start + count as u64 <= from {
                break;
            }
            let records = self.segment(device, index).await?;
            let skip = from.saturating_sub(start) as usize;
            out.push((
                start + skip as u64,
                records.into_iter().skip(skip).collect(),
            ));
        }
        Ok(out)
    }

    /// How many sealed tails make one closed segment.
    fn tails_a_segment(&self) -> usize {
        self.close_at.div_ceil(self.tail_at.max(1)).max(1)
    }

    /// Whether this device's log has enough sealed tails to make a closed
    /// segment of (`merge` would write one).
    pub fn merge_due(&self) -> bool {
        self.tail_at < self.close_at && self.mine().tails.len() >= self.tails_a_segment()
    }

    /// MAKES ONE CLOSED SEGMENT OF THE OLDEST SEALED TAILS of this
    /// device's log, where there are enough (`merge_due`): their records
    /// are read, written once as one block, and the root moved to a
    /// manifest that names it in their stead; then the tails are dropped.
    /// ONE REWRITE FOR EVERY `close_at` BYTES OF RECORDS, AND NOT ON THE
    /// PERSON'S SEND PATH: an app calls this when it opens or is idle.
    /// False: nothing was due. Stopped anywhere before the root moves, it
    /// changed nothing (the block it stored is the one the next try
    /// stores); stopped after, the log is merged and only the drop of the
    /// old tails is left undone.
    pub async fn merge(
        &mut self,
        memory: &mut Memory,
        holds: impl Fn(&[u8], &[u8]) -> bool,
    ) -> Result<bool> {
        let out = self.merge_once(memory, &holds).await;
        if out.is_err() {
            self.store.read = false;
        }
        out
    }

    async fn merge_once(
        &mut self,
        memory: &mut Memory,
        holds: &impl Fn(&[u8], &[u8]) -> bool,
    ) -> Result<bool> {
        if !self.store.read {
            self.refresh(memory).await?;
        }
        if !self.merge_due() {
            return Ok(false);
        }
        let mut log = self.mine();
        let device = self.device.clone();
        let first = log.closed.len();
        let start = log.closed.iter().map(|s| s.records as u64).sum::<u64>();
        // As many of the oldest tails as make a segment and fit one block.
        let mut records: Vec<Vec<u8>> = Vec::new();
        let mut taken = 0usize;
        for n in 0..self.tails_a_segment() {
            let more = self.segment(&device, first + n).await?;
            let size = logs::frame(&records).len() + logs::frame(&more).len();
            if taken > 0 && size + 4096 > MAX_BLOCK {
                break;
            }
            records.extend(more);
            taken += 1;
        }
        let id = if taken == 1 {
            // One tail alone is a segment as it is: its place is the same, nothing is written.
            log.tails[0].id.clone()
        } else {
            self.store
                .put(
                    &self
                        .seal
                        .seal(&logs::segment_place(&device, start), &logs::frame(&records))?,
                )
                .await?
        };
        log.closed.push(Segment {
            id,
            records: records.len() as u32,
        });
        log.tails.drain(..taken);
        let mut mine = self.manifest.clone();
        mine.logs.retain(|l| l.device != self.device);
        mine.logs.push(log);
        self.commit(mine, Vec::new(), true, memory, holds).await?;
        Ok(true)
    }

    /// APPENDS records to this device's log and moves the root to a
    /// manifest that has them: the open segment stored again (closed
    /// where it reached `close_at`), the manifest, the root; a refused
    /// move is merged (`logs::unite`, the extra entry by `holds`) and
    /// asked again. Then what nothing names any more is deleted.
    /// `extra`: the app's new extra entry and the blocks it names (stored
    /// by the app already), or None to leave it.
    pub async fn append(
        &mut self,
        records: Vec<Vec<u8>>,
        extra: Extra,
        memory: &mut Memory,
        holds: impl Fn(&[u8], &[u8]) -> bool,
    ) -> Result<Appended> {
        let had = self.opened.then_some(self.open.len());
        let out = self.append_once(records, extra, memory, &holds).await;
        if out.is_err() {
            // NOTHING OF A FAILED APPEND STAYS in this device's picture: the caller appends the same records again.
            match had {
                Some(had) => self.open.truncate(had),
                None => self.opened = false,
            }
            self.store.read = false;
            return out;
        }
        // AN APP THAT NEVER CALLS `merge` (it is never idle) is not left with a list of tails that grows without
        // end: at four segments' worth the oldest are merged here, on this append. (A merge that fails is not
        // this append's failure: the records are in a root the host signed.)
        if self.tail_at < self.close_at && self.mine().tails.len() >= 4 * self.tails_a_segment() {
            let _ = self.merge(memory, &holds).await;
        }
        out
    }

    async fn append_once(
        &mut self,
        records: Vec<Vec<u8>>,
        extra: Extra,
        memory: &mut Memory,
        holds: &impl Fn(&[u8], &[u8]) -> bool,
    ) -> Result<Appended> {
        if !self.store.read {
            self.refresh(memory).await?;
        }
        let mut log = self.mine();
        let index = log.closed.len() + log.tails.len();
        if !self.opened {
            self.open = if log.open.is_empty() {
                Vec::new()
            } else {
                self.segment(&self.device.clone(), index).await?
            };
            self.opened = true;
        }
        let was_open = log.open.clone();
        self.open.extend(records);
        let run = logs::frame(&self.open);
        // The open segment is sealed at the smaller of the two sizes: as a small tail (to be merged later), or,
        // where no tail is smaller than a segment, as a closed segment.
        let small = self.tail_at < self.close_at;
        let closes = run.len() >= self.tail_at.min(self.close_at);
        let id = if self.open.is_empty() {
            Vec::new()
        } else {
            self.store
                .put(
                    &self
                        .seal
                        .seal(&logs::segment_place(&self.device, log.sealed()), &run)?,
                )
                .await?
        };
        if closes {
            let sealed = Segment {
                id,
                records: self.open.len() as u32,
            };
            if small {
                log.tails.push(sealed);
            } else {
                log.closed.push(sealed);
            }
            log.open = Vec::new();
            log.open_records = 0;
        } else {
            log.open = id;
            log.open_records = self.open.len() as u32;
        }
        let mut mine = self.manifest.clone();
        mine.logs.retain(|l| l.device != self.device);
        mine.logs.push(log);
        if let Some((entry, blocks)) = extra {
            mine.extra = entry;
            mine.extra_blocks = blocks;
        }
        // (The order to drop is signed when `DROP_AT` blocks wait, and when a closed segment is written.)
        let (sequence, ack) = self
            .commit(mine, was_open, closes && !small, memory, holds)
            .await?;
        if closes {
            self.open.clear();
        }
        Ok(Appended {
            sequence,
            ack,
            records: self.mine().records(),
            closed: closes,
        })
    }

    /// MOVES THE ROOT to `mine` (this device's change on the manifest it
    /// read), united with what the host holds where another device moved
    /// the root meanwhile; then gives what nothing names any more to be
    /// dropped. Returns the root's sequence and the host's signed answer.
    async fn commit(
        &mut self,
        mine: Manifest,
        was_open: Vec<u8>,
        flush: bool,
        memory: &mut Memory,
        holds: &impl Fn(&[u8], &[u8]) -> bool,
    ) -> Result<(u64, Vec<u8>)> {
        let before = self.manifest.clone();
        let mut old_top = self.store.last.root.clone();
        for _ in 0..TRIES {
            let united = logs::unite(&mine, &self.manifest, &self.device, holds).map_err(|d| {
                Error::of(
                    kind::WENT_BACK,
                    format!("the log of {} is not the one this device read", d.0),
                )
            })?;
            let sequence = self.store.last.sequence + 1;
            let top = self
                .store
                .put(
                    &self
                        .seal
                        .seal(&logs::manifest_place(sequence), &psio::to_pssz(&united))?,
                )
                .await?;
            let bytes = 0;
            match self
                .store
                .move_root(&top, bytes, united.logs.len() as u32)
                .await?
            {
                Moved::Taken(now) => {
                    logs::remember(memory, now.sequence, &united)
                        .map_err(|back| Error::of(kind::WENT_BACK, back.0))?;
                    // What nothing names any more: the open segment's earlier copy, merged tails, the earlier top block, a replaced extra.
                    let mut gone = logs::dropped(&before, &united);
                    gone.extend(logs::dropped(&self.manifest, &united));
                    if !was_open.is_empty() && !logs::named(&united).contains(&was_open) {
                        gone.push(was_open.clone());
                    }
                    if !old_top.is_empty() && old_top != top {
                        gone.push(old_top);
                    }
                    gone.sort();
                    gone.dedup();
                    // (A drop that fails or waits costs room, never a record: it is not this change's failure.)
                    let _ = self.store.delete(&gone).await;
                    if flush {
                        let _ = self.store.flush().await;
                    }
                    self.manifest = united;
                    return Ok((now.sequence, now.ack));
                }
                Moved::Stale => {
                    // Another device moved the root: its manifest is read and united with this change; this try's top block goes.
                    let _ = self.store.delete(&[top]).await;
                    self.refresh(memory).await?;
                    old_top = self.store.last.root.clone();
                }
            }
        }
        Err(Error::of(
            kind::BUSY,
            "other devices kept writing: try again",
        ))
    }
}
