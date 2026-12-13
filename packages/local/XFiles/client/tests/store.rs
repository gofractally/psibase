//! THE RUST STORE AND THE LOGS against a played host that keeps the real
//! rules (the node's signed challenge, the session and each root checked
//! with `xfiles_wire` as x-files checks them, compare-and-swap on the
//! root): two devices of one account writing at once, a segment closing,
//! reading newest first and by range, the host's counter-signature for an
//! append, a host that goes back, a host that is full; and what an append
//! costs, counted. It all runs inside a plugin of an app called `chat`
//! with no page asking.

mod played;
use played::{serve, Wire, CHAIN_HEX, DOMAIN, NODE, NOW, SIGNED};
use psibase_client_plugin::envelope::{Envelope, ERROR, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{Error, Result};
use xfiles_client::logs::{self, Memory};
use xfiles_client::store::{kind, word, Logs, Seal, Store};
use xfiles_wire as wire;

/// The app's seal, played: the place is bound into the block, and a block
/// opened at another place is refused. (Chat's is AES-GCM under its own key.)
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
fn record(n: usize, size: usize) -> Vec<u8> {
    (0..size).map(|i| (n * 31 + i) as u8).collect()
}
fn cost(since: (usize, u64, u32)) -> (Vec<String>, u64, u32) {
    NODE.with(|n| {
        (
            n.borrow().requests[since.0..].to_vec(),
            n.borrow().sent - since.1,
            SIGNED.with(|s| *s.borrow()) - since.2,
        )
    })
}
fn mark() -> (usize, u64, u32) {
    NODE.with(|n| {
        (
            n.borrow().requests.len(),
            n.borrow().sent,
            SIGNED.with(|s| *s.borrow()),
        )
    })
}

/// The whole walk, inside the plugin.
async fn walk() -> Result<String> {
    let first_holds = |mine: &[u8], theirs: &[u8]| mine > theirs;
    // ---- two devices of one account, each with its own session, log and memory
    let mut a = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, "aaaa", 2000);
    let mut b = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, "bbbb", 2000);
    let (mut seen_a, mut seen_b) = (Memory::default(), Memory::default());
    check(
        a.store.host == "hosta",
        "the host is verified against the registry",
    )?;
    check(
        a.store.room().await?.takes(1000),
        "room is asked before a write",
    )?;

    // ---- an append: the open segment, the manifest, the root; the host's counter-signature comes back
    let before = mark();
    let one = a
        .append(vec![record(1, 300)], None, &mut seen_a, first_holds)
        .await?;
    let (requests, bytes, signatures) = cost(before);
    let ack: wire::RootAck = psio::from_pssz(&one.ack).map_err(|_| Error::new("no ack"))?;
    check(
        one.sequence == 1
            && one.records == 1
            && ack.root.sequence == 1
            && !ack.host_signature.is_empty(),
        "the append is in a root the host signed",
    )?;
    let first = format!(
        "first append of 300 bytes: {requests:?}, {bytes} bytes sent, {signatures} signature(s)"
    );
    let before = mark();
    a.append(vec![record(2, 300)], None, &mut seen_a, first_holds)
        .await?;
    let (requests, bytes, signatures) = cost(before);
    let steady = format!("a later append of 300 bytes (open segment of 2 records): {requests:?}, {bytes} bytes sent, {signatures} signature(s)");
    // THE MOVE ITSELF SAID WHAT IS KEPT: the open segment's earlier copy and the earlier top block were released by
    // the update that superseded them. No second request, no second signature, nothing waiting on this device.
    check(
        requests == ["POST /block", "POST /block", "POST /root"] && signatures == 1,
        "an append is two blocks and one signed update",
    )?;
    check(
        NODE.with(|n| {
            let n = n.borrow();
            n.blocks.len() == 2 && n.due.values().all(|due| *due == played::LIVE)
        }),
        "the host keeps exactly the two blocks the manifest names, both live",
    )?;

    // ---- TWO WRITERS AT ONCE: b read the root before a wrote again; b's move is refused, united and taken
    // (b is ANOTHER DEVICE here: its own tables, so nothing on it knows that a wrote.)
    played::device(1);
    b.refresh(&mut seen_b).await?;
    played::device(0);
    a.append(vec![record(3, 300)], None, &mut seen_a, first_holds)
        .await?;
    played::device(1);
    let before = mark();
    let theirs = b
        .append(
            vec![record(100, 50), record(101, 50)],
            Some((b"snapshot-2".to_vec(), Vec::new())),
            &mut seen_b,
            first_holds,
        )
        .await?;
    let (requests, _, signatures) = cost(before);
    check(
        requests.iter().filter(|r| *r == "POST /root").count() == 2 && signatures == 2,
        "one refused move, one taken",
    )?;
    played::device(0);
    check(theirs.sequence == 4, "b's root follows a's")?;
    check(
        b.manifest
            .logs
            .iter()
            .map(|l| (l.device.as_str(), l.records()))
            .collect::<Vec<_>>()
            == [("aaaa", 3), ("bbbb", 2)],
        "the union has both logs, nothing of either lost",
    )?;
    // a writes on with an older picture and an extra entry that does not hold against b's: united again
    let third = a
        .append(
            vec![record(4, 300)],
            Some((b"snapshot-1".to_vec(), Vec::new())),
            &mut seen_a,
            first_holds,
        )
        .await?;
    check(
        third.records == 4 && a.manifest.extra == b"snapshot-2" && a.manifest.logs.len() == 2,
        "a's append keeps b's log, and of two extra entries the app's rule chose",
    )?;

    // ---- A SEGMENT CLOSES at the app's size and never changes; the next append opens a new one
    let closing = a
        .append(vec![record(5, 900)], None, &mut seen_a, first_holds)
        .await?;
    check(
        closing.closed
            && a.manifest.logs[0].closed.len() == 1
            && a.manifest.logs[0].open.is_empty(),
        "closed at 2000 bytes of records",
    )?;
    let closed_id = a.manifest.logs[0].closed[0].id.clone();
    a.append(vec![record(6, 10)], None, &mut seen_a, first_holds)
        .await?;
    check(
        a.manifest.logs[0].closed[0].id == closed_id && a.manifest.logs[0].open_records == 1,
        "the closed segment is as it was; a new one is open",
    )?;

    // ---- READING: b reads a's log, newest segment first, from a record number on; one block by range
    b.refresh(&mut seen_b).await?;
    let read = b.since("aaaa", 3).await?;
    check(
        read.len() == 2
            && read[0] == (5, vec![record(6, 10)])
            && read[1] == (3, vec![record(4, 300), record(5, 900)]),
        "records 3.. of a's log, newest segment first",
    )?;
    check(
        b.segment("aaaa", 0).await?.len() == 5,
        "the closed segment's five records",
    )?;
    let (part, size) = b.store.get_range(&closed_id, 0, 9).await?;
    check(
        part.len() == 10 && size > 2000,
        "a part of a block, and the whole's size",
    )?;
    check(
        !b.store.moved_since(b.manifest_sequence()).await?,
        "not moved since the root b read",
    )?;
    a.append(vec![record(7, 10)], None, &mut seen_a, first_holds)
        .await?;
    check(
        b.store.moved_since(seen_b.sequence).await?,
        "moved, after a wrote",
    )?;

    // ---- MEMORY AGAINST GOING BACK: the host answers with an older root the account did sign
    // (A host that means to go back has kept the old blocks too.)
    let old = NODE.with(|n| n.borrow().root.clone());
    let old_blocks = NODE.with(|n| n.borrow().blocks.clone());
    a.append(vec![record(8, 2000)], None, &mut seen_a, first_holds)
        .await?;
    b.refresh(&mut seen_b).await?;
    let now_blocks = NODE.with(|n| n.borrow().blocks.clone());
    NODE.with(|n| {
        n.borrow_mut().old = old;
        n.borrow_mut().blocks.extend(old_blocks);
    });
    let back = b.refresh(&mut seen_b).await;
    check(
        back.as_ref().err().map(word) == Some(kind::WENT_BACK),
        "an older root is refused, typed",
    )?;
    // The memory is THE DEVICE'S (the plugin's own table), not one log's: a log begun now on this device is refused too.
    let fresh = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, "cccc", 2000)
        .refresh(&mut Memory::default())
        .await;
    check(
        fresh.as_ref().err().map(word) == Some(kind::WENT_BACK),
        "the device remembers, whatever the app's own memory says",
    )?;
    // ...and a host that says "you have no root here" is not believed, and no second first root is signed.
    let held = NODE.with(|n| n.borrow_mut().root.take());
    NODE.with(|n| n.borrow_mut().old = None);
    let signed_before = mark().2;
    let none = Logs::new(Store::open(DOMAIN, Wire).await?, Bound, "dddd", 2000)
        .append(
            vec![record(1, 10)],
            None,
            &mut Memory::default(),
            first_holds,
        )
        .await;
    check(
        none.as_ref().err().map(word) == Some(kind::WENT_BACK) && mark().2 == signed_before + 1,
        "no root is signed on top of a host that forgot (the one signature is the session's)",
    )?;
    NODE.with(|n| n.borrow_mut().root = held);
    NODE.with(|n| {
        n.borrow_mut().old = None;
        n.borrow_mut().blocks = now_blocks;
    });

    // ---- FULL: typed, and nothing of the failed append stays in the device's picture
    let records_before = a.manifest.logs[0].records();
    NODE.with(|n| n.borrow_mut().quota = 0);
    check(
        !a.store.room().await?.takes(1),
        "no room, said before the write",
    )?;
    let full = a
        .append(vec![record(9, 100)], None, &mut seen_a, first_holds)
        .await;
    check(
        full.as_ref().err().map(word) == Some(kind::FULL),
        "files-full",
    )?;
    NODE.with(|n| n.borrow_mut().quota = 8 << 20);
    let again = a
        .append(vec![record(9, 100)], None, &mut seen_a, first_holds)
        .await?;
    check(
        again.records == records_before + 1,
        "the same record appended again is there once",
    )?;

    // ---- nothing is kept that no manifest names. What is live is exactly the manifest's blocks and the top; what a
    // refused move left stored (its top block) is not named, and THE HOST FREES IT AT ITS TIME with nobody asking.
    b.refresh(&mut seen_b).await?;
    let named = logs::named(&b.manifest).len() + 1;
    check(
        NODE.with(|n| {
            n.borrow()
                .due
                .values()
                .filter(|due| **due == played::LIVE)
                .count()
        }) == named,
        "what is live is what the root names",
    )?;
    check(
        NODE.with(|n| n.borrow().blocks.len()) > named,
        "a refused move left a stored block",
    )?;
    NODE.with(|n| n.borrow_mut().now_ms += wire::live::WINDOW_MS + 1);
    b.refresh(&mut seen_b).await?;
    check(
        NODE.with(|n| n.borrow().blocks.len()) == named,
        "no block is left that nothing names",
    )?;
    Ok(format!("{first}\n{steady}"))
}

mod t {
    psibase_client_plugin::interface! {
        pub trait Api = "chat.walk" {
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
fn two_devices_append_to_their_logs_at_one_host() {
    broker::reset();
    broker::set_now(NOW);
    played::APP.with(|app| *app.borrow_mut() = "chat");
    broker::login(plugin, "alice", "chat", CHAIN_HEX);
    // NO PAGE ASKS: the call comes from the plugin's own app, not from a view.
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
