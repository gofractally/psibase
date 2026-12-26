//! The host call `key_checkers` (`psibase_client_plugin::host`): what a
//! plugin sends for it and what it is handed, with the host played by
//! hand.
//!
//! The answer is the body of the node's `GET /common/checkers`, as bytes.
//! They are not read here: their one reader is the crate
//! `psibase_checker_list`, which a plugin that asks links, and the file of
//! cases every reader is held to (doc/consensus/vectors/checkers.json) is
//! played by those plugins' own tests, with a host that fails and a host
//! without the call.

use pcp::envelope::{HOST, OK};
use pcp::host::api::args;
use pcp::rt::testing as played;
use pcp::{interface, Result};
use psibase_client_plugin as pcp;

interface! {
    pub trait Api = "keys" {
        /// The node's list as the host handed it over.
        fn list() -> Vec<u8>;
    }
}

struct Keys;

impl ApiHandler for Keys {
    async fn list(&self) -> Result<Vec<u8>> {
        pcp::host::key_checkers().await
    }
}

fn dispatcher(message: pcp::Incoming) -> pcp::LocalFuture<Result<Vec<u8>>> {
    Box::pin(async move { api_dispatch(&Keys, &message.method, &message.body).await })
}

/// The plugin's `list`, the host answering `key_checkers` with `answer`:
/// what the plugin replied.
fn list(request: u64, answer: &[u8]) -> Vec<u8> {
    played::request(dispatcher, "keys/view", request, "list", psio::to_pssz(&()));
    let sent = played::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let call = &sent[0];
    // Asked of the host, by this name, with NOTHING: the call's record is
    // empty, and its body is what a record with no member packs to. A
    // host reads nothing of it.
    assert_eq!(
        (call.to.as_str(), call.method.as_str()),
        (HOST, "key_checkers"),
        "{}",
        String::from_utf8_lossy(&call.body)
    );
    assert_eq!(call.body, psio::to_pssz(&args::key_checkers {}));
    assert_eq!(call.body, psio::to_pssz(&()));
    // The answer: the bytes, packed as `read_file`'s are.
    played::reply(
        dispatcher,
        call.request,
        OK,
        psio::to_pssz(&answer.to_vec()),
    );
    let sent = played::sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].method, OK);
    psio::from_pssz::<Vec<u8>>(&sent[0].body).unwrap()
}

/// THE FAULT THIS CATCHES: the call sent under another name or with
/// something in its body (a host would answer "no such method", or read
/// arguments nobody declared), or its answer read as anything but the
/// bytes the host handed over: two entries of 16 bytes come back as those
/// 32 bytes, zero bytes inside them and all, and the node's empty list as
/// no bytes.
#[test]
fn the_list_of_checkers_is_asked_with_nothing_and_handed_over_as_bytes() {
    played::reset();
    played::login(dispatcher, "alice", "keys", "c0ffee");
    played::sent();

    let two: Vec<u8> = (0u8..32).map(|byte| byte.wrapping_mul(37)).collect();
    assert_eq!(two[0], 0);
    assert_eq!(list(1, &two), two);
    // Asked again, the host is asked again: nothing of the answer is kept here.
    assert_eq!(list(2, &[]), Vec::<u8>::new());
}
