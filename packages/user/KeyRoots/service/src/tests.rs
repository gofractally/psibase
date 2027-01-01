//! The directory and its queries on a test chain.

#![cfg(test)]

use crate::tables::*;
use crate::*;
use psibase::*;
use psibase_app_keys::{root_private, KIND_ENC, KIND_SIG};

pub(crate) const KEY_ROOTS: AccountNumber = account!("key-roots");

pub(crate) type Outcome = Result<(), psibase::Error>;

/// Why a call was refused; empty if it was not.
pub(crate) fn why<T>(result: Result<T, anyhow::Error>) -> String {
    result
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default()
}

/// A real pair of roots, as a vault makes them: of `account`, from the secret `p`.
fn pair(p: u8, account: AccountNumber) -> (Vec<u8>, Vec<u8>) {
    let root = |kind| {
        root_private(&[p; 32], &[7; 32], account.value, kind)
            .unwrap()
            .public()
            .unwrap()
            .encode()
            .to_vec()
    };
    (root(KIND_ENC), root(KIND_SIG))
}

pub(crate) fn set(
    chain: &Chain,
    account: AccountNumber,
    expect: u32,
    p: u8,
) -> Result<(), anyhow::Error> {
    let (enc, sig) = pair(p, account);
    Wrapper::push_from(chain, account)
        .set(expect, SUITE, enc, sig)
        .get()
}

fn now(chain: &Chain) -> u32 {
    let status = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .unwrap();
    status.current.time.ticks()
}

fn pass(chain: &Chain, seconds: i64) {
    chain.start_block_after(MicroSeconds::from_ticks(seconds * 1_000_000));
}

fn row(chain: &Chain, account: AccountNumber) -> Option<Roots> {
    chain
        .open::<Roots, RootsTable>()
        .get_index_pk()
        .get(&account)
}

fn all_rows(chain: &Chain) -> Vec<Roots> {
    chain
        .open::<Roots, RootsTable>()
        .get_index_pk()
        .iter()
        .collect()
}

fn history(chain: &Chain) -> Vec<History> {
    chain
        .open::<History, HistoryTable>()
        .get_index_pk()
        .iter()
        .collect()
}

pub(crate) fn people(chain: &Chain) -> Result<[AccountNumber; 3], psibase::Error> {
    let all = [account!("alice"), account!("bob"), account!("carol")];
    for account in all {
        chain.new_account(account)?;
    }
    Ok(all)
}

// The queries.

fn door(
    chain: &Chain,
    host: &str,
    login: &str,
    via: bool,
    post: psio::graphql::Post,
) -> Result<Vec<u8>, String> {
    let mut headers = Vec::new();
    if !login.is_empty() {
        headers.push(HttpHeader::new("Authorization", &format!("Bearer {login}")));
    }
    if via {
        headers.push(HttpHeader::new("X-Psibase-Via", "another"));
    }
    let (method, target, body) = match post {
        psio::graphql::Post::Schema => ("GET", "/pql-schema", Vec::new()),
        psio::graphql::Post::Query(body) => ("POST", "/pql", body.to_vec()),
    };
    let content = if method == "POST" {
        "application/octet-stream"
    } else {
        ""
    };
    let reply = chain
        .http(&HttpRequest {
            host: host.into(),
            method: method.into(),
            target: target.into(),
            contentType: content.into(),
            body: body.into(),
            headers,
        })
        .map_err(|error| error.to_string())?;
    if reply.status != 200 {
        return Err(format!(
            "status {}: {}",
            reply.status,
            String::from_utf8_lossy(&reply.body)
        ));
    }
    Ok(reply.body.to_vec())
}

/// A query as `user` (nobody, for `None`): the whole reply, as the JSON of a GraphQL response.
pub(crate) fn ask_through(
    chain: &Chain,
    user: Option<AccountNumber>,
    via: bool,
    query: &str,
) -> serde_json::Value {
    let login = user
        .map(|user| chain.login(user, KEY_ROOTS).unwrap())
        .unwrap_or_default();
    let handlers = psibase::schema_handlers();
    let answer = psio::graphql::Client::plain_json()
        .graphql::<String>(
            query,
            &psio::graphql::Variables::new(),
            Some(&handlers),
            |post| door(chain, &format!("{KEY_ROOTS}.psibase.io"), &login, via, post),
        )
        .unwrap_or_else(|error| panic!("{query}: {error}"));
    serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"))
}

