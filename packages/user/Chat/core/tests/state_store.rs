mod common;
use chat_core::state::{compare, entry_digest, StateMap};
use chat_core::store::{open_row, seal_row, StoreError};
use chat_core::wire::{self, Entry, Reacted, StateEntries, MAX_STATE_KEY, MAX_STATE_VALUE};
use common::*;
use std::cmp::Ordering;

fn entry(key: &str, value: &[u8], lamport: u64, device: u8, deleted: bool) -> Entry {
    Entry {
        key: key.into(),
        value: value.to_vec(),
        lamport,
        device: [device; 16],
        deleted,
    }
}

/// Entries that conflict in every way: the same key at different stamps,
/// the same lamport on two devices, a tombstone older and newer than a
/// value, and one stamp used twice with different content.
fn conflicting() -> Vec<Entry> {
    vec![
        entry("read/a", b"1", 1, 1, false),
        entry("read/a", b"2", 2, 2, false),
        entry("read/a", b"3", 2, 1, false),
        entry("draft/b", b"hello", 3, 1, false),
        entry("draft/b", b"", 4, 2, true),
        entry("pin/c", b"", 5, 1, true),
        entry("pin/c", b"x", 6, 3, false),
        entry("dup/d", b"p", 7, 1, false),
        entry("dup/d", b"q", 7, 1, false),
        entry("dup/d", b"", 7, 1, true),
    ]
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            v.swap(i, (self.next() % (i as u64 + 1)) as usize);
        }
    }
}

fn merged(lists: &[&[Entry]]) -> StateMap {
    let mut m = StateMap::new([9; 16]);
    for l in lists {
        m.merge(l);
    }
    m
}

#[test]
fn merge_gives_the_same_map_for_every_order_of_arrival() {
    let all = conflicting();
    let expected = merged(&[&all]);
    assert_eq!(
        expected.get("read/a"),
        Some(&b"2"[..]),
        "lamport 2 on device 2 is the last writer"
    );
    assert_eq!(expected.get("draft/b"), None, "the later tombstone wins");
    assert_eq!(
        expected.get("pin/c"),
        Some(&b"x"[..]),
        "a later value wins over a tombstone"
    );
    assert_eq!(expected.len(), 4);
    let mut rng = Rng(0x9E3779B97F4A7C15);
    for _ in 0..500 {
        let mut order = all.clone();
        rng.shuffle(&mut order);
        // One at a time, and with some delivered twice.
        let mut m = StateMap::new([9; 16]);
        for e in &order {
            m.merge(std::slice::from_ref(e));
            if rng.next() % 3 == 0 {
                m.merge(std::slice::from_ref(
                    &order[(rng.next() % order.len() as u64) as usize],
                ));
            }
        }
        assert_eq!(m.snapshot(), expected.snapshot());
        assert_eq!(
            m.entries().collect::<Vec<_>>(),
            expected.entries().collect::<Vec<_>>()
        );
        assert_eq!(m.digests(), expected.digests());
    }
}

#[test]
fn merge_is_commutative_associative_and_idempotent_over_maps() {
    let all = conflicting();
    let mut rng = Rng(42);
    for _ in 0..200 {
        // Three devices, each holding a random part of the entries.
        let mut pick = || -> Vec<Entry> {
            all.iter()
                .filter(|_| rng.next() % 2 == 0)
                .cloned()
                .collect()
        };
        let (a, b, c) = (pick(), pick(), pick());
        let snapshot = |m: &StateMap| m.entries().cloned().collect::<Vec<_>>();
        let (ma, mb, mc) = (
            snapshot(&merged(&[&a])),
            snapshot(&merged(&[&b])),
            snapshot(&merged(&[&c])),
        );
        // Commutative.
        assert_eq!(
            merged(&[&ma, &mb]).snapshot(),
            merged(&[&mb, &ma]).snapshot()
        );
        // Associative: (a + b) + c = a + (b + c).
        let ab = snapshot(&merged(&[&ma, &mb]));
        let bc = snapshot(&merged(&[&mb, &mc]));
        assert_eq!(
            merged(&[&ab, &mc]).snapshot(),
            merged(&[&ma, &bc]).snapshot()
        );
        // Idempotent: merging what is already there changes nothing.
        let mut m = merged(&[&ma, &mb]);
        let before = m.clone();
        assert!(m.merge(&ab).is_empty());
        assert!(m.merge(&ma).is_empty());
        assert_eq!(m, before);
    }
}

