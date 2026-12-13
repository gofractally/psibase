//! THE LIVE SET (`XFILES.md`, "The live set: the host frees by itself"):
//! every root update says what it adopts and what it releases, the host
//! keeps exactly the blocks the root names, and frees the rest by itself.
//! (a) a device that goes away after its update was taken leaves
//! nothing; (b) what was stored and never adopted is freed at its time
//! with nobody asking; (c) a release frees at once; a lost race leaves
//! the loser's blocks stored and the live set the winner's; a device
//! whose picture of the live set is wrong is refused (`mismatch`) and
//! repairs against the host's own list; a block gone before its update is
//! `not-stored`; more than 2,048 ids are refused before anything is sent;
//! a host whose window is under an hour, or that keeps no live set, is
//! not stored at. Against the played host, whose clock the test moves.

mod played;
use played::{serve, Wire, CHAIN_HEX, CUT, DOMAIN, NODE, NOW, SIGNED};
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Error, Result};
use xfiles_client::logs::{self, Memory};
use xfiles_client::store::{kind, word, Logs, Moved, Seal, Store};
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
const TAIL: usize = 600;
const SEGMENT: usize = 2400;
const HOUR: u64 = 60 * 60 * 1000;

fn live() -> Vec<String> {
    NODE.with(|n| {
        n.borrow()
            .due
            .iter()
            .filter(|(_, due)| **due == played::LIVE)
            .map(|(id, _)| id.clone())
            .collect()
    })
}
/// What the root names: the manifest's blocks and its own.
fn named(logs: &Logs<Wire, Bound>) -> Vec<String> {
    let mut all: Vec<String> = logs::named(&logs.manifest)
        .iter()
        .map(|cid| wire::cid_text(cid))
        .chain(NODE.with(|n| {
            n.borrow()
                .root
                .as_ref()
                .map(|ack| wire::cid_text(&ack.root.root))
        }))
        .collect();
    all.sort();
    all
}
fn asked_since(mark: usize) -> Vec<String> {
    NODE.with(|n| n.borrow().requests[mark..].to_vec())
}
fn mark() -> usize {
    NODE.with(|n| n.borrow().requests.len())
}