pub(crate) fn answer(chain: &Chain, user: AccountNumber, query: &str) -> serde_json::Value {
    let reply = ask_through(chain, Some(user), false, query);
    assert!(reply.get("errors").is_none(), "{query}: {reply}");
    reply["data"].clone()
}

pub(crate) fn refusal(reply: &serde_json::Value) -> String {
    reply["errors"][0]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

const FIELDS: &str =
    "account state roots { account version suite encRoot sigRoot setAt replacedAt }";

pub(crate) fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
        .collect()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    psio::hex::to_hex_lower(bytes)
}

// -------------------------------------------------------------------- set

#[psibase::test_case(packages("KeyRoots"))]
fn the_first_pair_is_version_1_and_each_change_is_the_next_and_the_old_pair_is_kept(
    chain: psibase::Chain,
) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    assert_eq!(row(&chain, alice), None);
    // No row yet: only "from none" is taken.
    for wrong in [1, 2, u32::MAX] {
        assert!(why(set(&chain, alice, wrong, 1)).contains(NOT_AT_VERSION));
    }
    assert_eq!(row(&chain, alice), None);
    let first = now(&chain);
    set(&chain, alice, 0, 1)?;
    let (enc, sig) = pair(1, alice);
    assert_eq!(
        row(&chain, alice),
        Some(Roots {
            account: alice,
            version: 1,
            suite: 1,
            enc_root: enc.clone(),
            sig_root: sig.clone(),
            set_at: first
        })
    );
    assert_eq!(history(&chain), vec![]);

    // A change names the version it replaces; anything else is refused and changes nothing.
    for wrong in [2, 7] {
        assert!(why(set(&chain, alice, wrong, 2)).contains(NOT_AT_VERSION));
    }
    assert_eq!(row(&chain, alice).unwrap().version, 1);
    pass(&chain, 100);
    let second = now(&chain);
    set(&chain, alice, 1, 2)?;
    pass(&chain, 100);
    let third = now(&chain);
    set(&chain, alice, 2, 3)?;
    let (enc3, sig3) = pair(3, alice);
    assert_eq!(
        row(&chain, alice),
        Some(Roots {
            account: alice,
            version: 3,
            suite: 1,
            enc_root: enc3,
            sig_root: sig3,
            set_at: third
        })
    );
    // Every pair that was replaced is there, with when.
    let (enc2, sig2) = pair(2, alice);
    assert_eq!(
        history(&chain),
        vec![
            History {
                account: alice,
                version: 1,
                suite: 1,
                enc_root: enc,
                sig_root: sig,
                set_at: first,
                replaced_at: second
            },
            History {
                account: alice,
                version: 2,
                suite: 1,
                enc_root: enc2,
                sig_root: sig2,
                set_at: second,
                replaced_at: third
            },
        ]
    );
    // The row is the sender's own: nobody else's changed.
    set(&chain, bob, 0, 4)?;
    assert_eq!(row(&chain, alice).unwrap().version, 3);
    assert_eq!(row(&chain, bob).unwrap().version, 1);
    assert_eq!(history(&chain).len(), 2);
    Ok(())
}