#[test]
fn set_and_delete_stamp_with_a_clock_that_passes_everything_seen() {
    let mut phone = StateMap::new([1; 16]);
    let mut laptop = StateMap::new([2; 16]);
    let e1 = phone.set("read/a", b"10").unwrap();
    assert_eq!((e1.lamport, e1.device), (1, [1; 16]));
    assert_eq!(laptop.merge(&[e1.clone()]), vec![e1.clone()]);
    assert_eq!(laptop.clock(), 1);
    // The laptop writes after having seen it: its stamp is later, it wins everywhere.
    let e2 = laptop.set("read/a", b"20").unwrap();
    assert_eq!(e2.lamport, 2);
    phone.merge(&[e2.clone()]);
    assert_eq!(phone.get("read/a"), Some(&b"20"[..]));
    // An old entry arriving again changes nothing.
    assert!(phone.merge(&[e1.clone()]).is_empty());
    // Both write without seeing each other: the same lamport, the device decides, on both.
    let p = phone.set("draft", b"from phone").unwrap();
    let l = laptop.set("draft", b"from laptop").unwrap();
    assert_eq!(p.lamport, l.lamport);
    assert_eq!(compare(&p, &l), Ordering::Less);
    phone.merge(&[l.clone()]);
    laptop.merge(&[p.clone()]);
    assert_eq!(phone.get("draft"), Some(&b"from laptop"[..]));
    assert_eq!(phone.snapshot(), laptop.snapshot());
}

#[test]
fn a_delete_leaves_a_tombstone_that_wins_over_older_values_and_loses_to_newer() {
    let mut phone = StateMap::new([1; 16]);
    let mut laptop = StateMap::new([2; 16]);
    let set = phone.set("pin/x", b"1").unwrap();
    laptop.merge(&[set.clone()]);
    let del = laptop.delete("pin/x").unwrap();
    assert!(del.deleted && del.value.is_empty());
    assert_eq!(laptop.get("pin/x"), None);
    assert_eq!(laptop.len(), 1, "the tombstone is kept");
    // The phone gets the delete, then the old value again (a third device was offline).
    phone.merge(&[del.clone()]);
    assert_eq!(phone.get("pin/x"), None);
    assert!(phone.merge(&[set.clone()]).is_empty());
    assert_eq!(phone.get("pin/x"), None);
    // A device that only ever saw the value, then the tombstone.
    let mut tablet = StateMap::new([3; 16]);
    tablet.merge(&[set]);
    tablet.merge(&[del.clone()]);
    assert_eq!(tablet.snapshot(), phone.snapshot());
    // Setting it again later brings it back.
    let again = phone.set("pin/x", b"2").unwrap();
    assert!(again.lamport > del.lamport);
    laptop.merge(&[again]);
    assert_eq!(laptop.get("pin/x"), Some(&b"2"[..]));
    // A tombstone that carries a value is the same tombstone.
    let mut odd = del.clone();
    odd.value = b"ghost".to_vec();
    assert!(tablet.merge(&[odd]).is_empty());
}

