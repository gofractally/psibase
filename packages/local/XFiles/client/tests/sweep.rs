//! THE SWEEP OF BLOCKS NO ROOT NAMES (`XFILES.md`): a device goes away
//! between a root move and its drop; any other device of the account
//! finds what the host keeps that no root names and drops it with the
//! account's ordinary signed order. What it must never take: a block
//! stored under 24 hours ago (a writer between its store and its root
//! move), a block an outbox permission holds, a block somebody was let
//! read, anything after the root moved, a block another device's log
//! names. Against the played host, whose clock the test moves.

mod played;
use played::{serve, Wire, CHAIN_HEX, CUT, DOMAIN, NODE, NOW};
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Error, Result};
use xfiles_client::logs::{self, Memory};
use xfiles_client::store::{Logs, Seal, Store};
use xfiles_wire as wire;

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
fn stored() -> usize {
    NODE.with(|n| n.borrow().blocks.len())
}
fn has(cid: &[u8]) -> bool {
    NODE.with(|n| n.borrow().blocks.contains_key(&wire::cid_text(cid)))
}
fn clock(ms: u64) {
    NODE.with(|n| n.borrow_mut().now_ms = ms);
}
/// Every record of a log, oldest first, as a reader gets it.
async fn all(reader: &Logs<Wire, Bound>, device: &str) -> Result<Vec<Vec<u8>>> {
    let mut segments = reader.since(device, 0).await?;
    segments.reverse();
    Ok(segments.into_iter().flat_map(|(_, r)| r).collect())
}
/// What the host keeps that the manifest does not name (the root's own block is named).
fn unnamed(logs: &Logs<Wire, Bound>) -> usize {
    stored() - (logs::named(&logs.manifest).len() + 1)
}

const TAIL: usize = 600;
const SEGMENT: usize = 2400;
const HOUR: u64 = 60 * 60 * 1000;

