use psibase_provable::*;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    if text == "-" {
        return vec![];
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn key(i: u32) -> Hash {
    path(Kind::Row, 7, &i.to_be_bytes())
}

fn put(i: u32) -> Entry {
    Entry {
        path: key(i),
        value: value_hash(&i.to_be_bytes()),
    }
}

fn remove(i: u32) -> Entry {
    Entry {
        path: key(i),
        value: REMOVED,
    }
}

fn tree(n: u32) -> Leaves {
    let mut leaves = Leaves::new();
    apply(&mut leaves, &(0..n).map(put).collect::<Vec<_>>());
    leaves
}

fn events(n: u32) -> Vec<Hash> {
    (0..n)
        .map(|i| event(7, &i.to_be_bytes(), &i.to_be_bytes()))
        .collect()
}

/// The expected values are make_vectors.py's, not this library's.
#[test]
fn the_hashes_and_roots_are_as_the_vectors_say() {
    let text = include_str!("vectors.txt");
    let mut seen = std::collections::BTreeSet::new();
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let f: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| f[i].parse::<u32>().unwrap();
        let got = match f[0] {
            "path" => {
                let kind = [Kind::Code, Kind::Row, Kind::Event][n(1) as usize];
                hex(&path(kind, f[2].parse().unwrap(), &unhex(f[3])))
            }
            "value" => hex(&value_hash(&unhex(f[1]))),
            "root" => hex(&root(&tree(n(1)))),
            "bits" => hex(&root(
                &f[1..f.len() - 1]
                    .iter()
                    .map(|path| unhex(path).try_into().unwrap())
                    .map(|path: Hash| (path, value_hash(&path)))
                    .collect(),
            )),
            "proof" => {
                let proof = prove(&tree(n(1)), &key(n(2)));
                assert_eq!(Proof::from_bytes(&proof.to_bytes()), Some(proof.clone()));
                hex(&proof.to_bytes())
            }
            "events" => hex(&Ordered::Events.root(&events(n(1)))),
            "range" => hex(&Ordered::Range.root(
                &(0..n(1))
                    .map(|b| Ordered::Events.root(&events(b % 3)))
                    .collect::<Vec<_>>(),
            )),
            "header" => hex(&merkle_root(
                &root(&tree(n(1))),
                &Ordered::Events.root(&events(n(2))),
            )),
            "shows" => {
                let root = unhex(f[1]).try_into().unwrap();
                match Proof::from_bytes(&unhex(f[3])).and_then(|p| check(&root, &key(n(2)), &p)) {
                    Some(Some(value)) => hex(&value),
                    Some(None) => "absent".into(),
                    None => "nothing".into(),
                }
            }
            "at" => {
                let tree = match f[1] {
                    "58" => Ordered::Events,
                    _ => Ordered::Range,
                };
                let (leaves, bytes) = (events(n(2)), unhex(f[4]));
                let root = tree.root(&leaves);
                let root = match f[5] {
                    // (the other tree's own root is another: this is the events')
                    "no" => Ordered::Events.root(&leaves),
                    _ => root,
                };
                let leaf = &leaves[n(3) as usize];
                let holds =
                    Place::from_bytes(&bytes).is_some_and(|proof| tree.check(&root, leaf, &proof));
                if holds {
                    let made = tree.prove(&leaves, n(3) as u64).unwrap();
                    assert_eq!(made.to_bytes(), bytes, "{line}");
                }
                ["no", "yes"][holds as usize].into()
            }
            other => panic!("{other}"),
        };
        assert_eq!(&got, f.last().unwrap(), "{line}");
        seen.insert(f[0]);
    }
    assert_eq!(seen.len(), 10, "every kind of line");
}

#[test]
fn the_last_write_of_a_path_wins_and_the_order_of_paths_is_nothing() {
    // 0..50 written, the odd ones removed, 1 written again, 2 overwritten
    // and then written as it was
    let mut writes: Vec<Entry> = (0..50).map(put).collect();
    writes.extend((1..50).step_by(2).map(remove));
    writes.push(put(1));
    writes.push(Entry {
        value: value_hash(b"passing"),
        ..put(2)
    });
    writes.push(put(2));
    let mut once = Leaves::new();
    apply(&mut once, &writes);
    let expected: Leaves = (0..50)
        .filter(|i| i % 2 == 0 || *i == 1)
        .map(|i| (key(i), value_hash(&i.to_be_bytes())))
        .collect();
    assert_eq!(once, expected);

    // One block or a block for each write
    let mut each = Leaves::new();
    for write in &writes {
        apply(&mut each, std::slice::from_ref(write));
    }
    assert_eq!(root(&each), root(&once));

    // Each path once, rising
    let last = last_writes(&writes);
    assert_eq!(last.len(), 50);
    assert!(last.windows(2).all(|w| w[0].path < w[1].path));
}

