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
            "top" => hex(&merkle_root(&empty(), &value_hash(b"events"))),
            other => panic!("{other}"),
        };
        assert_eq!(&got, f.last().unwrap(), "{line}");
        seen += 1;
    }
    assert_eq!(seen, 17);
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
            // Of another path, or under another root, it shows nothing
            assert_eq!(check(&root, &key(n), &proof), None);
            assert_eq!(check(&empty(), &key(i), &proof), None);
            let Proof::Present { value, siblings } = proof else {
                panic!()
            };
            let with = |value, siblings| Proof::Present { value, siblings };
            let refused = |proof| assert_eq!(check(&root, &key(i), &proof), None);
            refused(with(value_hash(b"other"), siblings.clone()));
            refused(with(REMOVED, siblings.clone()));
            // A hash too many, one too few, one changed
            let mut more = siblings.clone();
            more.hashes.push([1; 20]);
            refused(with(value, more));
            if n > 1 {
                let mut fewer = siblings.clone();
                fewer.hashes.pop();
                refused(with(value, fewer));
                let mut changed = siblings.clone();
                changed.hashes[0][0] ^= 1;
                refused(with(value, changed));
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
    assert_eq!(prove(&none, &key(0)), Proof::Empty);
    assert_eq!(check(&root(&none), &key(0), &Proof::Empty), Some(None));
    assert_eq!(check(&root(&tree(1)), &key(0), &Proof::Empty), None);
}

/// The one that matters to a refund: no leaf of the tree, true as its own
/// proof is, passes as evidence that a key which IS there is not.
#[test]
fn a_present_key_cannot_be_shown_absent() {
    let leaves = tree(100);
    let root = root(&leaves);
    for target in 0..100 {
        for witness in 0..100 {
            let Proof::Present { value, siblings } = prove(&leaves, &key(witness)) else {
                panic!()
            };
            let claim = Proof::Absent {
                path: key(witness),
                value,
                siblings,
            };
            assert_eq!(check(&root, &key(target), &claim), None);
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
