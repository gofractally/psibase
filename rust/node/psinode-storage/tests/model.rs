//! T03's differential test: the same random sequence of `upsert / remove /
//! delta put / delta erase / save / restore / apply / seek` on the adapter
//! and on a `BTreeMap`, every read compared.

mod common;
use common::{Rng, Scratch};
use psinode_storage::*;
use std::collections::BTreeMap;

type Map = BTreeMap<Vec<u8>, Vec<u8>>;
type Changes = BTreeMap<Vec<u8>, Option<Vec<u8>>>;

fn merged(base: &Map, changes: &Changes) -> Map {
    let mut result = base.clone();
    for (k, v) in changes {
        match v {
            Some(v) => {
                result.insert(k.clone(), v.clone());
            }
            None => {
                result.remove(k);
            }
        }
    }
    result
}

type Found = Option<(Vec<u8>, Vec<u8>)>;

fn own(found: Option<(&Vec<u8>, &Vec<u8>)>) -> Found {
    found.map(|(k, v)| (k.clone(), v.clone()))
}
fn model_ge(m: &Map, key: &[u8]) -> Found {
    own(m.range(key.to_vec()..).next())
}
fn model_lt(m: &Map, key: &[u8]) -> Found {
    own(m.range(..key.to_vec()).next_back())
}
fn model_max(m: &Map, prefix: &[u8]) -> Found {
    own(m.iter().rev().find(|(k, _)| k.starts_with(prefix)))
}

struct Reads<'a> {
    session: &'a ReadSession,
    root: &'a SharedRoot,
    delta: Option<&'a Delta>,
}

impl Reads<'_> {
    fn seek(&self, kind: u8, key: &[u8]) -> Found {
        let (mut k, mut v) = (b"stale".to_vec(), b"stale".to_vec());
        let found = match (self.delta, kind) {
            (Some(d), 0) => self.session.get_greater_equal_through(
                self.root,
                d,
                key,
                Some(&mut k),
                Some(&mut v),
                None,
            ),
            (Some(d), 1) => {
                self.session
                    .get_less_than_through(self.root, d, key, Some(&mut k), Some(&mut v), None)
            }
            (Some(d), _) => {
                self.session
                    .get_max_through(self.root, d, key, Some(&mut k), Some(&mut v), None)
            }
            (None, 0) => {
                self.session
                    .get_greater_equal(self.root, key, Some(&mut k), Some(&mut v), None)
            }
            (None, 1) => {
                self.session
                    .get_less_than(self.root, key, Some(&mut k), Some(&mut v), None)
            }
            (None, _) => self
                .session
                .get_max(self.root, key, Some(&mut k), Some(&mut v), None),
        }
        .unwrap();
        found.then_some((k, v))
    }
    fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        let mut v = b"stale".to_vec();
        let found = match self.delta {
            Some(d) => self.session.get_through(self.root, d, key, Some(&mut v)),
            None => self.session.get_into(self.root, key, Some(&mut v), None),
        }
        .unwrap();
        found.then_some(v)
    }
    fn check(&self, model: &Map, key: &[u8], what: &str) {
        assert_eq!(
            self.get(key),
            model.get(key).cloned(),
            "{what}: get {key:x?}"
        );
        assert_eq!(
            self.seek(0, key),
            model_ge(model, key),
            "{what}: greater-equal {key:x?}"
        );
        assert_eq!(
            self.seek(1, key),
            model_lt(model, key),
            "{what}: less-than {key:x?}"
        );
        assert_eq!(
            self.seek(2, key),
            model_max(model, key),
            "{what}: max {key:x?}"
        );
    }
    fn check_all(&self, model: &Map, what: &str) {
        // forward and backward iteration the way the node does it
        let mut key = Vec::new();
        let mut seen = Map::new();
        while let Some((k, v)) = self.seek(0, &key) {
            seen.insert(k.clone(), v);
            key = k;
            key.push(0);
        }
        assert_eq!(&seen, model, "{what}: forward iteration");
        let mut back = Vec::new();
        let mut at = self.seek(2, b"");
        while let Some((k, _)) = at {
            at = self.seek(1, &k);
            back.push(k);
        }
        back.reverse();
        assert_eq!(
            back,
            model.keys().cloned().collect::<Vec<_>>(),
            "{what}: backward iteration"
        );
    }
}