#[test]
fn a_present_key_is_proven_with_its_value_and_no_other() {
    for n in [1, 2, 3, 100] {
        let leaves = tree(n);
        let root = root(&leaves);
        for i in 0..n {
            let proof = prove(&leaves, &key(i));
            assert_eq!(
                check(&root, &key(i), &proof),
                Some(Some(value_hash(&i.to_be_bytes())))
            );
            // Of a path that has no leaf it never shows a value; under
            // another root it shows nothing
            assert!(!matches!(check(&root, &key(n), &proof), Some(Some(_))));
            assert_eq!(check(&EMPTY, &key(i), &proof), None);
            let refused = |change: &dyn Fn(&mut Proof)| {
                let mut changed = proof.clone();
                change(&mut changed);
                assert_eq!(check(&root, &key(i), &changed), None);
            };
            refused(&|p| p.value = value_hash(b"other"));
            refused(&|p| p.value = REMOVED);
            refused(&|p| p.count += 1);
            refused(&|p| p.count = 0);
            // A hash too many, one too few, one changed
            refused(&|p| p.siblings.push([1; 20]));
            if n > 1 {
                refused(&|p| p.siblings.truncate(p.siblings.len() - 1));
                refused(&|p| p.siblings[0][0] ^= 1);
            }
        }
    }
}

#[test]
fn an_absent_key_is_proven_absent() {
    for n in [1, 2, 3, 100] {
        let leaves = tree(n);
        for i in n..n + 200 {
            let proof = prove(&leaves, &key(i));
            assert_eq!(check(&root(&leaves), &key(i), &proof), Some(None));
        }
    }
    let none = Leaves::new();
    assert_eq!(prove(&none, &key(0)), Proof::default());
    assert_eq!(check(&root(&none), &key(0), &Proof::default()), Some(None));
    assert_eq!(check(&root(&tree(1)), &key(0), &Proof::default()), None);
}

/// The one that matters to a refund: no leaf of the tree, true as its own
/// proof is, passes as evidence that a key which IS there is not.
#[test]
fn a_present_key_cannot_be_shown_absent() {
    let leaves = tree(100);
    let root = root(&leaves);
    for target in 0..100 {
        for witness in 0..100 {
            let shown = check(&root, &key(target), &prove(&leaves, &key(witness)));
            assert_eq!(shown.is_some(), target == witness);
        }
    }
}

/// A leaf with the value hash that stands for a removal is no leaf a node
/// makes. Even under a root that has one, it shows nothing.
#[test]
fn a_removed_value_is_no_evidence() {
    let leaves = Leaves::from([(key(0), REMOVED)]);
    let root = root(&leaves);
    for target in [0, 1] {
        assert_eq!(
            check(&root, &key(target), &prove(&leaves, &key(target))),
            None
        );
    }
}

/// An empty value is a value: not a removal, and not any other value.
#[test]
fn an_empty_value_is_proven() {
    let mut leaves = tree(3);
    let without = root(&leaves);
    let value = value_hash(b"");
    apply(
        &mut leaves,
        &[Entry {
            path: key(9),
            value,
        }],
    );
    assert_ne!(root(&leaves), without);
    assert_eq!(
        check(&root(&leaves), &key(9), &prove(&leaves, &key(9))),
        Some(Some(value))
    );
    apply(&mut leaves, &[remove(9)]);
    assert_eq!(root(&leaves), without);
}

#[test]
fn a_leaf_is_proven_at_its_place_and_no_other() {
    for n in 1..20 {
        let leaves = events(n);
        let (count, root) = (n as u64, Ordered::Events.root(&leaves));
        assert_eq!(Ordered::Events.prove(&leaves, count), None);
        for i in 0..count {
            let proof = Ordered::Events.prove(&leaves, i).unwrap();
            let check = |change: &dyn Fn(&mut Place)| {
                let mut changed = proof.clone();
                change(&mut changed);
                Ordered::Events.check(&root, &leaves[i as usize], &changed)
            };
            assert!(check(&|_| {}));
            for place in (0..=count).filter(|place| *place != i) {
                assert!(!check(&|p| p.index = place));
            }
            // Of three leaves the last has the path it would have of two
            for other in (0..2 * count).filter(|other| *other != count) {
                assert!(!check(&|p| p.count = other), "{i} of {count} as of {other}");
            }
            assert!(!check(&|p| p.siblings.push([1; 20])));
        }
    }
}

/// The same leaves, and as many, in another kind of tree: another root.
#[test]
fn a_root_of_one_kind_is_no_root_of_another() {
    let one = Leaves::from([(key(0), value_hash(b"v"))]);
    let leaf = [leaf(&key(0), &value_hash(b"v"))];
    let (state, events, range) = (
        root(&one),
        Ordered::Events.root(&leaf),
        Ordered::Range.root(&leaf),
    );
    assert!(state != events && events != range && state != range);
    let proof = Ordered::Events.prove(&leaf, 0).unwrap();
    assert!(Ordered::Events.check(&events, &leaf[0], &proof));
    assert!(!Ordered::Events.check(&range, &leaf[0], &proof));
    assert!(!Ordered::Events.check(&state, &leaf[0], &proof));
}

