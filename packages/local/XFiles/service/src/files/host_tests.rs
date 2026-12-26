//! `store` against stand-ins for the node's file calls: a test built for
//! the machine it runs on, with no node. (What the service does on a node
//! is the chain tests': `tests.rs`. They cannot make a node's file store
//! refuse.)
//!
//! The stand-ins keep what the node keeps, a pending file and a committed
//! file by name, and refuse when a test tells them to. As on the node
//! (`rust/node/psinode-native/src/file_store.rs`), an append that fails
//! may have written a part, and a commit that fails leaves the pending
//! file where it is; and a name the node does not take (`valid_name`
//! there) is refused.
#![allow(non_snake_case)]

use super::{name, read, store, Pending};
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Default)]
struct Node {
    pending: BTreeMap<String, Vec<u8>>,
    files: BTreeMap<String, Vec<u8>>,
    /// The next append writes this many bytes and fails.
    append_fails_after: Option<usize>,
    commit_fails: bool,
    /// How often the node's randomness was asked for.
    drawn: u64,
}

thread_local! {
    // (each test runs on a thread of its own, and has a node of its own)
    static NODE: RefCell<Node> = RefCell::new(Node::default());
}

unsafe fn text(pointer: *const u8, length: u32) -> String {
    String::from_utf8(std::slice::from_raw_parts(pointer, length as usize).to_vec()).unwrap()
}