async fn walk() -> Result<String> {
    let holds = |mine: &[u8], theirs: &[u8]| mine > theirs;
    let logs_of = |device: &'static str| async move {
        let mut logs = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, device, SEGMENT);
        logs.tail_at = TAIL;
        Ok::<_, Error>(logs)
    };
    clock(NOW);

    // ---- WHERE NOTHING IS STORED: a host that frees what is not yet named sooner than an hour, and a host that
    // keeps no live set. A host set up for tests is taken only by a caller that says so (a walk, a test).
    NODE.with(|n| n.borrow_mut().window_ms = HOUR - 1);
    let short = Store::open(DOMAIN, Wire).await;
    check(
        short.as_ref().err().map(word) == Some(kind::WINDOW_TOO_SHORT),
        "a window under an hour: nothing is stored there",
    )?;
    NODE.with(|n| n.borrow_mut().test_window = true);
    check(
        Store::open(DOMAIN, Wire).await.is_err(),
        "nor where the host says it is for tests, by an app",
    )?;
    check(
        Store::open_at(DOMAIN, Wire, true).await?.window_ms == HOUR - 1,
        "a walk that says so takes a test host's short window",
    )?;
    NODE.with(|n| {
        let mut n = n.borrow_mut();
        n.test_window = false;
        n.window_ms = HOUR;
    });
    check(
        Store::open_at(DOMAIN, Wire, true).await?.window_ms == HOUR,
        "an hour is enough",
    )?;
    NODE.with(|n| {
        let mut n = n.borrow_mut();
        n.window_ms = 0;
        n.old_host = true;
    });
    check(
        Store::open(DOMAIN, Wire).await.is_err(),
        "a host that keeps no live set is not stored at",
    )?;
    NODE.with(|n| n.borrow_mut().old_host = false);
    check(
        NODE.with(|n| n.borrow().blocks.is_empty()) && SIGNED.with(|s| *s.borrow()) == 2,
        "nothing was stored at any of them (the two signatures are the two sessions that opened)",
    )?;

    // ---- EVERY UPDATE SAYS WHAT IS KEPT: after each append the host keeps exactly what the root names, live.
    let mut a = logs_of("aaaa").await?;
    let mut seen_a = Memory::default();
    let mut written: Vec<Vec<u8>> = Vec::new();
    for n in 0..16 {
        let before = mark();
        a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
        check(
            live() == named(&a) && stored() == live().len(),
            &format!("after append {n} the host keeps what the root names, and nothing else"),
        )?;
        if n > 0 {
            check(
                asked_since(before) == ["POST /block", "POST /block", "POST /root"],
                "an append is two blocks and one signed update",
            )?;
        }
    }

    // ---- (a) A MERGE WHOSE DEVICE GOES AWAY THE MOMENT ITS UPDATE WAS TAKEN. The update named the merged
    // segment and released the four tails and the manifest before: nothing is left for anybody to clear.
    let tails: Vec<Vec<u8>> = a.manifest.logs[0]
        .tails
        .iter()
        .map(|t| t.id.clone())
        .collect();
    let before = mark();
    check(a.merge(&mut seen_a, holds).await?, "the merge")?;
    check(
        asked_since(before)
            == [
                "GET /block",
                "GET /block",
                "GET /block",
                "GET /block",
                "POST /block",
                "POST /block",
                "POST /root",
            ],
        &format!(
            "the tails read, the segment and the manifest stored, one update: {:?}",
            asked_since(before)
        ),
    )?;
    drop(a);
    // ANOTHER DEVICE of the account, which never knew of those blocks, finds nothing to clear.
    played::device(1);
    let mut b = logs_of("bbbb").await?;
    let mut seen_b = Memory::default();
    b.refresh(&mut seen_b).await?;
    check(
        tails.len() == 4 && tails.iter().all(|t| !has(t)) && live() == named(&b) && stored() == live().len(),
        "the four tails and the manifest before went with the update: the host keeps what the root names",
    )?;
    check(all(&b, "aaaa").await? == written, "and every record reads")?;

    // ---- A MERGE THAT STOPS BEFORE ITS UPDATE leaves two STORED blocks, which the host frees at their time.
    played::device(0);
    let mut a = logs_of("aaaa").await?;
    a.refresh(&mut seen_a).await?;
    for n in 16..32 {
        a.append(vec![record(n)], None, &mut seen_a, holds).await?;
        written.push(record(n));
    }
    CUT.with(|cut| *cut.borrow_mut() = Some(("POST", "/root", 0)));
    check(
        a.merge(&mut seen_a, holds).await.is_err(),
        "the update does not arrive",
    )?;
    drop(a);
    CUT.with(|cut| *cut.borrow_mut() = None);
    played::device(1);
    b.refresh(&mut seen_b).await?;
    check(
        stored() == live().len() + 2 && live() == named(&b),
        "the segment and the manifest of the stopped merge are stored, not live; the root is as it was",
    )?;
    // (b) Nobody asks for them to go. A minute before their time they are there; at their time they are gone.
    clock(NOW + 24 * HOUR - 60_000);
    b.refresh(&mut seen_b).await?;
    check(
        stored() == live().len() + 2,
        "there a minute before their time",
    )?;
    clock(NOW + 24 * HOUR);
    b.refresh(&mut seen_b).await?;
    check(
        stored() == live().len() && live() == named(&b),
        "at their time the host freed them itself: it keeps what the root names",
    )?;
    check(
        all(&b, "aaaa").await? == written,
        "every record still reads",
    )?;

    // ---- A LOST RACE: two devices sign the same next root. One is taken. NOTHING of the other's update is
    // applied: its blocks stay stored, the live set is the winner's; it reads, unites, and signs the one after.
    played::device(0);
    let mut a = logs_of("aaaa").await?;
    a.refresh(&mut seen_a).await?;
    played::device(1);
    b.refresh(&mut seen_b).await?;
    played::device(0);
    a.append(vec![record(100)], None, &mut seen_a, holds)
        .await?;
    written.push(record(100));
    let winners = live();
    check(winners == named(&a), "the winner's live set is its root's")?;
    played::device(1);
    let before = mark();
    b.append(vec![record(900)], None, &mut seen_b, holds)
        .await?;
    let asked = asked_since(before);
    check(
        asked.iter().filter(|r| *r == "POST /root").count() == 2,
        &format!("one refused update, one taken: {asked:?}"),
    )?;
    check(
        live() == named(&b) && stored() == live().len() + 1,
        "after the loser united: the live set is the new root's, and the refused try's manifest is stored, not live",
    )?;
    check(
        b.manifest
            .logs
            .iter()
            .map(|l| (l.device.as_str(), l.records()))
            .collect::<Vec<_>>()
            == [("aaaa", 33), ("bbbb", 1)],
        "both logs are in the root, nothing of either lost",
    )?;

    // ---- A DEVICE WHOSE PICTURE OF THE LIVE SET IS WRONG (a bug; its tables restored from an old copy): the host
    // keeps live a block the device does not know of. Its update is refused (`mismatch`), NOTHING is applied; it
    // reads the host's own list ONCE and signs the update against that. The stray block is released by it.
    let stray = b.store.put(b"a block some lost update adopted").await?;
    NODE.with(|n| {
        n.borrow_mut()
            .due
            .insert(wire::cid_text(&stray), played::LIVE);
    });
    let before = mark();
    b.append(vec![record(901)], None, &mut seen_b, holds)
        .await?;
    let asked = asked_since(before);
    check(
        asked
            == [
                "POST /block",
                "POST /block",
                "POST /root",
                "GET /root",
                "GET /blocks",
                "POST /root",
            ],
        &format!("refused, the root and the list read once, signed again: {asked:?}"),
    )?;
    check(
        !has(&stray) && live() == named(&b),
        "after the repair the host keeps live exactly what the root names",
    )?;
    played::device(0);
    a.refresh(&mut seen_a).await?;
    check(
        all(&a, "bbbb").await?.len() == 2,
        "the other device reads both of b's records",
    )?;

    // ---- A BLOCK GONE BEFORE ITS UPDATE (a store slower than the window): `not-stored`, with its id, and nothing
    // applied; stored again, the same update is taken.
    let mut store = Store::open(DOMAIN, Wire).await?;
    let root = store.root().await?;
    let late = store.put(b"stored, and then a day passed").await?;
    clock(NOW + 49 * HOUR);
    let top = store.put(b"a top block").await?;
    let live_before = live();
    let refused = store
        .move_root(
            &top,
            0,
            1,
            &[late.clone(), top.clone()],
            &[wire::cid_from_text(&live_before[0]).unwrap()],
            &[],
        )
        .await?;
    check(
        matches!(&refused, Moved::NotStored(ids) if ids == &[late.clone()])
            && live() == live_before,
        "an update that adopts a block the host no longer keeps is refused whole, and names it",
    )?;
    check(
        store.root().await?.sequence == root.sequence,
        "the root did not move",
    )?;

    // ---- MORE THAN 2,048 IDS: refused here, before anything is signed or sent.
    let many: Vec<Vec<u8>> = (0..wire::live::ORDER_IDS as u32 + 1)
        .map(|n| wire::cid_bytes(0x55, &wire::sha256(&n.to_le_bytes())))
        .collect();
    let (before, signed) = (mark(), SIGNED.with(|s| *s.borrow()));
    let over = store.move_root(&top, 0, 1, &many, &[], &[]).await;
    check(
        over.as_ref().err().map(word) == Some(kind::TOO_MANY)
            && asked_since(before).is_empty()
            && SIGNED.with(|s| *s.borrow()) == signed,
        "an update over the bound is not signed and not sent",
    )?;
    // ---- THE REPAIR NEVER UNDOES ANOTHER DEVICE'S UPDATE. Device x is refused (its picture is wrong). Before it
    // repairs, device y moves the root. x's repair reads the root again: it is not the one x built its tree from,
    // so NOTHING IS SIGNED against it (an order made from the host's own list would be taken, drop y's entry and
    // free y's blocks at once): x is told the root moved, and builds again from y's root as after any lost race.
    clock(NOW);
    played::device(0);
    let mut x = Store::open(DOMAIN, Wire).await?;
    x.root().await?;
    played::device(1);
    let mut y = Store::open(DOMAIN, Wire).await?;
    y.root().await?;
    played::device(0);
    let x_top = x.put(b"x's list, made from the root x read").await?;
    let ghost = wire::cid_bytes(0x55, &wire::sha256(b"a block x believes is kept live"));
    let refused = x
        .move_root(&x_top, 0, 1, std::slice::from_ref(&x_top), &[ghost], &[])
        .await?;
    check(
        matches!(refused, Moved::Mismatch),
        "x's update is refused: its picture is wrong",
    )?;
    played::device(1);
    let y_block = y.put(b"what y wrote meanwhile").await?;
    let y_top = y.put(b"y's list, naming it").await?;
    let taken = y
        .move_root(&y_top, 0, 1, &[y_block.clone(), y_top.clone()], &[], &[])
        .await?;
    let Moved::Taken(y_root) = taken else {
        return Err(Error::new("NOT SO: y's update is taken"));
    };
    played::device(0);
    let (before, signed) = (mark(), SIGNED.with(|s| *s.borrow()));
    let repaired = x
        .move_root_to(&x_top, 0, 1, std::slice::from_ref(&x_top), &[])
        .await?;
    check(
        matches!(repaired, Moved::Stale),
        "x's repair finds the root moved and signs nothing against it",
    )?;
    check(
        SIGNED.with(|s| *s.borrow()) == signed
            && !asked_since(before).iter().any(|r| r == "POST /root"),
        &format!("no order was signed or sent: {:?}", asked_since(before)),
    )?;
    check(
        has(&y_block) && has(&y_top) && x.root().await?.sequence == y_root.sequence,
        "y's update stands and its blocks are kept",
    )?;

    Ok("the host keeps what the root names: (a) nothing left after an update, (b) freed at its time, a lost race, a repair, not-stored, the bound, the window".into())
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
fn the_host_keeps_what_the_root_names_and_frees_the_rest_itself() {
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