/// THE RACE OF TWO DEVICES AT FIRST USE. Each read "no pair" and each adds
/// `set(0, ...)` to the end of a transaction its person makes: the second
/// to land finds a pair. It must not take that transaction down, and must
/// change nothing: the same pair again, or another passkey's pair.
/// Planted and caught: "from none" over the same pair aborts (the service
/// as it was); it is written over the pair there (adopted: the version or
/// the pair moves); it leaves a `History` row; it moves `set_at`.
#[psibase::test_case(packages("KeyRoots"))]
fn from_none_over_a_pair_that_is_there_does_nothing_and_succeeds(chain: psibase::Chain) -> Outcome {
    let [alice, _, _] = people(&chain)?;
    let first = now(&chain);
    set(&chain, alice, 0, 1)?;
    let (enc, sig) = pair(1, alice);
    let there = Roots {
        account: alice,
        version: 1,
        suite: 1,
        enc_root: enc,
        sig_root: sig,
        set_at: first,
    };
    assert_eq!(row(&chain, alice), Some(there.clone()));
    pass(&chain, 100);
    // The other device of the same passkey: the same pair.
    set(&chain, alice, 0, 1)?;
    assert_eq!(row(&chain, alice), Some(there.clone()));
    // A device of another passkey: another pair. Not adopted.
    set(&chain, alice, 0, 2)?;
    assert_eq!(row(&chain, alice), Some(there.clone()));
    assert_eq!(history(&chain), vec![]);
    // What is not an honest sender's is refused there as anywhere.
    let bad = Wrapper::push_from(&chain, alice)
        .set(0, 9, pair(1, alice).0, pair(1, alice).1)
        .get();
    assert!(why(bad).contains(UNKNOWN_SUITE));
    // And a change is still a change: it names the version it replaces.
    set(&chain, alice, 1, 2)?;
    assert_eq!(row(&chain, alice).unwrap().version, 2);
    assert_eq!(history(&chain).len(), 1);
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn only_the_account_sets_its_roots(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol] = people(&chain)?;
    set(&chain, alice, 0, 1)?;
    // The action has no field for an account: whatever anybody sends is about the sender. Bob sending alice's
    // own roots, or roots made for alice, sets BOB's row and leaves alice's as it was.
    let (enc, sig) = pair(1, alice);
    Wrapper::push_from(&chain, bob)
        .set(0, SUITE, enc.clone(), sig.clone())
        .get()?;
    let (enc9, sig9) = pair(9, alice);
    Wrapper::push_from(&chain, carol)
        .set(0, SUITE, enc9, sig9)
        .get()?;
    assert_eq!(
        row(&chain, alice).map(|row| (row.version, row.enc_root, row.sig_root)),
        Some((1, enc, sig))
    );
    // One row each, and no other. They are read in the order of the table's key, the ACCOUNT NUMBER, which
    // is not the order of the alphabet: by the tree's Python coder (programs/psinode/tests/name.py; alice
    // and bob are also in doc/consensus/vectors/account-names.json)
    //   alice 0x09178f0000000000 < carol 0x4af8ec0000000000 < bob 0x5c5dc00000000000
    assert_eq!(
        all_rows(&chain)
            .iter()
            .map(|row| row.account)
            .collect::<Vec<_>>(),
        vec![alice, carol, bob]
    );
    // The service's own account, and the producer, are held to the same rule: their `set` is about themselves.
    Wrapper::push_from(&chain, KEY_ROOTS)
        .set(0, SUITE, pair(5, KEY_ROOTS).0, pair(5, KEY_ROOTS).1)
        .get()?;
    assert_eq!(row(&chain, alice).unwrap().version, 1);
    assert_eq!(row(&chain, KEY_ROOTS).unwrap().version, 1);
    Ok(())
}

/// A P-256 public key (DER) nobody in these tests holds the private half of.
const SOMEBODYS_KEY: &str = "3059301306072a8648ce3d020106082a8648ce3d03010703420004287c0e2e1f33b248fe570bd0ab98e4a96a7b3bfaae89b03c8813b8895522c7e14781871bc510acaa38cee61a9ace652c94c5b6871ab677360aee955658b9d4bd";

