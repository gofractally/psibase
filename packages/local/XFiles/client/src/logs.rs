//! LOGS FOR EACH DEVICE: the layout an app with its own history makes its
//! top block (`XFILES.md`, "Many writers, logs for each device"), and the
//! rules that need no host: uniting two manifests, what a reader refuses,
//! which blocks nothing names any more, how records lie in a segment.
//! Nothing here seals or opens anything: the app's bytes pass through.

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const VERSION: u32 = 1;

/// THE OPEN TAIL IS KEPT SMALL: it is the one block of a log that is
/// stored again whole at every append, and the person pays the host for
/// those bytes. At this many bytes of records it is sealed as it is (a
/// `tail`: no rewrite) and a new one begun; sealed tails are later made
/// one closed segment by ONE rewrite (`Logs::merge`), when the app is
/// idle. An append therefore re-sends at most about this much, whatever
/// the size of a closed segment.
pub const TAIL_AT: usize = 16 * 1024;

/// A sealed segment: one block, never changed again.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Segment {
    /// The block's content id (binary).
    pub id: Vec<u8>,
    /// How many records it holds.
    pub records: u32,
}

/// One device's log. Only that device writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Log {
    /// The app's id for the device (Chat: 32 hex digits).
    pub device: String,
    pub closed: Vec<Segment>,
    /// Sealed small tails that follow the closed segments, oldest first:
    /// each was the open segment when it reached `TAIL_AT`. The first of
    /// them are replaced by one closed segment when they are merged.
    pub tails: Vec<Segment>,
    /// The open segment's block (stored again under a new id as it
    /// grows), or empty: there is none.
    pub open: Vec<u8>,
    /// The records of the open segment.
    pub open_records: u32,
}

impl Log {
    /// Every record of the log.
    pub fn records(&self) -> u64 {
        self.sealed() + self.open_records as u64
    }
    /// The records in closed segments and sealed tails.
    pub fn sealed(&self) -> u64 {
        self.closed
            .iter()
            .chain(self.tails.iter())
            .map(|s| s.records as u64)
            .sum()
    }
    /// Every segment in the log's order (closed, tails, the open one):
    /// its block, its records, and the number of its first record.
    pub fn segments(&self) -> Vec<(Vec<u8>, u32, u64)> {
        let mut at = 0u64;
        self.closed
            .iter()
            .chain(self.tails.iter())
            .map(|s| (s.id.clone(), s.records))
            .chain((!self.open.is_empty()).then(|| (self.open.clone(), self.open_records)))
            .map(|(id, records)| {
                let start = at;
                at += records as u64;
                (id, records, start)
            })
            .collect()
    }
}

/// THE APP'S TOP BLOCK, as the app seals it: what the root names.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Manifest {
    pub version: u32,
    /// In the order of the devices' ids, each once.
    pub logs: Vec<Log>,
    /// The app's one entry beside the logs (Chat: its snapshot), as the
    /// app packs it; empty: none. Of two, the app says which holds.
    pub extra: Vec<u8>,
    /// The block ids `extra` names, so that the library knows what is
    /// still named without reading `extra`.
    pub extra_blocks: Vec<Vec<u8>>,
}

/// Why two manifests are not united: a log's closed segments in one are
/// not the beginning of the same log's in the other. This code never
/// writes such a pair; a host that answers one is answering with a copy
/// that was never the account's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diverged(pub String);

/// The place of a block, for the app to bind into its seal: a host
/// cannot pass one block off as another. A segment's place is THE NUMBER
/// OF ITS FIRST RECORD in its log, which never changes: not while the
/// open segment grows, not when it is sealed as a tail, not when the
/// tails before it are merged.
pub fn segment_place(device: &str, first_record: u64) -> Vec<u8> {
    format!("log|{device}|{first_record}").into_bytes()
}
pub fn manifest_place(sequence: u64) -> Vec<u8> {
    format!("manifest|{sequence}").into_bytes()
}

fn longer<'a>(a: &'a Log, b: &'a Log) -> Result<&'a Log, Diverged> {
    let (short, long) = if a.closed.len() <= b.closed.len() {
        (a, b)
    } else {
        (b, a)
    };
    if long.closed[..short.closed.len()] != short.closed[..] {
        return Err(Diverged(a.device.clone()));
    }
    if a.closed.len() != b.closed.len() {
        // The one with more closed segments merged tails the other still lists: it is the later, and it has
        // every record the other has.
        if long.records() < short.records() {
            return Err(Diverged(a.device.clone()));
        }
        return Ok(long);
    }
    // The same closed segments: of the tails one list is the beginning of the other; then the one with more
    // tails, or with more records in its open segment, is the later.
    let (few, many) = if a.tails.len() <= b.tails.len() {
        (a, b)
    } else {
        (b, a)
    };
    if many.tails[..few.tails.len()] != few.tails[..] {
        return Err(Diverged(a.device.clone()));
    }
    Ok(
        if a.tails.len() == b.tails.len() && a.open_records >= b.open_records {
            a
        } else {
            many
        },
    )
}

