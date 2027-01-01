//! WHAT THE LIBRARY ASKS A CHECKER FOR A PROOF OF POSSESSION, AND WHICH
//! ANSWER IT TAKES (doc/consensus/claims-build.md, 5.5;
//! `psibase::checker_accepts_possession`; gofractally/psibase#3275).
//!
//! A service asks the node to run the code a claim names through the
//! native function `call`. This program stands in for the node: it
//! defines `call`, keeps what the library handed it, and answers as the
//! test tells it to. So the two halves of the library's function are held
//! with no chain: what the code is shown, and that the one byte 01 is the
//! only acceptance.
//!
//! One test: nothing else of this program reaches the stand-in.

use psibase::{checker_accepts_possession, AccountNumber, MethodNumber};
use std::cell::RefCell;

/// One question as the stand-in was handed it.
struct Asked {
    sender: u64,
    service: u64,
    method: u64,
    arguments: Vec<u8>,
    flags: u64,
}

/// What the stand-in was asked, and what it answers the next question:
/// the bytes, and whether they are an abort's.
#[derive(Default)]
struct Node {
    asked: Vec<Asked>,
    answer: Vec<u8>,
    aborts: bool,
}

thread_local! {
    static NODE: RefCell<Node> = RefCell::new(Node::default());
}

/// The node's `call` for this program alone (the import the library
/// declares in `native_raw.rs`). It answers as the node does: what fits
/// the destination is written there and the full size is returned; an
/// abort returns `-size - 1`, its bytes written in place of a value.
#[no_mangle]
pub extern "C" fn call(
    sender: u64,
    service: u64,
    method: u64,
    args: *const u8,
    args_len: u32,
    flags: u64,
    dest: *mut u8,
    dest_size: i32,
) -> i64 {
    let arguments = unsafe { std::slice::from_raw_parts(args, args_len as usize) }.to_vec();
    NODE.with(|node| {
        let mut node = node.borrow_mut();
        node.asked.push(Asked {
            sender,
            service,
            method,
            arguments,
            flags,
        });
        let fits = node.answer.len().min(dest_size.max(0) as usize);
        unsafe { std::ptr::copy_nonoverlapping(node.answer.as_ptr(), dest, fits) };
        let size = node.answer.len() as i64;
        match node.aborts {
            true => -size - 1,
            false => size,
        }
    })
}

/// The code answers `answer` (an abort's bytes where `aborts`), and the
/// library is asked about `key` for `account`.
fn asked(answer: &[u8], aborts: bool, hash: &[u8; 32], account: &str, key: &[u8]) -> bool {
    NODE.with(|node| {
        let mut node = node.borrow_mut();
        node.answer = answer.to_vec();
        node.aborts = aborts;
    });
    checker_accepts_possession(&(*hash).into(), named(account), key, b"a proof")
}

fn named(account: &str) -> AccountNumber {
    AccountNumber::from_exact(account).unwrap_or_else(|e| panic!("{account}: {e}"))
}

/// THE FAULT THIS CATCHES: an answer other than the one byte 01 taken for
/// an acceptance (nothing at all, `false`, a longer answer that begins
/// with 01, an abort whose bytes begin with 01); and the code shown
/// anything but what was handed in: another account or key, the service's
/// own account in the account's place, the arguments without the 32 bytes
/// that name the code, a method or a run mode of another question.
#[test]
fn a_proof_of_possession_is_asked_of_the_code_named_and_only_01_accepts() {
    let mut hash = [0u8; 32];
    for (at, byte) in hash.iter_mut().enumerate() {
        *byte = 0xa0 + at as u8;
    }
    let ask = |answer: &[u8], aborts: bool| asked(answer, aborts, &hash, "alice", b"a key");

    // ONLY THE ONE BYTE 01 IS AN ACCEPTANCE.
    assert!(ask(&[1], false), "the code answered true");
    assert!(!ask(&[0], false), "the code answered false");
    assert!(!ask(&[], false), "the code answered nothing");
    assert!(!ask(&[1, 0], false), "two bytes, the first of them 01");
    assert!(!ask(&[2], false), "one byte that is neither");
    assert!(!ask(&[1], true), "an abort whose one byte is 01");
    assert!(!ask(b"no", true), "an abort with a text");
    assert!(!ask(&[], true), "an abort with no bytes");

    // Another account, another key, other code: the next question is of
    // those, and nothing is left of the one before.
    let other = [0x11u8; 32];
    assert!(asked(&[1], false, &other, "bob", b"another key"));

    // WHAT THE CODE IS SHOWN. An action by hash: no account is named, the
    // 32 bytes of the code's hash go before the arguments, and the
    // arguments are those of `verifyPop` as `verify-bls` declares it: the
    // account, the key, the proof. Asked in the run mode `verify` (3),
    // with the asking service's own account as the sender (outside a
    // service that is 0, as `get_service` says).
    NODE.with(|node| {
        let node = node.borrow();
        assert_eq!(node.asked.len(), 9);
        for (at, question) in node.asked.iter().enumerate() {
            let (hash, account, key): (&[u8; 32], &str, &[u8]) = match at {
                8 => (&other, "bob", b"another key"),
                _ => (&hash, "alice", b"a key"),
            };
            assert_eq!(question.sender, psibase::get_service().value, "{at}");
            assert_eq!(question.service, 0, "{at}: an action by hash");
            assert_eq!(
                question.method,
                MethodNumber::from("verifyPop").value,
                "{at}"
            );
            assert_eq!(question.flags, 3, "{at}: the run mode verify");
            assert_eq!(question.arguments[..32], hash[..], "{at}: the code");
            let (shown_account, shown_key, shown_proof) =
                psio::from_pssz::<(AccountNumber, Vec<u8>, Vec<u8>)>(&question.arguments[32..])
                    .unwrap_or_else(|e| panic!("{at}: the arguments are not verifyPop's: {e:?}"));
            assert_eq!(shown_account, named(account), "{at}");
            assert_eq!(shown_key, key, "{at}");
            assert_eq!(shown_proof, b"a proof", "{at}");
        }
    });
}