#[test]
fn entries_that_are_not_well_formed_are_skipped_and_digests_find_entries() {
    let mut m = StateMap::new([1; 16]);
    assert!(
        m.merge(&[entry("k", b"v", 0, 1, false)]).is_empty(),
        "lamport 0"
    );
    assert!(
        m.merge(&[entry("k", b"v", u64::MAX, 1, false)]).is_empty(),
        "a stamp that would stop the clock"
    );
    assert!(m
        .merge(&[entry(&"k".repeat(MAX_STATE_KEY + 1), b"v", 1, 1, false)])
        .is_empty());
    assert!(m
        .merge(&[entry("k", &vec![0; MAX_STATE_VALUE + 1], 1, 1, false)])
        .is_empty());
    assert!(m.is_empty());
    assert_eq!(m.set(&"k".repeat(MAX_STATE_KEY + 1), b"v"), None);
    assert_eq!(m.clock(), 0);

    let e = m.set("a", b"1").unwrap();
    let old = entry_digest(&e);
    assert_eq!(m.entry(&old), Some(&e));
    let e2 = m.set("a", b"2").unwrap();
    assert_eq!(m.entry(&old), None, "a replaced entry is no longer offered");
    assert_eq!(m.digests(), vec![entry_digest(&e2)]);
    // Entries travel between own devices in a frame.
    let frame = Frame::State(StateEntries {
        entries: vec![e2.clone()],
    });
    let Frame::State(back) = open_frame(&chat_core::schema::pack(&frame).unwrap()).unwrap() else {
        panic!()
    };
    assert_eq!(back.entries, vec![e2]);
}

#[test]
fn a_row_opens_only_under_its_table_its_key_and_its_store_key() {
    let alice = who(1);
    let store = alice.store_key();
    let key = store.bytes();
    let row = seal_row(key, "messages", b"conv1/0", b"the chunk", &[7; 12]).unwrap();
    assert_eq!(
        open_row(key, "messages", b"conv1/0", &row),
        Ok(b"the chunk".to_vec())
    );
    assert_eq!(
        open_row(key, "state", b"conv1/0", &row),
        Err(StoreError::Tampered)
    );
    assert_eq!(
        open_row(key, "messages", b"conv1/1", &row),
        Err(StoreError::Tampered)
    );
    // The boundary between table and key is part of the place.
    assert_eq!(
        open_row(key, "messagesc", b"onv1/0", &row),
        Err(StoreError::Tampered)
    );
    assert_eq!(
        open_row(key, "message", b"sconv1/0", &row),
        Err(StoreError::Tampered)
    );
    assert_eq!(
        open_row(who(2).store_key().bytes(), "messages", b"conv1/0", &row),
        Err(StoreError::Tampered)
    );
    for i in 0..row.len() {
        let mut bad = row.clone();
        bad[i] ^= 1;
        assert!(
            open_row(key, "messages", b"conv1/0", &bad).is_err(),
            "byte {i}"
        );
    }
    assert_eq!(
        open_row(key, "messages", b"conv1/0", &[]),
        Err(StoreError::Tampered)
    );
    // The plaintext is not in the row; another nonce gives another row.
    assert!(!row.windows(9).any(|w| w == b"the chunk"));
    assert_ne!(
        seal_row(key, "messages", b"conv1/0", b"the chunk", &[8; 12]).unwrap(),
        row
    );
    // An empty value is a row too.
    let empty = seal_row(key, "t", b"", b"", &[1; 12]).unwrap();
    assert_eq!(open_row(key, "t", b"", &empty), Ok(vec![]));
    // Bounds.
    assert_eq!(
        seal_row(key, &"t".repeat(65), b"k", b"v", &[1; 12]),
        Err(StoreError::TooLarge)
    );
    assert_eq!(
        seal_row(key, "t", &[0; 1025], b"v", &[1; 12]),
        Err(StoreError::TooLarge)
    );
    assert_eq!(
        seal_row(key, "t", b"k", &vec![0; 1024 * 1024], &[1; 12]),
        Err(StoreError::TooLarge)
    );
}

fn seen(key: &str, at: u64, lamport: u64, device: u8) -> Entry {
    entry(key, &at.to_le_bytes(), lamport, device, false)
}