#[psibase::test_case(packages("KeyRoots"))]
fn a_transaction_the_account_did_not_sign_sets_nothing(chain: psibase::Chain) -> Outcome {
    use services::{accounts, auth_sig};
    // The accounts above take any transaction (a test chain's `auth-any`). dave is an account as a person's
    // is: it signs with a key. A `set` sent in dave's name WITHOUT dave's signature never reaches the service.
    let [alice, _, _] = people(&chain)?;
    let dave = account!("dave");
    chain.new_account(dave)?;
    let key = || auth_sig::KeySpec::of(unhex(SOMEBODYS_KEY).into());
    auth_sig::Wrapper::push_from(&chain, dave)
        .setKeys(key(), key())
        .get()?;
    accounts::Wrapper::push_from(&chain, dave)
        .setAuthServ(auth_sig::SERVICE)
        .get()?;
    let refused = why(set(&chain, dave, 0, 1));
    assert!(
        !refused.is_empty(),
        "an unsigned transaction set dave's roots"
    );
    assert!(
        !refused.contains(NOT_AT_VERSION) && !refused.contains(NOT_A_ROOT),
        "the service was reached: {refused}"
    );
    println!("REFUSED unsigned: {refused}");
    assert_eq!(row(&chain, dave), None);
    // And nobody else's transaction is about dave: alice's `set` is alice's.
    set(&chain, alice, 0, 1)?;
    assert_eq!(row(&chain, dave), None);
    assert_eq!(
        all_rows(&chain)
            .iter()
            .map(|row| row.account)
            .collect::<Vec<_>>(),
        vec![alice]
    );
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn a_root_is_65_bytes_whose_key_is_a_point_of_the_curve(chain: psibase::Chain) -> Outcome {
    let [alice, _, _] = people(&chain)?;
    let (enc, sig) = pair(1, alice);
    let mut uncompressed = enc.clone();
    uncompressed[0] = 4;
    let mut zero = enc.clone();
    zero[0] = 0;
    // x = 5 is not the x of a point of secp256k1: the right length and first byte, and no key.
    let mut off_curve = vec![0u8; 65];
    off_curve[0] = 2;
    off_curve[32] = 5;
    // x = p (the field's size) is not a field element.
    let mut too_large = enc.clone();
    too_large[1..33].copy_from_slice(&[0xff; 32]);
    for bad in [
        Vec::new(),
        enc[..33].to_vec(),
        enc[..64].to_vec(),
        [enc.clone(), vec![0]].concat(),
        uncompressed,
        zero,
        off_curve,
        too_large,
        vec![0u8; 65],
    ] {
        for (e, s) in [(bad.clone(), sig.clone()), (enc.clone(), bad.clone())] {
            assert!(
                why(Wrapper::push_from(&chain, alice).set(0, SUITE, e, s).get())
                    .contains(NOT_A_ROOT),
                "{}",
                hex(&bad)
            );
        }
    }
    // An unknown suite; one key for both.
    for suite in [0, 2, 255] {
        assert!(why(Wrapper::push_from(&chain, alice)
            .set(0, suite, enc.clone(), sig.clone())
            .get())
        .contains(UNKNOWN_SUITE));
    }
    assert!(why(Wrapper::push_from(&chain, alice)
        .set(0, SUITE, enc.clone(), enc.clone())
        .get())
    .contains(SAME_ROOT));
    let mut same_key = enc.clone();
    same_key[33..].copy_from_slice(&sig[33..]);
    assert!(why(Wrapper::push_from(&chain, alice)
        .set(0, SUITE, enc.clone(), same_key)
        .get())
    .contains(SAME_ROOT));
    assert_eq!(row(&chain, alice), None);
    Wrapper::push_from(&chain, alice)
        .set(0, SUITE, enc.clone(), sig.clone())
        .get()?;
    // The pair the account has, again: refused, and no history is made of it.
    assert!(why(Wrapper::push_from(&chain, alice)
        .set(1, SUITE, enc, sig)
        .get())
    .contains(UNCHANGED));
    assert_eq!(
        (row(&chain, alice).unwrap().version, history(&chain).len()),
        (1, 0)
    );
    Ok(())
}

// ---------------------------------------------------------------- storage

/// A billing service that answers every call, as its bytes. Mirrored: the
/// stand-in `storesInItsEnd` of
/// packages/system/Transact/test/Transact-test.cpp, byte for byte (its text
/// is beside the bytes there): 212 bytes, sha256
/// ebf61d1176bedb1cc39698bdda36a55f51f5e13888f3730c5423005b0dfd4561.
const BILLING_STAND_IN: [u8; 212] = [
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x1d, 0x04, 0x60, 0x06, 0x7f, 0x7f, 0x7f,
    0x7f, 0x7f, 0x7f, 0x01, 0x7e, 0x60, 0x02, 0x7f, 0x7f, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x60,
    0x05, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0x00, 0x02, 0x1d, 0x02, 0x03, 0x65, 0x6e, 0x76, 0x05, 0x6b,
    0x76, 0x50, 0x75, 0x74, 0x00, 0x00, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x73, 0x65, 0x74, 0x52, 0x65,
    0x74, 0x76, 0x61, 0x6c, 0x00, 0x01, 0x03, 0x03, 0x02, 0x02, 0x03, 0x05, 0x03, 0x01, 0x00, 0x01,
    0x07, 0x23, 0x03, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x0d, 0x70, 0x73, 0x69,
    0x62, 0x61, 0x73, 0x65, 0x5f, 0x61, 0x6c, 0x6c, 0x6f, 0x63, 0x00, 0x02, 0x06, 0x63, 0x61, 0x6c,
    0x6c, 0x65, 0x64, 0x00, 0x03, 0x0a, 0x49, 0x02, 0x05, 0x00, 0x41, 0x80, 0x08, 0x0b, 0x41, 0x00,
    0x20, 0x02, 0x42, 0x80, 0x80, 0x80, 0x80, 0x80, 0xd8, 0xb1, 0xb6, 0x0a, 0x51, 0x04, 0x40, 0x41,
    0x00, 0x41, 0x10, 0x41, 0x06, 0x41, 0x80, 0x02, 0x41, 0xe4, 0x00, 0x41, 0x00, 0x10, 0x00, 0x1a,
    0x0b, 0x20, 0x02, 0x42, 0x80, 0x80, 0xf0, 0x9b, 0xe3, 0x84, 0xc6, 0xc4, 0x04, 0x51, 0x04, 0x40,
    0x41, 0x20, 0x41, 0x01, 0x10, 0x01, 0x05, 0x41, 0x84, 0x07, 0x41, 0x01, 0x10, 0x01, 0x0b, 0x0b,
    0x0b, 0x12, 0x02, 0x00, 0x41, 0x10, 0x0b, 0x06, 0x73, 0x74, 0x6f, 0x72, 0x65, 0x64, 0x00, 0x41,
    0x20, 0x0b, 0x01, 0x01,
];
// The bytes name two methods by their numbers.
const _: () = {
    assert!(psibase::method_raw!("endTransaction") == 751193765800050688);
    assert!(psibase::method_raw!("canPushTransaction") == 326819000312659968);
};

fn a_stand_in_bills(chain: &Chain) {
    use psibase::services::transact;
    let biller = account!("biller");
    chain.deploy_service(biller, &BILLING_STAND_IN).unwrap();
    chain
        .propose::<transact::Wrapper>(psibase::tester::PRODUCER_ACCOUNT, transact::SERVICE)
        .setBillingService(biller)
        .get()
        .unwrap();
    assert_eq!(
        transact::Wrapper::push(chain)
            .getBillingService()
            .get()
            .unwrap(),
        biller,
        "`transact` was told who bills"
    );
}

#[psibase::test_case(packages("KeyRoots"))]
fn what_a_set_stores(chain: psibase::Chain) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    // Only a service that bills is told what a transaction stored.
    a_stand_in_bills(&chain);
    let stored = |result: ChainEmptyResult| -> i64 {
        result.get().unwrap();
        let settled = result
            .trace
            .storage_settled()
            .expect("the transaction was settled")
            .user;
        settled.objectiveAdded as i64 - settled.objectiveRemoved as i64
    };
    let push = |account: AccountNumber, expect: u32, p: u8| {
        let (enc, sig) = pair(p, account);
        Wrapper::push_from(&chain, account).set(expect, SUITE, enc, sig)
    };
    // What the service's own rows are billed as: the node's curve over each row's key and value.
    let rows = || {
        chain
            .database_rows(DbId::Service)
            .into_iter()
            .filter(|(key, _)| key.starts_with(&KEY_ROOTS.value.to_be_bytes()))
            .collect::<Vec<_>>()
    };
    let billed = |rows: &[(Vec<u8>, usize)]| {
        rows.iter()
            .map(|(key, value)| psibase::storage_cost(key.len() as u64, *value as u64) as i64)
            .sum::<i64>()
    };
    let before = rows();

    let first = stored(push(alice, 0, 1));
    let after_first = rows();
    assert_eq!(
        after_first.len(),
        before.len() + 1,
        "the first set adds ONE row"
    );
    assert_eq!(
        first,
        billed(&after_first) - billed(&before),
        "and the account is billed exactly that row"
    );

    let change = stored(push(alice, 1, 2));
    let after_change = rows();
    assert_eq!(
        after_change.len(),
        after_first.len() + 1,
        "a change adds ONE row (the pair that was replaced)"
    );
    assert_eq!(change, billed(&after_change) - billed(&after_first));

    let again = stored(push(alice, 2, 3));
    assert_eq!(again, change, "every change costs the same");
    let other = stored(push(bob, 0, 4));
    assert_eq!(other, first, "every first set costs the same");
    println!("STORAGE first set: {first} billed bytes; a change: {change} billed bytes");
    assert!(
        first > 0 && change > 0 && first < 400 && change < 400,
        "first {first}, change {change}"
    );

    // A refused set stores nothing: the directory's rows are what they were.
    let rows_before = rows();
    assert!(why(push(bob, 3, 5).get()).contains(NOT_AT_VERSION));
    assert_eq!(rows(), rows_before);
    // Nor does "from none" over a pair that is there, which is not refused.
    assert_eq!(
        stored(push(bob, 0, 5)),
        0,
        "a set from none over a pair stores nothing"
    );
    assert_eq!(rows(), rows_before);
    Ok(())
}