/// The node's rule for a file's name: 1 to 128 lower-case letters or digits.
fn valid(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

#[no_mangle]
unsafe extern "C" fn fileAppend(n: *const u8, n_len: u32, data: *const u8, len: u32) -> i32 {
    let data = std::slice::from_raw_parts(data, len as usize);
    let name = text(n, n_len);
    if !valid(&name) {
        return -1;
    }
    NODE.with_borrow_mut(|node| {
        let fails_after = node.append_fails_after.take();
        let file = node.pending.entry(name).or_default();
        match fails_after {
            Some(written) => {
                file.extend_from_slice(&data[..written.min(data.len())]);
                -1
            }
            None => {
                file.extend_from_slice(data);
                0
            }
        }
    })
}

#[no_mangle]
unsafe extern "C" fn fileCommit(p: *const u8, p_len: u32, n: *const u8, n_len: u32) -> i32 {
    let (pending, name) = (text(p, p_len), text(n, n_len));
    if !valid(&pending) || !valid(&name) {
        return -1;
    }
    NODE.with_borrow_mut(|node| {
        if node.commit_fails || !node.pending.contains_key(&pending) {
            return -1;
        }
        let data = node.pending.remove(&pending).unwrap();
        // (a file that is there already stays, and the pending one is dropped)
        node.files.entry(name).or_insert(data);
        0
    })
}

#[no_mangle]
unsafe extern "C" fn fileRemove(n: *const u8, n_len: u32, pending: u32) -> i32 {
    let name = text(n, n_len);
    if !valid(&name) {
        return -1;
    }
    NODE.with_borrow_mut(|node| {
        let from = if pending != 0 {
            &mut node.pending
        } else {
            &mut node.files
        };
        if from.remove(&name).is_some() {
            0
        } else {
            -1
        }
    })
}

#[no_mangle]
unsafe extern "C" fn fileSize(n: *const u8, n_len: u32, pending: u32) -> i64 {
    let name = text(n, n_len);
    if !valid(&name) {
        return -1;
    }
    NODE.with_borrow(|node| {
        let from = if pending != 0 {
            &node.pending
        } else {
            &node.files
        };
        from.get(&name).map_or(-1, |data| data.len() as i64)
    })
}

#[no_mangle]
unsafe extern "C" fn fileRead(n: *const u8, n_len: u32, at: u64, dest: *mut u8, room: i32) -> i64 {
    let name = text(n, n_len);
    if !valid(&name) {
        return -1;
    }
    NODE.with_borrow(|node| {
        let Some(data) = node.files.get(&name) else {
            return -1;
        };
        let from = (at as usize).min(data.len());
        let count = (data.len() - from).min(room as usize);
        std::ptr::copy_nonoverlapping(data[from..].as_ptr(), dest, count);
        count as i64
    })
}

/// The node's randomness. Here: other bytes at each call, which is all
/// these tests ask of it.
#[no_mangle]
unsafe extern "C" fn getRandom(dest: *mut u8, len: usize) {
    let drawn = NODE.with_borrow_mut(|node| {
        node.drawn += 1;
        node.drawn.to_le_bytes()
    });
    for (at, byte) in std::slice::from_raw_parts_mut(dest, len)
        .iter_mut()
        .enumerate()
    {
        *byte = drawn[at % 8];
    }
}

/// The names of the pending files the node has.
fn pending() -> Vec<String> {
    NODE.with_borrow(|node| node.pending.keys().cloned().collect())
}

fn stored() -> Vec<String> {
    NODE.with_borrow(|node| node.files.keys().cloned().collect())
}

const NONE: Vec<String> = Vec::new();

// gofractally/psibase#3346
#[test]
fn a_store_whose_commit_is_refused_leaves_no_pending_file() {
    let (id, block) = ([1u8; 32], b"a block".to_vec());
    NODE.with_borrow_mut(|node| node.commit_fails = true);
    assert!(!store(&id, &block));
    assert_eq!(stored(), NONE);
    assert_eq!(pending(), NONE, "the pending file of a store that failed");
    // The next attempt stores the block
    NODE.with_borrow_mut(|node| node.commit_fails = false);
    assert!(store(&id, &block));
    assert_eq!(read(&id), Some(block));
    assert_eq!(pending(), NONE);
}

#[test]
fn a_store_whose_append_is_refused_leaves_no_pending_file() {
    let (id, block) = ([2u8; 32], b"a block".to_vec());
    // (the node had written a part of the block when its disk refused)
    NODE.with_borrow_mut(|node| node.append_fails_after = Some(3));
    assert!(!store(&id, &block));
    assert_eq!(stored(), NONE);
    assert_eq!(pending(), NONE, "the pending file of a store that failed");
    assert!(store(&id, &block));
    assert_eq!(read(&id), Some(block));
}

#[test]
fn a_block_is_stored_once_and_the_pending_file_of_another_attempt_is_left_alone() {
    let (id, block) = ([3u8; 32], b"a block".to_vec());
    // An attempt that has appended and not committed: one that is still
    // under way on another thread, or one the node ended there (nothing
    // was dropped). A store cannot tell which, and touches neither.
    let mut other = Pending::new(&id);
    assert!(other.append(b"half of ano"));
    std::mem::forget(other);
    let of_the_other = pending();
    assert_eq!(of_the_other.len(), 1);
    assert!(store(&id, &block));
    assert_eq!(stored(), vec![name('b', &id)]);
    assert_eq!(read(&id), Some(block.clone()));
    assert_eq!(pending(), of_the_other);
    // The block is there: a second store writes nothing and commits nothing
    NODE.with_borrow_mut(|node| node.commit_fails = true);
    assert!(store(&id, b"other bytes under the same name"));
    assert_eq!(read(&id), Some(block));
    assert_eq!(pending(), of_the_other);
}

// gofractally/psibase#3353: the node runs requests on several threads, and
// two of them store one block at the same time. Here the steps of the two
// stores are taken by hand, in the order that put two copies of the block
// under the block's name.
#[test]
fn two_stores_of_one_block_at_once_store_exactly_the_block() {
    let (id, block) = ([4u8; 32], b"a block".to_vec());
    let final_name = name('b', &id);
    let mut a = Pending::new(&id);
    let mut b = Pending::new(&id);
    assert!(a.append(&block));
    assert!(b.append(&block));
    let first = a.commit(&final_name);
    // (the block is there by now: the node drops the second file, and says yes)
    let second = b.commit(&final_name);
    assert_eq!(read(&id), Some(block), "the file under the block's name");
    assert!(first && second, "both stores of the block");
    assert_eq!(pending(), NONE);
}

/// One store's append writes a part of the block and is refused, while
/// another store of the same block is under way. The one that failed
/// ends (its pending file is dropped) before the other commits, or after.
fn one_of_two_stores_fails_part_way(id: [u8; 32], ends_first: bool) {
    let block = b"a block".to_vec();
    let final_name = name('b', &id);
    let mut a = Pending::new(&id);
    let mut b = Pending::new(&id);
    NODE.with_borrow_mut(|node| node.append_fails_after = Some(3));
    assert!(!a.append(&block));
    assert!(b.append(&block));
    let committed = if ends_first {
        drop(a);
        b.commit(&final_name)
    } else {
        let committed = b.commit(&final_name);
        drop(a);
        committed
    };
    assert_eq!(read(&id), Some(block), "the file under the block's name");
    assert!(committed, "the store that nothing refused");
    assert_eq!(pending(), NONE);
}

#[test]
fn a_store_that_failed_part_way_and_ended_does_not_take_the_file_of_another() {
    one_of_two_stores_fails_part_way([5u8; 32], true);
}

#[test]
fn a_store_that_failed_part_way_leaves_no_part_in_the_block_of_another() {
    one_of_two_stores_fails_part_way([6u8; 32], false);
}
