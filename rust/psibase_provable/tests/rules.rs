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
    let mut seen = 0;
    for line in text.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let got = match f[0] {
            "path" => {
                let kind = [Kind::Code, Kind::Row, Kind::Event][f[1].parse::<usize>().unwrap()];
                hex(&path(kind, f[2].parse().unwrap(), &unhex(f[3])))
            }
            "value" => hex(&value_hash(&unhex(f[1]))),
            "root" => hex(&root(&tree(f[1].parse().unwrap()))),
            "bits" => {
                let (low, mut lowest, mut high) = ([0; 20], [0; 20], [0; 20]);
                lowest[19] = 1;
                high[0] = 0x80;
                let paths = match f[1] {
                    "last" => vec![low, lowest],
                    "first" => vec![low, high],
                    "both" => vec![low, lowest, high],
                    other => panic!("{other}"),
                };
                hex(&root(
                    &paths.into_iter().map(|p| (p, value_hash(&p))).collect(),
                ))
            }
            "top" => hex(&merkle_root(&EMPTY, &value_hash(b"events"))),
            "events" => hex(&Ordered::Events.root(&events(f[1].parse().unwrap()))),
            "range" => hex(&Ordered::Range.root(
                &(0..f[1].parse().unwrap())
                    .map(|b: u32| Ordered::Events.root(&events(b % 3)))
                    .collect::<Vec<_>>(),
            )),
            other => panic!("{other}"),
        };
        assert_eq!(&got, f.last().unwrap(), "{line}");
        seen += 1;
    }
    assert_eq!(seen, 30);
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
        for i in 0..count {
            let leaf = &leaves[i as usize];
            let way = siblings(&leaves, i as usize);
            let check =
                |place, count, way: &[Hash]| Ordered::Events.check(&root, leaf, place, count, way);
            assert!(check(i, count, &way));
            for place in (0..=count).filter(|place| *place != i) {
                assert!(!check(place, count, &way));
            }
            // Of three leaves the last has the path it would have of two
            for other in (0..2 * count).filter(|other| *other != count) {
                assert!(!check(i, other, &way), "{i} of {count} as of {other}");
            }
            assert!(!check(i, count, &[&way[..], &[[1; 20]]].concat()));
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
    assert!(Ordered::Events.check(&events, &leaf[0], 0, 1, &[]));
    assert!(!Ordered::Events.check(&range, &leaf[0], 0, 1, &[]));
    assert!(!Ordered::Events.check(&state, &leaf[0], 0, 1, &[]));
}