// ---------------------------------------------------------------- queries

#[psibase::test_case(packages("KeyRoots"))]
fn any_signed_in_account_reads_the_directory_and_nobody_else(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol] = people(&chain)?;
    set(&chain, alice, 0, 1)?;
    let one = format!("query {{ roots(account: \"alice\") {{ {FIELDS} }} }}");
    let many = format!("query {{ rootsOf(accounts: [\"alice\"]) {{ {FIELDS} }} }}");
    let at = "query { rootAt(account: \"alice\", version: 1) { version } }".to_string();
    // The account itself, and ANY other signed-in account (one with roots, one without).
    for reader in [alice, bob, carol] {
        assert_eq!(answer(&chain, reader, &one)["roots"]["state"], "roots");
        assert_eq!(
            answer(&chain, reader, &many)["rootsOf"][0]["state"],
            "roots"
        );
        assert_eq!(answer(&chain, reader, &at)["rootAt"]["version"], 1);
    }
    // Nobody signed in: refused, with no data, whatever is asked.
    for query in [&one, &many, &at] {
        for reply in [
            ask_through(&chain, None, false, query),
            ask_through(&chain, None, true, query),
        ] {
            assert!(
                refusal(&reply).starts_with(
                    "permission denied: the key roots are read by a signed-in account"
                ),
                "{query}: {reply}"
            );
            let data = &reply["data"];
            assert!(
                data.is_null()
                    || data
                        .as_object()
                        .unwrap()
                        .values()
                        .all(|field| field.is_null()),
                "{reply}"
            );
        }
    }
    // Only the node says which app a request came through: what a client writes under that name is taken off and
    // changes nothing. (A request that did come through another app's page is nobody's; no test chain here has
    // such an app to ask through.)
    assert_eq!(
        ask_through(&chain, Some(alice), true, &one)["data"]["roots"]["state"],
        "roots"
    );
    // A session at another host than the directory's own is not one here.
    let login = chain.login(alice, KEY_ROOTS).unwrap();
    let handlers = psibase::schema_handlers();
    let elsewhere = psio::graphql::Client::plain_json().graphql::<String>(
        &one,
        &psio::graphql::Variables::new(),
        Some(&handlers),
        |post| door(&chain, "tokens.psibase.io", &login, false, post),
    );
    assert!(elsewhere.map_or(true, |answer| !answer.contains("\"state\":\"roots\"")));
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn no_roots_is_an_answer_of_its_own(chain: psibase::Chain) -> Outcome {
    let [alice, bob, carol] = people(&chain)?;
    let at = now(&chain);
    set(&chain, alice, 0, 1)?;
    let (enc, sig) = pair(1, alice);
    let data = answer(&chain, carol, &format!("query {{ rootsOf(accounts: [\"bob\", \"alice\", \"nobody\", \"alice\"]) {{ {FIELDS} }} }}"));
    let rows = data["rootsOf"].as_array().unwrap();
    // In the order asked, one for each name asked (a name twice is answered twice).
    assert_eq!(
        rows.iter()
            .map(|row| row["account"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["bob", "alice", "nobody", "alice"]
    );
    // bob exists and has published nothing: a state, with no roots object; not an error, not an empty key.
    assert_eq!(
        rows[0],
        serde_json::json!({ "account": "bob", "state": "no-roots", "roots": null })
    );
    assert_eq!(
        rows[2],
        serde_json::json!({ "account": "nobody", "state": "no-account", "roots": null })
    );
    let want = serde_json::json!({ "account": "alice", "state": "roots", "roots": { "account": "alice", "version": 1, "suite": 1, "encRoot": hex(&enc), "sigRoot": hex(&sig), "setAt": at, "replacedAt": 0 } });
    assert_eq!(rows[1], want);
    assert_eq!(rows[3], want);
    for (name, state) in [
        ("bob", "no-roots"),
        ("nobody", "no-account"),
        ("alice", "roots"),
    ] {
        let one = answer(
            &chain,
            carol,
            &format!("query {{ roots(account: \"{name}\") {{ {FIELDS} }} }}"),
        );
        assert_eq!(one["roots"]["state"], state);
        assert_eq!(one["roots"]["roots"].is_null(), state != "roots");
    }
    // Once bob publishes, the same question answers his roots.
    set(&chain, bob, 0, 2)?;
    assert_eq!(
        answer(
            &chain,
            carol,
            "query { roots(account: \"bob\") { state roots { version } } }"
        )["roots"],
        serde_json::json!({ "state": "roots", "roots": { "version": 1 } })
    );

    // At most 64 names a question.
    let names = |count: usize| {
        (0..count)
            .map(|_| "\"alice\"")
            .collect::<Vec<_>>()
            .join(", ")
    };
    assert_eq!(
        answer(
            &chain,
            carol,
            &format!("query {{ rootsOf(accounts: [{}]) {{ state }} }}", names(64))
        )["rootsOf"]
            .as_array()
            .unwrap()
            .len(),
        64
    );
    let over = ask_through(
        &chain,
        Some(carol),
        false,
        &format!("query {{ rootsOf(accounts: [{}]) {{ state }} }}", names(65)),
    );
    assert!(refusal(&over).contains("at most 64 accounts"), "{over}");
    Ok(())
}

#[psibase::test_case(packages("KeyRoots"))]
fn a_pair_that_was_replaced_can_still_be_read(chain: psibase::Chain) -> Outcome {
    let [alice, bob, _] = people(&chain)?;
    let first = now(&chain);
    set(&chain, alice, 0, 1)?;
    pass(&chain, 50);
    let second = now(&chain);
    set(&chain, alice, 1, 2)?;
    let at = |version: u32| {
        answer(&chain, bob, &format!("query {{ rootAt(account: \"alice\", version: {version}) {{ account version suite encRoot sigRoot setAt replacedAt }} }}"))["rootAt"].clone()
    };
    let (enc1, sig1) = pair(1, alice);
    let (enc2, sig2) = pair(2, alice);
    assert_eq!(
        at(1),
        serde_json::json!({ "account": "alice", "version": 1, "suite": 1, "encRoot": hex(&enc1), "sigRoot": hex(&sig1), "setAt": first, "replacedAt": second })
    );
    assert_eq!(
        at(2),
        serde_json::json!({ "account": "alice", "version": 2, "suite": 1, "encRoot": hex(&enc2), "sigRoot": hex(&sig2), "setAt": second, "replacedAt": 0 })
    );
    assert!(at(0).is_null() && at(3).is_null());
    assert!(answer(
        &chain,
        bob,
        "query { rootAt(account: \"bob\", version: 1) { version } }"
    )["rootAt"]
        .is_null());
    // The present answer is the new pair.
    assert_eq!(
        answer(
            &chain,
            bob,
            "query { roots(account: \"alice\") { roots { version encRoot } } }"
        )["roots"]["roots"],
        serde_json::json!({ "version": 2, "encRoot": hex(&enc2) })
    );
    Ok(())
}
