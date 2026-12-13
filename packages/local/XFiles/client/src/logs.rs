//! LOGS FOR EACH DEVICE: the layout an app with its own history makes its
//! top block (`XFILES.md`, "Many writers, logs for each device"), and the
//! rules that need no host: uniting two manifests, what a reader refuses,
//! which blocks nothing names any more, how records lie in a segment.
//! Nothing here seals or opens anything: the app's bytes pass through.

use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const VERSION: u32 = 1;

/// A closed segment: one block, never changed again.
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
    /// The open segment's block (stored again under a new id as it
    /// grows), or empty: there is none.
    pub open: Vec<u8>,
    /// The records of the open segment.
    pub open_records: u32,
}

impl Log {
    /// Every record of the log.
    pub fn records(&self) -> u64 {
        self.closed.iter().map(|s| s.records as u64).sum::<u64>() + self.open_records as u64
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
/// cannot pass one block off as another.
pub fn segment_place(device: &str, index: usize) -> Vec<u8> {
    format!("log|{device}|{index}").into_bytes()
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
    // The same closed segments: the one with more records in its open segment is the later.
    Ok(
        if a.closed.len() == b.closed.len() && a.open_records >= b.open_records {
            a
        } else {
            long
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
    /// Each log's closed segments, as last seen.
    pub logs: Vec<Log>,
}

/// A root that is behind what this device has seen, or a log that lost a
/// closed segment: `went-back` (the host answered with an older copy).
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
