//! A HOST AS A STORE, FROM A PLUGIN: blocks by content id and the one
//! root, for the app this plugin is, with no page asking; and on them the
//! logs of `crate::logs`. The same wasm does this in the dock and under
//! clpsi: how a request leaves is `Transport` (`Outside`: the platform's
//! one way out for a plugin, in an envelope, `XFILES.md` `POST /v1/as`).
//!
//! The app seals (`Seal`): this crate has no key for an app's blocks.

use crate::logs::{self, Log, Manifest, Memory, Segment};
use crate::{host_hello, host_open, host_root, host_seen, Change};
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
    /// A root update named a block the host does not keep for the account
    /// (its time passed before the update, or it was never sent): what
    /// was being written is written again.
    pub const NOT_STORED: &str = "not-stored";
    /// The host frees what is stored and not yet named sooner than an
    /// hour: nothing is stored there (`wire::live::MIN_WINDOW_MS`).
    pub const WINDOW_TOO_SHORT: &str = "window-too-short";
    /// More blocks change than one root update carries.
    pub const TOO_MANY: &str = "too-many";
    /// The read door's one answer: no such block of that account's, or
    /// it is not this account's to read.
    pub const NOT_LISTED: &str = "not-listed";
    /// Asked too often: later.
    pub const TOO_OFTEN: &str = "too-often";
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
    /// The update adopts blocks the host does not keep for the account
    /// (these, at most 64 named): they are stored (again), and the update
    /// signed again. Nothing was applied.
    NotStored(Vec<Vec<u8>>),
    /// What this device takes the root before to name is not what the
    /// host keeps live: `move_root_to` makes the update against the
    /// host's own list. Nothing was applied.
    Mismatch,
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
    /// How long the host keeps a block that no root update has adopted
    /// yet, as it publishes it (`/whoami`).
    pub window_ms: u64,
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
        Self::open_at(domain, transport, false).await
    }

    /// `open`, and where `test_host`: at a host that says it is set up
    /// for tests (`feature::TEST_WINDOW`) a window under an hour is
    /// taken. For walks and tests; no app passes true.
    pub async fn open_at(domain: &str, transport: T, test_host: bool) -> Result<Store<T>> {
        // WHAT THE HOST PUBLISHES OF ITSELF, before anything is stored there: it keeps a live set, and what is
        // stored and not yet named by a root is kept for an hour at least (a slow upload must not lose its first
        // blocks before its root update).
        let said = transport
            .send(
                domain,
                wire::Enveloped {
                    method: "GET".into(),
                    path: "/whoami".into(),
                    ..Default::default()
                },
            )
            .await?;
        let who: wire::WhoAmI = (said.status == 200)
            .then(|| psio::from_pssz(&said.body).ok())
            .flatten()
            .ok_or_else(|| fault(domain, "asking what it keeps", &said))?;
        let has = |word: &str| who.features.iter().any(|f| f == word);
        if !has(wire::feature::LIVE_SET) {
            return Err(Error::new(format!(
                "{domain} does not free blocks by itself (no `live-set`): nothing is stored there by this version"
            )));
        }
        if !wire::live::window_ok(who.window_ms, test_host && has(wire::feature::TEST_WINDOW)) {
            return Err(Error::of(
                kind::WINDOW_TOO_SHORT,
                format!(
                    "{domain} keeps a block that is not yet named for {} seconds only: under an hour nothing is stored there",
                    who.window_ms / 1000
                ),
            ));
        }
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
            window_ms: who.window_ms,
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

    /// A RAW BLOCK THAT `account` KEEPS IN `app`, through the read door
    /// (`GET /read/<account>/<app>/<id>`), whole, checked to be the bytes
    /// its id names. The host answers where the block's owner lets the
    /// signed-in account read it, and charges whom its read level says.
    /// What is not there and what may not be read are one failure
    /// ([`kind::NOT_LISTED`]).
    pub async fn read_block(&self, account: &str, app: &str, cid: &[u8]) -> Result<Vec<u8>> {
        if !matches!(wire::cid_parts(cid), Some((wire::CODEC_RAW, _))) {
            return Err(Error::new("a raw block's content id is asked for"));
        }
        let answer = self
            .call(
                "GET",
                format!("/read/{account}/{app}/{}", wire::cid_text(cid)),
                Vec::new(),
                String::new(),
            )
            .await?;
        if answer.status == 404 || answer.status == 401 {
            return Err(Error::of(
                kind::NOT_LISTED,
                format!("{} has no such block that this account may read", self.domain),
            ));
        }
        if answer.status != 200 {
            return Err(fault(&self.domain, "reading a block", &answer));
        }
        if wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(&answer.body)) != cid {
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

    /// THE HOST'S PASS TO THE NETWORK'S TRACKER for the video whose
    /// manifest block is `manifest` (`POST /swarm-pass`), as the text a
    /// socket's address carries. Given where the signed-in account may
    /// read that block here; good once, for seconds. NOT CHECKED HERE:
    /// the tracker checks it, and a pass that does not check admits
    /// nobody.
    pub async fn swarm_pass(&self, manifest: &[u8]) -> Result<String> {
        let answer = self
            .call(
                "POST",
                "/swarm-pass".into(),
                psio::to_pssz(&wire::SwarmPassAsk { manifest: manifest.to_vec() }),
                String::new(),
            )
            .await?;
        if answer.status == 404 {
            return Err(Error::of(
                kind::NOT_LISTED,
                format!("{} has no such block that this account may read", self.domain),
            ));
        }
        if answer.status == 429 && answer.state == wire::state::TOO_OFTEN {
            return Err(Error::of(kind::TOO_OFTEN, "asked for swarm passes too often"));
        }
        if answer.status != 200 {
            return Err(fault(&self.domain, "asking for a swarm pass", &answer));
        }
        let signed: wire::SignedSwarmPass = psio::from_pssz(&answer.body)
            .map_err(|_| Error::new(format!("{} answered what is no swarm pass", self.domain)))?;
        Ok(wire::swarm_pass_text(&signed))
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
    /// this app, over the root AND what it adopts and releases
    /// (`wire::live::delta` of what the root before names and what this
    /// one does, the root's own block included). The host takes all of it
    /// or none. `bytes`, `files`: what the account says it keeps.
    pub async fn move_root(
        &mut self,
        root: &[u8],
        bytes: u64,
        files: u32,
        adopt: &[Vec<u8>],
        release: &[Vec<u8>],
        shares: &[wire::Share],
    ) -> Result<Moved> {
        if !self.read {
            self.root().await?;
        }
        self.order(
            root,
            bytes,
            files,
            Change::Lists {
                adopt: adopt.to_vec(),
                release: release.to_vec(),
            },
            shares,
        )
        .await
    }

    /// WHO MAY READ BLOCKS THAT ARE LIVE ALREADY: the account's signed
    /// permission orders, at most 2,048 blocks in each, signed at the
    /// root this store last read. False: the root moved (or a later
    /// order was taken first); the caller reads again and decides again.
    /// (Blocks being adopted get their level in the root order itself:
    /// `move_root`'s `shares`.)
    pub async fn permit(&mut self, cids: &[Vec<u8>], read: u8, readers: &[String]) -> Result<bool> {
        if !self.read {
            self.root().await?;
        }
        for some in cids.chunks(wire::live::ORDER_IDS) {
            let body = crate::sign_permit(
                self.domain.clone(),
                self.last.sequence,
                some.to_vec(),
                read,
                readers.to_vec(),
            )
            .await?;
            let answer = self
                .call("POST", "/permission".into(), body, String::new())
                .await?;
            match answer.status {
                200 => {}
                409 => {
                    self.read = false;
                    return Ok(false);
                }
                _ => return Err(fault(&self.domain, "saying who may read", &answer)),
            }
        }
        Ok(true)
    }

    /// THE REPAIR, after `Moved::Mismatch` and never otherwise: the same
    /// move, with its lists made against WHAT THE HOST KEEPS LIVE (its own
    /// list, read here) in place of what this device remembered. `named`:
    /// everything the new root names, its own block included.
    ///
    /// ONLY AGAINST THE ROOT THE CALLER BUILT FROM. `named` was made from
    /// the root this store last read. The root is read again here; where
    /// it is another (a second device moved it between the refusal and
    /// now), NOTHING IS SIGNED: an order made from the host's own list
    /// would be taken, and would release what that device just adopted.
    /// The answer is `Moved::Stale`, and the caller builds again from the
    /// new root. (A move after this read and before the order is the
    /// host's to refuse: the order names the root it follows.)
    pub async fn move_root_to(
        &mut self,
        root: &[u8],
        bytes: u64,
        files: u32,
        named: &[Vec<u8>],
        shares: &[wire::Share],
    ) -> Result<Moved> {
        let (built_from, was_read) = (self.last.sequence, self.read);
        if !was_read || self.root().await?.sequence != built_from {
            self.read = false;
            return Ok(Moved::Stale);
        }
        let live = self
            .kept()
            .await?
            .0
            .into_iter()
            .filter(|block| block.live)
            .map(|block| block.cid)
            .collect();
        self.order(
            root,
            bytes,
            files,
            Change::Whole {
                named: named.to_vec(),
                live,
            },
            shares,
        )
        .await
    }

    async fn order(
        &mut self,
        root: &[u8],
        bytes: u64,
        files: u32,
        change: Change,
        shares: &[wire::Share],
    ) -> Result<Moved> {
        let update = match host_root(
            self.domain.clone(),
            self.last.ack.clone(),
            root.to_vec(),
            bytes,
            files,
            change,
            shares,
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
        match (answer.status, answer.state.as_str()) {
            (200, _) => {}
            (409, _) => {
                self.read = false;
                return Ok(Moved::Stale);
            }
            (422, wire::state::NOT_STORED) => {
                return Ok(Moved::NotStored(
                    psio::from_pssz::<wire::live::Missing>(&answer.body)
                        .map(|missing| missing.cids)
                        .unwrap_or_default(),
                ))
            }
            (422, wire::state::MISMATCH | wire::state::NOT_LIVE) => return Ok(Moved::Mismatch),
            (413, _) => {
                return Err(Error::of(
                    kind::TOO_MANY,
                    "more blocks change than one root update carries",
                ))
            }
            _ => return Err(fault(&self.domain, "moving the root", &answer)),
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
        self.manifest = manifest;
        Ok(now)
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
        self.commit(mine, memory, holds).await?;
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
        let (sequence, ack) = self.commit(mine, memory, holds).await?;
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
    /// the root meanwhile. THE UPDATE ITSELF SAYS WHAT IS KEPT: it adopts
    /// what the new manifest names that the one before did not (with the
    /// manifest's own block) and releases the reverse, so a block nothing
    /// names any more is gone with the move and no device is left to
    /// clear it. Returns the root's sequence and the host's signed answer.
    async fn commit(
        &mut self,
        mine: Manifest,
        memory: &mut Memory,
        holds: &impl Fn(&[u8], &[u8]) -> bool,
    ) -> Result<(u64, Vec<u8>)> {
        let all = |manifest: &Manifest, top: &[u8]| {
            let mut named = logs::named(manifest);
            if !top.is_empty() {
                named.push(top.to_vec());
            }
            named
        };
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
            // (`self.manifest` is the manifest of the root this store last read, `last.root` its block.)
            let now_named = all(&united, &top);
            let (adopt, release) =
                wire::live::delta(&all(&self.manifest, &self.store.last.root), &now_named);
            let files = united.logs.len() as u32;
            let mut moved = self
                .store
                .move_root(&top, 0, files, &adopt, &release, &[])
                .await?;
            if matches!(moved, Moved::Mismatch) {
                // This device's picture of what the host keeps live was wrong: once, against the host's own.
                moved = self
                    .store
                    .move_root_to(&top, 0, files, &now_named, &[])
                    .await?;
            }
            match moved {
                Moved::Taken(now) => {
                    logs::remember(memory, now.sequence, &united)
                        .map_err(|back| Error::of(kind::WENT_BACK, back.0))?;
                    self.manifest = united;
                    return Ok((now.sequence, now.ack));
                }
                // Another device moved the root: its manifest is read and united with this change. (This try's top
                // block was stored and is not adopted: the host frees it at its time.)
                Moved::Stale => {
                    self.refresh(memory).await?;
                }
                // A block of this change is not at the host (any more): the caller writes the change again.
                Moved::NotStored(_) => {
                    return Err(Error::of(
                        kind::NOT_STORED,
                        format!(
                            "{} no longer keeps a block of this change: write it again",
                            self.store.domain
                        ),
                    ))
                }
                Moved::Mismatch => {
                    return Err(Error::of(
                        kind::NOT_VERIFIED,
                        format!(
                            "{} does not keep the blocks its own list says it keeps",
                            self.store.domain
                        ),
                    ))
                }
            }
        }
        Err(Error::of(
            kind::BUSY,
            "other devices kept writing: try again",
        ))
    }
}