async fn walk() -> Result<String> {
    let holds = |mine: &[u8], theirs: &[u8]| mine > theirs;
    let logs_of = |device: &'static str| async move {
        let mut logs = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, device, SEGMENT);
        logs.tail_at = TAIL;
        Ok::<_, Error>(logs)
    };
    clock(NOW);
    let mut a = logs_of("aaaa").await?;
    let mut seen_a = Memory::default();
    let mut written: Vec<Vec<u8>> = Vec::new();
    for n in 0..16 {
        a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
    }
    a.flush().await?;
    check(
        unnamed(&a) == 0,
        "before the cut the host keeps only what the root names",
    )?;

    // ---- THE CASE IT EXISTS FOR: a merge whose device goes away after the root moved and before the drop.
    CUT.with(|cut| *cut.borrow_mut() = Some(("POST", "/drop", 0)));
    check(
        a.merge(&mut seen_a, holds).await?,
        "the root moved: the merge is done",
    )?;
    drop(a);
    CUT.with(|cut| *cut.borrow_mut() = None);

    // ANOTHER DEVICE of the account, which never knew of those blocks.
    let mut b = logs_of("bbbb").await?;
    let mut seen_b = Memory::default();
    b.refresh(&mut seen_b).await?;
    let left = unnamed(&b);
    check(
        left == 5,
        &format!("the four tails and the top block before are left at the host ({left})"),
    )?;

    // ---- NOTHING STORED WITHIN 24 HOURS IS TAKEN, by the host's clock: at once, and at 23 hours 59 minutes.
    check(
        b.sweep(&mut seen_b).await? == 0 && unnamed(&b) == left,
        "a sweep at once drops nothing",
    )?;
    clock(NOW + 24 * HOUR - 60_000);
    check(
        b.sweep(&mut seen_b).await? == 0 && unnamed(&b) == left,
        "nor one a minute before 24 hours",
    )?;
    clock(NOW + 24 * HOUR);
    check(
        b.sweep(&mut seen_b).await? == 0 && unnamed(&b) == left,
        "nor at 24 hours exactly: MORE than 24 hours",
    )?;

    // ---- A BLOCK STORED AND NOT YET NAMED BY A ROOT (a writer between its store and its root move) IS NEVER
    // SWEPT INSIDE 24 HOURS, though older leftovers beside it are.
    clock(NOW + 25 * HOUR);
    let waiting = b
        .store
        .put(b"stored first; the root that names it has not moved yet")
        .await?;
    // (Storing a block again does not make it new: one of the leftovers is stored again here.)
    let leftover = NODE.with(|n| {
        let n = n.borrow();
        let named = logs::named(&b.manifest);
        n.blocks
            .iter()
            .map(|(id, block)| (wire::cid_from_text(id).unwrap(), block.clone()))
            .find(|(cid, _)| {
                !named.contains(cid)
                    && *cid != waiting
                    && Some(cid) != n.root.as_ref().map(|r| &r.root.root)
            })
            .unwrap()
    });
    check(
        b.store.put(&leftover.1).await? == leftover.0,
        "the same block, stored again",
    )?;
    // ---- BLOCKS UNNAMED FOR A REASON, all older than 24 hours by the time of the last sweep below:
    //   one an outbox permission holds; one anybody signed in may read; one with two accounts on its list.
    let held = b
        .store
        .put(b"an outbox item: named by no root on purpose")
        .await?;
    let open = b.store.put(b"somebody signed in may read this").await?;
    let listed = b.store.put(b"two accounts are on this one's list").await?;
    NODE.with(|n| {
        let mut n = n.borrow_mut();
        n.held.push(wire::cid_text(&held));
        n.shared
            .insert(wire::cid_text(&open), (wire::read::SIGNED_IN, 0));
        n.shared
            .insert(wire::cid_text(&listed), (wire::read::LIST, 2));
        // (The list comes by pages of three from here on: the sweep reads every page.)
        n.page = 3;
    });
    let (kept, host_now) = b.store.kept().await?;
    check(
        kept.len() == stored() && host_now == NOW + 25 * HOUR,
        "the list is read whole, by pages, with the host's clock",
    )?;
    let signed_before = played::SIGNED.with(|s| *s.borrow());
    let gone = b.sweep(&mut seen_b).await?;
    check(
        gone as usize == left,
        &format!("the leftovers of the merge are swept, all of them and nothing else ({gone})"),
    )?;
    check(
        played::SIGNED.with(|s| *s.borrow()) == signed_before + 1,
        "by ONE signed drop",
    )?;
    check(
        !has(&leftover.0),
        "the leftover stored again went with the others: its time is its first",
    )?;
    check(
        has(&waiting) && has(&held) && has(&open) && has(&listed),
        "the four blocks that are unnamed for a reason stay",
    )?;
    check(
        all(&b, "aaaa").await? == written,
        "and every record is read",
    )?;
    let signed_before = played::SIGNED.with(|s| *s.borrow());
    check(
        b.sweep(&mut seen_b).await? == 0,
        "a second sweep finds nothing",
    )?;
    check(
        played::SIGNED.with(|s| *s.borrow()) == signed_before,
        "and signs nothing",
    )?;

    // ---- THE WRITER NAMES ITS BLOCK INSIDE 24 HOURS (as the app's extra entry): named, it is never swept.
    clock(NOW + 48 * HOUR);
    b.append(
        vec![record(100)],
        Some((b"snapshot".to_vec(), vec![waiting.clone()])),
        &mut seen_b,
        holds,
    )
    .await?;
    b.flush().await?;
    clock(NOW + 200 * HOUR);
    let gone = b.sweep(&mut seen_b).await?;
    check(
        gone == 0 && has(&waiting),
        &format!("a block the root names is kept however old ({gone})"),
    )?;
    check(
        has(&held) && has(&open) && has(&listed),
        "and held and shared blocks are left however old",
    )?;

    // ---- ANYTHING AFTER THE ROOT MOVED: 409, nothing dropped, start again.
    let stale = b.store.put(b"an old leftover").await?;
    clock(NOW + 300 * HOUR);
    b.refresh(&mut seen_b).await?;
    let named_then: Vec<Vec<u8>> = logs::named(&b.manifest);
    // Another device appends: the root moves, and its log's blocks are new at the host.
    let mut c = logs_of("cccc").await?;
    let mut seen_c = Memory::default();
    for n in 200..206 {
        c.append(vec![record(n)], None, &mut seen_c, holds).await?;
    }
    c.flush().await?;
    let before = stored();
    check(
        b.store.sweep(&named_then).await?.is_none(),
        "a sweep made at the root before is refused whole",
    )?;
    check(
        stored() == before && has(&stale),
        "and nothing was dropped by it",
    )?;
    // ---- ONE DEVICE SWEEPS WHILE ANOTHER APPENDS: the sweep reads the root again and takes only what NO
    // device's log names; the other's records are all there. (Its blocks are new, and named.)
    let gone = b.sweep(&mut seen_b).await?;
    check(
        gone == 1 && !has(&stale),
        &format!("read again, the old leftover goes ({gone})"),
    )?;
    c.append(vec![record(206)], None, &mut seen_c, holds)
        .await?;
    // (The other device drops what its own append superseded; what it had not dropped yet would be a
    // leftover like any other after 24 hours, and the sweep's to take.)
    c.flush().await?;
    clock(NOW + 400 * HOUR);
    let gone = b.sweep(&mut seen_b).await?;
    check(
        gone == 0,
        &format!("another device's log is named by the root: never swept, however old ({gone})"),
    )?;
    c.refresh(&mut seen_c).await?;
    let theirs: Vec<Vec<u8>> = (200..207).map(record).collect();
    written.push(record(100));
    check(
        all(&c, "cccc").await? == theirs && all(&c, "aaaa").await? == written[..16].to_vec(),
        "every device's records are read after the sweeps",
    )?;
    check(
        all(&c, "bbbb").await? == vec![record(100)],
        "the sweeping device's own too",
    )?;
    check(
        unnamed(&c) == 3,
        &format!(
            "what is left unnamed is the held block and the two shared ones ({})",
            unnamed(&c)
        ),
    )?;

    // ---- WHEN A SWEEP IS DUE: never before, a day after the last, and where the device's clock went back.
    check(
        wire::sweep::due(0, NOW)
            && !wire::sweep::due(NOW, NOW + HOUR)
            && wire::sweep::due(NOW, NOW + 24 * HOUR)
            && wire::sweep::due(NOW + HOUR, NOW),
        "once a day",
    )?;
    Ok(format!("a merge cut after its root move left {left} blocks; swept after 24 hours by another device with one signed drop"))
}

mod t {
    psibase_client_plugin::interface! {
        pub trait Api = "chat.sweep" {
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
fn what_no_root_names_is_swept_and_nothing_else() {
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