/// What a verifier calls, against a header.
#[test]
fn a_header_proves_a_value_an_absence_and_an_event() {
    let (leaves, events) = (tree(20), events(5));
    let (state, event_root) = (root(&leaves), Ordered::Events.root(&events));
    let header = merkle_root(&state, &event_root);
    let word = |i: u32| i.to_be_bytes();
    let holds = |account, k: u32, value: Option<&[u8]>, proof: &Proof, events: &Hash| {
        state_holds(
            &header,
            (Kind::Row, account, &word(k)),
            value,
            proof,
            events,
        )
    };
    let (there, gone) = (prove(&leaves, &key(3)), prove(&leaves, &key(30)));
    assert!(holds(7, 3, Some(&word(3)), &there, &event_root));
    assert!(holds(7, 30, None, &gone, &event_root));
    // Another value, no value, another account, another key, other events
    assert!(!holds(7, 3, Some(&word(4)), &there, &event_root));
    assert!(!holds(7, 3, None, &there, &event_root));
    assert!(!holds(8, 3, Some(&word(3)), &there, &event_root));
    assert!(!holds(7, 4, Some(&word(3)), &there, &event_root));
    assert!(!holds(7, 3, Some(&word(3)), &there, &EMPTY));
    assert!(!holds(7, 30, Some(&word(30)), &gone, &event_root));
    // No header of a state with leaves shows a key absent by "no leaf"
    assert!(!holds(7, 30, None, &Proof::default(), &event_root));

    let proof = Ordered::Events.prove(&events, 4).unwrap();
    let event = |value: u32, index, state: &Hash| {
        let proof = Place {
            index,
            ..proof.clone()
        };
        event_holds(&header, (7, &word(4), &word(value)), &proof, state)
    };
    assert!(event(4, 4, &state));
    assert!(!event(5, 4, &state));
    assert!(!event(4, 3, &state));
    assert!(!event(4, 4, &EMPTY));
}

/// Inputs of one kind in the place of another.
#[test]
fn no_hash_of_one_kind_is_one_of_another() {
    // These three hash 41 bytes: only the first byte tells them apart
    let (a, b) = ([1; 20], [2; 20]);
    let inner = Ordered::Events.prove(&[a, b, a], 2).unwrap().siblings[0];
    let (leaf, header) = (leaf(&a, &b), merkle_root(&a, &b));
    assert!(inner != leaf && inner != header[..20] && leaf != header[..20]);
    // An account and key as a value
    let named = [&[1][..], &7u64.to_le_bytes(), b"key"].concat();
    assert_ne!(value_hash(&named), path(Kind::Row, 7, b"key"));
}

#[test]
fn bytes_that_are_no_proof_are_refused() {
    // (neither form can be read as the other: see the lengths)
    for n in 0..65 {
        assert!(Proof::from_bytes(&vec![0; 16 + 20 * n]).is_none());
        assert!(Place::from_bytes(&vec![0; 68 + 20 * n]).is_none());
    }
    let bytes = prove(&tree(17), &key(3)).to_bytes();
    assert!(Proof::from_bytes(&bytes).is_some());
    assert_eq!(Proof::from_bytes(&bytes[..bytes.len() - 1]), None);
    assert_eq!(Proof::from_bytes(&bytes[..bytes.len() - 20]), None);
    assert_eq!(Proof::from_bytes(&[&bytes[..], &[0; 20]].concat()), None);
    assert_eq!(Proof::from_bytes(&bytes[..67]), None);
}

/// The growing tree is held to [`Ordered::root`], which the vectors hold.
#[test]
fn a_growing_tree_has_the_root_of_its_leaves() {
    let some = |n: u32| value_hash(&n.to_le_bytes());
    for tree in [Ordered::Events, Ordered::Range] {
        let (mut growing, mut leaves) = (Growing::default(), vec![]);
        assert_eq!(growing.root(tree), EMPTY);
        for n in 0..35 {
            // Padded from here to every count up to 40
            for to in 0..40usize {
                let (mut padded, mut all) = (growing.clone(), leaves.clone());
                padded.pad_to(to as u64);
                all.resize(to.max(all.len()), EMPTY);
                assert_eq!(padded.root(tree), tree.root(&all), "{n} padded to {to}");
                // and it goes on from there
                padded.push(some(n));
                all.push(some(n));
                assert_eq!(padded.root(tree), tree.root(&all), "{n} after {to}");
            }
            growing.push(some(n));
            leaves.push(some(n));
            let (count, peaks) = (growing.count(), growing.peaks().to_vec());
            assert_eq!(
                Growing::from_parts(count, peaks.clone()),
                Some(growing.clone())
            );
            assert_eq!(Growing::from_parts(count + 1, peaks).is_some(), {
                (count + 1).count_ones() == count.count_ones()
            });
        }
    }
    // A chain's longest range, its one event in the first block
    let mut range = Growing::default();
    range.push(some(1));
    range.pad_to(1 << 16);
    let mut all = vec![EMPTY; 1 << 16];
    all[0] = some(1);
    assert_eq!(range.root(Ordered::Range), Ordered::Range.root(&all));
    assert_eq!(range.peaks().len(), 1);
}