/// THE UNION of what this device is about to write (`mine`) and what the
/// host holds (`theirs`). `me`: this device; its log is taken from `mine`
/// (nobody else writes it). Every other log: the longer of the two. The
/// extra entry: `holds(mine, theirs)` says whether mine does.
pub fn unite(
    mine: &Manifest,
    theirs: &Manifest,
    me: &str,
    holds: impl Fn(&[u8], &[u8]) -> bool,
) -> Result<Manifest, Diverged> {
    let mut logs: Vec<Log> = Vec::new();
    for log in mine.logs.iter().chain(theirs.logs.iter()) {
        match logs.iter_mut().find(|l| l.device == log.device) {
            None => logs.push(log.clone()),
            // (Mine came first: for this device's own log the other copy is only checked.)
            Some(have) if have.device == me => {
                longer(have, log)?;
            }
            Some(have) => *have = longer(have, log)?.clone(),
        }
    }
    logs.sort_by(|a, b| a.device.cmp(&b.device));
    let mine_holds =
        theirs.extra.is_empty() || (!mine.extra.is_empty() && holds(&mine.extra, &theirs.extra));
    let (extra, extra_blocks) = if mine_holds {
        (mine.extra.clone(), mine.extra_blocks.clone())
    } else {
        (theirs.extra.clone(), theirs.extra_blocks.clone())
    };
    Ok(Manifest {
        version: VERSION,
        logs,
        extra,
        extra_blocks,
    })
}

/// Every block a manifest names.
pub fn named(manifest: &Manifest) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = manifest
        .logs
        .iter()
        .flat_map(|l| {
            l.closed
                .iter()
                .chain(l.tails.iter())
                .map(|s| s.id.clone())
                .chain((!l.open.is_empty()).then(|| l.open.clone()))
        })
        .collect();
    out.extend(manifest.extra_blocks.iter().cloned());
    out
}

/// The blocks `old` names and `new` does not: what is deleted at the host
/// after the root has moved to `new`.
pub fn dropped(old: &Manifest, new: &Manifest) -> Vec<Vec<u8>> {
    let kept = named(new);
    named(old)
        .into_iter()
        .filter(|id| !kept.contains(id))
        .collect()
}

/// WHAT A DEVICE REMEMBERS of an (host, account, app): kept by the app in
/// its own tables (pssz), handed to the library with every read.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Memory {
    /// The highest root sequence seen.
    pub sequence: u64,
    /// Each log's closed segments and sealed tails, as last seen.
    pub logs: Vec<Log>,
}

/// A root that is behind what this device has seen, or a log that lost a
/// closed segment, a sealed tail or records: `went-back` (the host answered with an older copy).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WentBack(pub String);

/// Takes a root into the memory, or refuses it.
pub fn remember(memory: &mut Memory, sequence: u64, manifest: &Manifest) -> Result<(), WentBack> {
    if sequence < memory.sequence {
        return Err(WentBack(format!(
            "the host answered root {sequence}; this device has seen {}",
            memory.sequence
        )));
    }
    for seen in &memory.logs {
        let now = manifest.logs.iter().find(|l| l.device == seen.device);
        if !now.is_some_and(|now| {
            now.closed.len() >= seen.closed.len()
                && now.closed[..seen.closed.len()] == seen.closed[..]
                // Tails are merged into a closed segment (then there are more closed and no fewer sealed
                // records); with the same closed segments the tails seen are the beginning of the tails now.
                && now.sealed() >= seen.sealed()
                && (now.closed.len() > seen.closed.len()
                    || (now.tails.len() >= seen.tails.len()
                        && now.tails[..seen.tails.len()] == seen.tails[..]))
        }) {
            return Err(WentBack(format!(
                "the log of {} lost a closed segment",
                seen.device
            )));
        }
    }
    memory.sequence = sequence;
    memory.logs = manifest
        .logs
        .iter()
        .map(|l| Log {
            device: l.device.clone(),
            closed: l.closed.clone(),
            tails: l.tails.clone(),
            ..Log::default()
        })
        .collect();
    Ok(())
}

/// The records of a segment as one run of bytes: each `u32 length (LE) |
/// bytes`. (The app seals the run, and pads it if it hides lengths.)
pub fn frame(records: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::with_capacity(records.iter().map(|r| r.len() + 4).sum());
    for record in records {
        out.extend_from_slice(&(record.len() as u32).to_le_bytes());
        out.extend_from_slice(record);
    }
    out
}

/// The first `count` records of a run (what follows them, an app's
/// padding, is not read). None: the run is not `count` records.
pub fn unframe(mut run: &[u8], count: u32) -> Option<Vec<Vec<u8>>> {
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let length = u32::from_le_bytes(run.get(..4)?.try_into().ok()?) as usize;
        out.push(run.get(4..4 + length)?.to_vec());
        run = &run[4 + length..];
    }
    Some(out)
}
