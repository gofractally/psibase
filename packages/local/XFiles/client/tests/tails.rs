//! THE OPEN TAIL IS SMALL, AND SMALL TAILS ARE MERGED LATER: what an
//! append sends at the start, the middle and the end of a tail; reading
//! across sealed tails; a merge (one rewrite, off the send path), reading
//! after it, on the device that merged and on another; a merge that stops
//! before the root moves, and one that stops after; a merge while another
//! device writes; an app that never merges. Against the played host.

mod played;
use played::{serve, Wire, CHAIN_HEX, CUT, DOMAIN, NODE, NOW};
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Error, Result};
use xfiles_client::logs::{self, Log, Manifest, Memory, Segment};
use xfiles_client::store::{Logs, Seal, Store};

struct Bound;
impl Seal for Bound {
    fn seal(&self, place: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
        Ok([&[place.len() as u8][..], place, plain].concat())
    }
    fn open(&self, place: &[u8], block: &[u8]) -> Result<Vec<u8>> {
        let at = 1 + *block.first().ok_or_else(|| Error::new("empty"))? as usize;
        if block.get(1..at) != Some(place) {
            return Err(Error::new("a block that is not of this place"));
        }
        Ok(block[at..].to_vec())
    }
}
fn check(ok: bool, what: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(format!("NOT SO: {what}")))
    }
}
fn record(n: usize) -> Vec<u8> {
    (0..150).map(|i| (n * 31 + i) as u8).collect()
}
fn sent() -> u64 {
    NODE.with(|n| n.borrow().sent)
}
fn stored() -> usize {
    NODE.with(|n| n.borrow().blocks.len())
}
/// Every record of a log, oldest first, as a reader gets it.
async fn all(reader: &Logs<Wire, Bound>, device: &str) -> Result<Vec<Vec<u8>>> {
    let mut segments = reader.since(device, 0).await?;
    segments.reverse();
    Ok(segments.into_iter().flat_map(|(_, r)| r).collect())
}

/// A tail is sealed at 600 bytes of records (4 records of 150 with their lengths); 4 tails make a segment.
const TAIL: usize = 600;
const SEGMENT: usize = 2400;