#[test]
fn the_earliest_read_time_of_a_message_holds_whichever_device_wrote_it_and_in_any_order() {
    let key = "seen/00112233445566778899aabbccddeeff/ffeeddccbbaa99887766554433221100";
    // Device 2 read it first (time 1000) but stamped it LATER than device 1's reading at 5000.
    let late = seen(key, 5_000, 3, 1);
    let early = seen(key, 1_000, 9, 2);
    let earlier_still = seen(key, 400, 1, 3);
    let tomb = entry(key, b"", 50, 1, true);
    let junk = entry(key, b"abc", 60, 1, false);
    let all = [
        late.clone(),
        early.clone(),
        earlier_still.clone(),
        tomb.clone(),
        junk.clone(),
    ];
    let mut rng = Rng(7);
    for _ in 0..50 {
        let mut order = all.to_vec();
        rng.shuffle(&mut order);
        let map = merged(&[&order]);
        assert_eq!(
            map.time(key),
            Some(400),
            "the earliest holds, not the last written: {order:?}"
        );
    }
    // Without the earliest: the next earliest; a tombstone or what is no time never wins over a time.
    assert_eq!(
        merged(&[&[tomb.clone(), late.clone(), junk.clone(), early.clone()]]).time(key),
        Some(1_000)
    );
    assert_eq!(merged(&[&[tomb.clone(), junk.clone()]]).time(key), None);
    // Reading again later on this device changes nothing, and `set` answers the entry that holds.
    let mut map = StateMap::new([4; 16]);
    map.merge(&[early.clone()]);
    let held = map.set(key, &9_999u64.to_le_bytes()).unwrap();
    assert_eq!((map.time(key), held), (Some(1_000), early.clone()));
    // An earlier reading here does hold.
    map.set(key, &10u64.to_le_bytes()).unwrap();
    assert_eq!(map.time(key), Some(10));
    // Two devices that exchange everything agree (the snapshot is the same), and any other key is last-writer-wins as before.
    let a = merged(&[
        &[late.clone(), entry("draft/x", b"one", 1, 1, false)],
        &[early.clone(), entry("draft/x", b"two", 2, 2, false)],
    ]);
    let b = merged(&[
        &[early, entry("draft/x", b"two", 2, 2, false)],
        &[late, entry("draft/x", b"one", 1, 1, false)],
    ]);
    assert_eq!(a.snapshot(), b.snapshot());
    assert_eq!(
        (a.time(key), a.get("draft/x")),
        (Some(1_000), Some(&b"two"[..]))
    );
}

#[test]
fn the_ticks_under_a_message_and_a_late_message_s_arrival_are_times_of_which_the_earliest_holds() {
    let (conv, message) = (
        "00112233445566778899aabbccddeeff",
        "ffeeddccbbaa99887766554433221100",
    );
    for key in [
        format!("got/{conv}/{message}/bob"),
        format!("readby/{conv}/{message}/bob"),
        format!("at/{conv}/{message}"),
    ] {
        // Stamped later, said earlier: the earlier holds, in either order, and a tombstone never takes it away.
        let (late, early, tomb) = (
            seen(&key, 9_000, 1, 1),
            seen(&key, 2_000, 7, 2),
            entry(&key, b"", 99, 3, true),
        );
        for order in [
            [late.clone(), early.clone(), tomb.clone()],
            [tomb.clone(), early.clone(), late.clone()],
            [early.clone(), tomb.clone(), late.clone()],
        ] {
            assert_eq!(merged(&[&order]).time(&key), Some(2_000), "{key}");
        }
        assert!(chat_core::state::is_earliest(&key) && !chat_core::state::is_latest(&key));
    }
    // What only looks like one of them is last-writer-wins as everything else is.
    let other = "gotten/x";
    assert_eq!(
        merged(&[&[seen(other, 2_000, 1, 1), seen(other, 9_000, 2, 2)]]).time(other),
        Some(9_000)
    );
    // The entries of one message are found together, by the beginning of their keys.
    let map = merged(&[&[
        seen(&format!("got/{conv}/{message}/bob"), 1, 1, 1),
        seen(&format!("got/{conv}/{message}/carol"), 2, 2, 1),
        seen(&format!("got/{conv}/0000/bob"), 3, 3, 1),
        seen("draft/x", 4, 4, 1),
    ]]);
    let beginning = format!("got/{conv}/{message}/");
    let found: Vec<&str> = map
        .prefix(&beginning)
        .map(|entry| entry.key.rsplit('/').next().unwrap())
        .collect();
    assert_eq!(found, ["bob", "carol"]);
    assert_eq!(map.prefix("nothing/").count(), 0);
}