fn run(seed: u64, operations: u32) -> u64 {
    let scratch = Scratch::new("model");
    let db = Database::open(
        &scratch.join("db"),
        &DatabaseConfig::with_sizes(1 << 27),
        OpenMode::CreateNew,
    )
    .unwrap();
    let writer = db.start_write_session();
    let reader = db.start_read_session();
    let mut rng = Rng(seed);

    let mut root = SharedRoot::null();
    let mut base = Map::new();
    let mut delta = Delta::new();
    let mut changes = Changes::new();
    // open marks, oldest first, with the changes as they were
    let mut marks: Vec<(Mark, Changes)> = Vec::new();
    let mut reads = 0u64;

    for step in 0..operations {
        let what = format!("seed {seed} step {step}");
        match rng.below(100) {
            0..=9 => {
                let (k, v) = (rng.key(), rng.value());
                writer.upsert(&mut root, &k, &v).unwrap();
                base.insert(k, v);
            }
            10..=14 => {
                let k = rng.key();
                writer.remove(&mut root, &k).unwrap();
                base.remove(&k);
            }
            15..=44 => {
                let (k, v) = (rng.key(), rng.value());
                delta.put(&k, &v).unwrap();
                changes.insert(k, Some(v));
            }
            45..=59 => {
                let k = rng.key();
                delta.erase(&k);
                changes.insert(k, None);
            }
            60..=66 => {
                if marks.len() < 6 {
                    marks.push((delta.save(), changes.clone()));
                }
            }
            67..=71 => {
                if !marks.is_empty() {
                    let to = rng.below(marks.len() as u64) as usize;
                    delta.restore(&marks[to].0);
                    changes = marks[to].1.clone();
                    // a mark can be restored to more than once; later ones are gone
                    marks.truncate(to + 1);
                    if rng.below(2) == 0 {
                        marks.pop();
                    }
                }
            }
            72..=74 => {
                // apply at a mark: the tree as an open nested session saw it
                if !marks.is_empty() {
                    let at = rng.below(marks.len() as u64) as usize;
                    let mut copy = root.clone();
                    writer.apply(&mut copy, &delta, Some(&marks[at].0)).unwrap();
                    let expected = merged(&base, &marks[at].1);
                    let r = Reads {
                        session: &reader,
                        root: &copy,
                        delta: None,
                    };
                    r.check_all(&expected, &what);
                    reads += 2 * expected.len() as u64 + 2;
                }
            }
            75..=77 => {
                // the fold: everything applied, the changes dropped
                writer.apply(&mut root, &delta, None).unwrap();
                base = merged(&base, &changes);
                assert_eq!(delta.empty(), changes.is_empty());
                delta.clear();
                changes.clear();
                marks.clear();
                assert!(delta.empty() && delta.bytes() == 0);
            }
            78 => {
                root = SharedRoot::null();
                base.clear();
            }
            79 => {
                let through = Reads {
                    session: &reader,
                    root: &root,
                    delta: Some(&delta),
                };
                let now = merged(&base, &changes);
                through.check_all(&now, &what);
                reads += 2 * now.len() as u64 + 2;
            }
            _ => {}
        }
        assert_eq!(delta.empty(), changes.is_empty(), "{what}");
        let key = rng.key();
        let now = merged(&base, &changes);
        Reads {
            session: &reader,
            root: &root,
            delta: Some(&delta),
        }
        .check(&now, &key, &what);
        Reads {
            session: &writer,
            root: &root,
            delta: None,
        }
        .check(&base, &key, &what);
        let (lower, upper) = (rng.key(), rng.key());
        let expected = if upper.is_empty() {
            base.range(lower.clone()..).next().is_none()
        } else {
            !base
                .range(lower.clone()..)
                .next()
                .is_some_and(|(k, _)| k < &upper)
        };
        assert_eq!(
            reader.is_empty(&root, &lower, &upper).unwrap(),
            expected,
            "{what}: is_empty"
        );
        reads += 9;
    }
    reads
}

#[test]
fn the_adapter_agrees_with_a_model() {
    let mut reads = 0;
    for seed in [1, 2, 3, 0xdead_beef] {
        reads += run(seed, 25_000);
    }
    eprintln!("storage model: 4 seeds, 100000 operations, {reads} reads compared");
}

#[test]
fn a_mark_taken_before_the_first_change_restores_to_nothing() {
    let mut delta = Delta::new();
    let mark = delta.save();
    assert_eq!(mark.size(), 0);
    delta.put(b"k", b"v").unwrap();
    assert!(!delta.empty() && delta.bytes() > 0);
    let inner = delta.save();
    delta.erase(b"k");
    delta.restore(&inner);
    let bytes = delta.bytes();
    delta.restore(&mark);
    assert!(delta.empty());
    assert_eq!(delta.bytes(), bytes, "rolling back lowered bytes()");
    delta.clear();
    assert_eq!(delta.bytes(), 0);
}

#[test]
fn a_cancelled_request_is_stopped_at_storage_calls_and_changes_nothing() {
    use psinode_storage::accounting::{Cancelled, Scope};
    use std::cell::Cell;
    use std::rc::Rc;
    let scratch = Scratch::new("cancel");
    let db = Database::open(
        &scratch.join("db"),
        &DatabaseConfig::with_sizes(1 << 27),
        OpenMode::CreateNew,
    )
    .unwrap();
    let writer = db.start_write_session();
    let mut root = SharedRoot::null();
    writer.upsert(&mut root, b"a", b"1").unwrap();
    let mut delta = Delta::new();
    for i in 0..20u8 {
        delta.put(&[b'k', i], &[i]).unwrap();
    }
    // Cancel at the n-th check, for every n an apply reaches.
    let mut n = 0u32;
    loop {
        let budget = Rc::new(Cell::new(n));
        let counter = budget.clone();
        let before = root.clone();
        let result = {
            let _scope = Scope::new(move || {
                if counter.get() == 0 {
                    return Err(Cancelled("cancelled".into()));
                }
                counter.set(counter.get() - 1);
                Ok(())
            });
            writer.apply(&mut root, &delta, None)
        };
        match result {
            Err(Error::Cancelled(_)) => {
                assert!(root.ptr_eq(&before), "a cancelled apply replaced the root");
                assert_eq!(writer.get(&root, b"k\x00").unwrap(), None);
            }
            Err(e) => panic!("{e}"),
            Ok(()) => break,
        }
        n += 1;
    }
    assert!(n >= 20, "apply checks the budget for every key");
    assert_eq!(writer.get(&root, &[b'k', 19]).unwrap(), Some(vec![19]));
    // outside the scope nothing is checked
    writer.upsert(&mut root, b"b", b"2").unwrap();
}