async fn walk() -> Result<String> {
    let holds = |mine: &[u8], theirs: &[u8]| mine > theirs;
    let logs_of = |device: &'static str| async move {
        let mut logs = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, device, SEGMENT);
        logs.tail_at = TAIL;
        Ok::<_, Error>(logs)
    };
    let mut a = logs_of("aaaa").await?;
    let mut seen_a = Memory::default();
    let mut written: Vec<Vec<u8>> = Vec::new();

    // ---- WHAT AN APPEND SENDS: never more than a tail and the manifest, wherever in the tail it falls
    let mut costs = Vec::new();
    for n in 0..12 {
        let before = sent();
        let did = a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
        costs.push(sent() - before);
        check(
            did.closed == (n % 4 == 3),
            "a tail is sealed at every fourth record",
        )?;
        check(
            did.records == n as u64 + 1,
            "the count of the log's records",
        )?;
    }
    let mine = |l: &Logs<Wire, Bound>| {
        l.manifest
            .logs
            .iter()
            .find(|l| l.device == "aaaa")
            .cloned()
            .unwrap()
    };
    check(
        mine(&a).tails.len() == 3 && mine(&a).closed.is_empty() && mine(&a).open.is_empty(),
        "three sealed tails, no closed segment, no open one",
    )?;
    // The fifth append (a new tail) sends about what the first did; the eighth (the tail at its largest) a tail's worth more.
    check(
        costs[4] < costs[0] + 200
            && costs[7] < costs[4] + TAIL as u64 + 100
            && costs[11] < costs[3] + 200,
        &format!("what an append sends does not grow with the log: {costs:?}"),
    )?;
    check(!a.merge_due(), "three tails are not yet a segment")?;
    check(
        !a.merge(&mut seen_a, holds).await?,
        "and merging does nothing",
    )?;

    // ---- READING ACROSS SEALED TAILS AND THE OPEN ONE, on another device
    for n in 12..14 {
        a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
    }
    played::device(1);
    let mut b = logs_of("bbbb").await?;
    let mut seen_b = Memory::default();
    b.refresh(&mut seen_b).await?;
    check(
        all(&b, "aaaa").await? == written,
        "every record, in order, across three tails and the open one",
    )?;
    let read = b.since("aaaa", 6).await?;
    check(
        read.iter()
            .map(|(start, r)| (*start, r.len()))
            .collect::<Vec<_>>()
            == vec![(12, 2), (8, 4), (6, 2)],
        "from record 6 on: the open one, a whole tail, the end of the tail before",
    )?;
    check(
        b.segment("aaaa", 1).await? == written[4..8],
        "one tail by its index",
    )?;
    check(
        b.segment("aaaa", 3).await? == written[12..14] && b.segment("aaaa", 4).await?.is_empty(),
        "the open segment is the last",
    )?;

    // ---- A MERGE THAT STOPS BEFORE THE ROOT MOVES changes nothing, and the next one finishes it
    played::device(0);
    for n in 14..16 {
        a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
    }
    check(
        a.merge_due() && mine(&a).tails.len() == 4,
        "four tails: a segment's worth",
    )?;
    let named_before = logs::named(&a.manifest).len() + 1;
    check(stored() == named_before, "nothing unnamed before the merge")?;
    CUT.with(|cut| *cut.borrow_mut() = Some(("POST", "/root", 0)));
    check(
        a.merge(&mut seen_a, holds).await.is_err(),
        "the merge fails where the root move does not arrive",
    )?;
    CUT.with(|cut| *cut.borrow_mut() = None);
    played::device(1);
    b.refresh(&mut seen_b).await?;
    check(
        all(&b, "aaaa").await? == written
            && b.manifest.logs[0].tails.len() == 4
            && b.manifest.logs[0].closed.is_empty(),
        "after a merge that stopped before the root moved the log is as it was, every record read",
    )?;
    let left = stored() - named_before;
    played::device(0);
    let (before, root_before) = (sent(), a.manifest_sequence());
    check(a.merge(&mut seen_a, holds).await?, "the merge, again")?;
    let merge_sent = sent() - before;
    check(a.manifest_sequence() == root_before + 1, "one root move")?;
    check(
        mine(&a).closed.len() == 1 && mine(&a).closed[0].records == 16 && mine(&a).tails.is_empty(),
        "the four tails are one closed segment of 16 records",
    )?;
    // (The stopped try left its segment and its manifest stored and unnamed: the try that finishes ADOPTS those
    // very blocks, and releases the four tails and the manifest before, in its one update.)
    check(
        left == 2 && stored() == logs::named(&a.manifest).len() + 1,
        &format!("after it nothing unnamed is left, the stopped try's blocks among them ({left} were left by it)"),
    )?;
    check(
        merge_sent < (SEGMENT + 1000) as u64,
        &format!(
            "a merge sends the segment once (and the manifest and the root update): {merge_sent}"
        ),
    )?;

    // ---- READING AFTER A MERGE: the device that merged, and one that last saw the tails
    check(
        all(&a, "aaaa").await? == written,
        "the merging device reads every record",
    )?;
    played::device(1);
    b.refresh(&mut seen_b).await?;
    check(
        all(&b, "aaaa").await? == written && b.segment("aaaa", 0).await? == written[..16],
        "another device takes the merged log (it is not 'went back') and reads every record",
    )?;

    // ---- A MERGE WHILE ANOTHER DEVICE WRITES: both land
    played::device(0);
    for n in 16..32 {
        a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
    }
    played::device(1);
    b.append(vec![record(900)], None, &mut seen_b, holds)
        .await?;
    played::device(0);
    check(
        a.merge(&mut seen_a, holds).await?,
        "a merge over another device's root move",
    )?;
    check(
        mine(&a).closed.len() == 2
            && a.manifest
                .logs
                .iter()
                .any(|l| l.device == "bbbb" && l.records() == 1),
        "the merged segment and the other device's record are both in the root",
    )?;

    // ---- (a) A DEVICE THAT GOES AWAY RIGHT AFTER ITS UPDATE WAS TAKEN LEAVES NOTHING: the update that named the
    // merged segment released the four tails and the manifest before. There is no second step to be cut off.
    for n in 32..48 {
        a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
    }
    // (What the other device's refused tries left stored is there already, and is not this merge's.)
    let unnamed_before = stored() - (logs::named(&a.manifest).len() + 1);
    check(
        a.merge(&mut seen_a, holds).await?,
        "the root moved: the merge is done",
    )?;
    drop(a);
    let mut a = logs_of("aaaa").await?;
    a.refresh(&mut seen_a).await?;
    check(
        mine(&a).closed.len() == 3 && all(&a, "aaaa").await? == written,
        "the device, back, reads every record from three closed segments",
    )?;
    let leftover = stored() - (logs::named(&a.manifest).len() + 1) - unnamed_before;
    check(
        leftover == 0,
        &format!("nothing is left at the host that the root does not name ({leftover})"),
    )?;
    // ...and what the other device's refused tries left goes at its time, by the host's clock, with nobody asking.
    NODE.with(|n| n.borrow_mut().now_ms += xfiles_wire::live::WINDOW_MS + 1);
    a.refresh(&mut seen_a).await?;
    check(
        stored() == logs::named(&a.manifest).len() + 1,
        "after the window the host keeps exactly what the root names",
    )?;

    // ---- AN APP THAT NEVER MERGES: at four segments' worth of tails an append merges the oldest itself
    let mut most = 0;
    for n in 48..48 + 80 {
        a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
        most = most.max(mine(&a).tails.len());
    }
    check(
        most <= 16 && mine(&a).closed.len() > 3,
        &format!("the tails never pass four segments' worth ({most})"),
    )?;
    check(
        all(&a, "aaaa").await? == written,
        "and every record is read",
    )?;

    // ---- WHAT A READER REFUSES: a log that lost a sealed tail, or records in a merge
    let tail = |n: u8| Segment {
        id: vec![n; 36],
        records: 4,
    };
    let log = |closed: Vec<Segment>, tails: Vec<Segment>| Manifest {
        version: logs::VERSION,
        logs: vec![Log {
            device: "aaaa".into(),
            closed,
            tails,
            ..Log::default()
        }],
        ..Manifest::default()
    };
    let mut memory = Memory::default();
    logs::remember(&mut memory, 1, &log(vec![], vec![tail(1), tail(2)]))
        .map_err(|e| Error::new(e.0))?;
    check(
        logs::remember(&mut memory.clone(), 2, &log(vec![], vec![tail(1)])).is_err(),
        "a lost tail is 'went back'",
    )?;
    check(
        logs::remember(&mut memory.clone(), 2, &log(vec![], vec![tail(2), tail(1)])).is_err(),
        "tails in another order are",
    )?;
    check(
        logs::remember(
            &mut memory.clone(),
            2,
            &log(
                vec![Segment {
                    id: vec![9; 36],
                    records: 4,
                }],
                vec![],
            ),
        )
        .is_err(),
        "a merge with fewer records is",
    )?;
    check(
        logs::remember(
            &mut memory.clone(),
            2,
            &log(
                vec![Segment {
                    id: vec![9; 36],
                    records: 8,
                }],
                vec![tail(3)],
            ),
        )
        .is_ok(),
        "a merge with every record, and a new tail, is taken",
    )?;
    let holds_mine = |_: &[u8], _: &[u8]| true;
    check(
        logs::unite(
            &log(vec![], vec![tail(1)]),
            &log(vec![], vec![tail(2)]),
            "bbbb",
            holds_mine,
        )
        .is_err(),
        "two different first tails are not united",
    )?;
    check(
        logs::unite(
            &log(vec![], vec![tail(1), tail(2)]),
            &log(
                vec![Segment {
                    id: vec![9; 36],
                    records: 8,
                }],
                vec![],
            ),
            "bbbb",
            holds_mine,
        )
        .map(|m| m.logs[0].closed.len())
            == Ok(1),
        "of a log with tails and the same log merged, the merged one is the later",
    )?;
    Ok(format!("bytes sent by each of the first twelve appends (a tail is {TAIL} bytes): {costs:?}\na merge of four tails sent {merge_sent} bytes"))
}