fn reaction(key: &str, at_ms: u64, on: bool, lamport: u64, device: u8) -> Entry {
    entry(
        key,
        &wire::pack(&Reacted { at_ms, on }).unwrap(),
        lamport,
        device,
        false,
    )
}

#[test]
fn of_a_reaction_what_its_author_said_last_holds_in_whatever_order_the_devices_heard_it() {
    let key =
        "react/00112233445566778899aabbccddeeff/ffeeddccbbaa99887766554433221100/bob/\u{1f44d}";
    assert!(chat_core::state::is_latest(key) && !chat_core::state::is_earliest(key));
    // bob put it (at 1000) and took it back (at 2000). One device heard both; another heard only the first,
    // and wrote it down with a LATER stamp, as a device whose clock of stamps is ahead does.
    let put = reaction(key, 1_000, true, 50, 2);
    let back = reaction(key, 2_000, false, 3, 1);
    let tomb = entry(key, b"", 99, 3, true);
    let junk = entry(key, b"\x01", 98, 3, false);
    let mut rng = Rng(11);
    for _ in 0..50 {
        let mut order = vec![
            put.clone(),
            back.clone(),
            tomb.clone(),
            junk.clone(),
            reaction(key, 1_000, true, 60, 4),
        ];
        rng.shuffle(&mut order);
        assert_eq!(
            merged(&[&order]).said(key),
            Some(Reacted {
                at_ms: 2_000,
                on: false
            }),
            "taken back holds: {order:?}"
        );
    }
    // Put again, later: it is on again. `set` answers the entry that holds.
    let mut map = merged(&[&[put.clone(), back.clone()]]);
    let held = map
        .set(
            key,
            &wire::pack(&Reacted {
                at_ms: 1_500,
                on: true,
            })
            .unwrap(),
        )
        .unwrap();
    assert_eq!(
        (held, map.said(key)),
        (
            back.clone(),
            Some(Reacted {
                at_ms: 2_000,
                on: false
            })
        )
    );
    map.set(
        key,
        &wire::pack(&Reacted {
            at_ms: 2_001,
            on: true,
        })
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        map.said(key),
        Some(Reacted {
            at_ms: 2_001,
            on: true
        })
    );
    // Two devices that exchange everything agree, and what is no reaction never wins over one.
    let (a, b) = (
        merged(&[&[put.clone(), tomb.clone()], &[back.clone(), junk.clone()]]),
        merged(&[&[junk, back], &[tomb, put]]),
    );
    assert_eq!(a.snapshot(), b.snapshot());
    assert_eq!(
        a.said(key),
        Some(Reacted {
            at_ms: 2_000,
            on: false
        })
    );
    // The longest key there can be is within a key's bound: two ids, the longest account name and the longest emoji.
    let longest = format!(
        "react/{}/{}/{}/{}",
        "0".repeat(32),
        "0".repeat(32),
        "a".repeat(18),
        "e".repeat(wire::MAX_EMOJI)
    );
    assert!(longest.len() <= MAX_STATE_KEY, "{}", longest.len());
}