mod t {
    psibase_client_plugin::interface! {
        pub trait Api = "chat.tails" {
            fn walk() -> String;
        }
    }
}
struct Plugin;
impl t::ApiHandler for Plugin {
    async fn walk(&self) -> Result<String> {
        walk().await
    }
}
psibase_client_plugin::export! {
    interfaces: [t::api::Tag],
    tables: [xfiles_client::RootSeen],
    dispatch: |m: psibase_client_plugin::Incoming| async move { t::api_dispatch(&Plugin, &m.method, &m.body).await },
}
use __dispatcher as plugin;

#[test]
fn the_open_tail_is_small_and_tails_are_merged_off_the_send_path() {
    broker::reset();
    broker::set_now(NOW);
    played::APP.with(|app| *app.borrow_mut() = "chat");
    broker::login(plugin, "alice", "chat", CHAIN_HEX);
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request: 7,
            from: "chat".to_string(),
            origin: Some("chat".to_string()),
            method: "walk".to_string(),
            body: psio::to_pssz(&()),
            ..Envelope::default()
        },
        plugin,
    );
    let reply = serve(7, |request, body| broker::reply(plugin, request, OK, body));
    assert_ne!(
        reply.method,
        ERROR,
        "{}",
        String::from_utf8_lossy(&reply.body)
    );
    println!("{}", psio::from_pssz::<String>(&reply.body).unwrap());
}
