//! `set_code` of accounts' client plugin, the front of setcode: the code
//! and its stated size passed on as given, the action it builds, the
//! person's word before another app's plugin has it added, and a file the
//! person chose: checked on the device as the plain module it is, compressed
//! once into one Brotli stream, shown by that stream's hash (the chain's
//! hash of the code) and sent as exactly those bytes. No node and no broker:
//! a host is played here (tests/common). What is sent is read back with the
//! reader a node holds stored code to (`psibase::stored_module`).

mod common;

use accounts_client_plugin::{api, check_code, check_given, chosen_code, MAX_STREAM};
use common::*;
use psibase::services::setcode::action_structs::setCode;
use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::rt::testing as broker;

#[test]
fn a_program_is_a_core_module_within_the_size_and_the_refusals_are_plain_words() {
    assert_eq!(check_code(EMPTY_MODULE), Ok(()));
    assert_eq!(check_code(MODULE), Ok(()));
    assert_eq!(check_code(OTHER_MODULE), Ok(()));

    let empty = check_code(b"").unwrap_err();
    assert!(empty.contains("empty"), "{empty}");
    let text = check_code(b"#!/bin/sh\necho hello\n").unwrap_err();
    assert!(
        text.starts_with("This file is not a WebAssembly program"),
        "{text}"
    );
    // The header alone, cut short; and a section that says it is longer than the file.
    let short = check_code(b"\0asm\x01\0").unwrap_err();
    assert!(
        short.starts_with("This file is not a WebAssembly program"),
        "{short}"
    );
    let cut = check_code(&MODULE[..MODULE.len() - 2]).unwrap_err();
    assert!(
        cut.starts_with("This file is not a WebAssembly program"),
        "{cut}"
    );
    // A section whose contents do not parse: a type section that counts one type and has a byte that is no type.
    let bad = check_code(b"\0asm\x01\0\0\0\x01\x02\x01\x7f").unwrap_err();
    assert!(
        bad.starts_with("This file is not a WebAssembly program"),
        "{bad}"
    );
    // A component (the layer word after the version is 1).
    let component = check_code(b"\0asm\x0d\0\x01\0").unwrap_err();
    assert!(component.contains("component"), "{component}");

    // The size: exactly the most any chain takes is taken (a module with one custom section that fills it), one
    // byte more is not. The most is the NODE'S number, the same on every chain: the plugin is held to it here.
    let most = psibase::MAX_INFLATED_CODE as usize;
    assert_eq!(check_code(&filled(most)), Ok(()));
    assert_eq!(
        check_code(&filled(most + 1)),
        Err("The file is too large: no network takes a program of more than 15728640 bytes.".to_string())
    );
}

#[test]
fn the_code_and_the_size_stated_for_it_are_passed_on_as_they_were_given() {
    // Bytes that are no stream and no module, with a size that is not
    // theirs: the plugin reads neither, and the chain is the one to refuse.
    const GIVEN: &[u8] = b"not a program";
    let mut host = Host::start();
    host.view("set_code", set_code_as_given("alice", 7, GIVEN, None))
        .unwrap();
    assert_eq!(
        host.submitted,
        vec![the_action_as_given("alice", 7, GIVEN)]
    );
    let read: setCode = psio::from_pssz(&host.submitted[0][0].data).unwrap();
    assert_eq!((read.inflatedSize, read.code.to_vec()), (7, GIVEN.to_vec()));

    // Another app's plugin: what the person is shown is the hash of exactly
    // those bytes and the size as it was stated.
    let call = |host: &mut Host, size| {
        host.call_on(
            "appstore",
            "appstore",
            "set_code",
            set_code_as_given("alice", size, GIVEN, Some(7)),
        )
    };
    let id = needed(&call(&mut host, 7).unwrap_err());
    let rows = host.requests();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["size"], 7);
    assert_eq!(rows[0]["codeHash"], hash_hex(GIVEN).as_str());

    // The same bytes with another size stated are another request: an
    // approval of the first is not one of the second.
    host.answer(&id, true, false).unwrap();
    let other = needed(&call(&mut host, 8).unwrap_err());
    assert_ne!(other, id);
    assert!(host.allowed.is_empty(), "nothing was added on the other's approval");
    let rows = host.requests();
    assert_eq!(rows.len(), 1);
    assert_eq!((&rows[0]["id"], &rows[0]["size"]), (&other.as_str().into(), &8.into()));
    // Approved as stated: added exactly as given.
    host.answer(&other, true, false).unwrap();
    call(&mut host, 8).unwrap();
    assert_eq!(
        host.allowed,
        vec![(7, the_action_as_given("alice", 8, GIVEN), 1)]
    );
}

#[test]
fn what_another_app_hands_over_is_added_byte_for_byte_whatever_form_it_has() {
    // Four forms of one module, each with the module's length stated: the
    // plain module itself (no stream at all: the chain refuses it, and the
    // plugin does not mend it by compressing), a stream that holds it not
    // compressed, and the streams of both compressors.
    let size = MODULE.len() as u32;
    let handed = [
        MODULE.to_vec(),
        psibase::code_not_compressed(MODULE),
        psibase::compress_code_quick(MODULE),
        psibase::compress_code(MODULE),
    ];
    let mut host = Host::start();
    // The app is always trusted for alice, so that only what it hands over
    // stands between a call and the action.
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, true).unwrap();
    for code in &handed {
        host.call_on(
            "appstore",
            "appstore",
            "set_code",
            set_code_as_given("alice", size, code, Some(7)),
        )
        .unwrap();
    }
    assert_eq!(
        host.allowed,
        handed
            .iter()
            .map(|code| (7, the_action_as_given("alice", size, code), 2))
            .collect::<Vec<_>>()
    );
}

#[test]
fn code_of_no_bytes_or_above_what_any_chain_takes_is_refused_and_nothing_is_sent() {
    // `setCode` with no code REMOVES an account's program. This function
    // replaces one, and the person is asked about a replacement: nobody has
    // a program removed through it, whatever size is stated with it.
    const NO_CODE: &str = "refused: There is no program to send: the code is empty.";
    let mut host = Host::start();
    for size in [0u32, 7] {
        let refused = host
            .view("set_code", set_code_as_given("alice", size, b"", None))
            .unwrap_err();
        assert_eq!(refused, NO_CODE, "accounts' own view, size {size}");
        let refused = host
            .call_on(
                "appstore",
                "appstore",
                "set_code",
                set_code_as_given("alice", size, b"", Some(7)),
            )
            .unwrap_err();
        assert_eq!(refused, NO_CODE, "another app's plugin, size {size}");
    }
    // Code that is stated to inflate to nothing is no program either (the
    // byte 06 is a whole stream of no bytes).
    assert_eq!(
        host.view("set_code", set_code_as_given("alice", 0, b"\x06", None)),
        Err("refused: There is no program to send: the code is stated to inflate to no bytes.".to_string())
    );
    // Above what any chain takes: the size that is stated, and the code
    // itself. Each in its own words, through both doors.
    let over = api::MAX_CODE as u32 + 1;
    for (size, code, words) in [
        (
            over,
            b"\x06".to_vec(),
            "refused: The code is stated to inflate to 15728641 bytes: no network takes a program of more than 15728640 bytes.",
        ),
        (
            7,
            vec![0u8; MAX_STREAM + 1],
            "refused: The code is 15728595 bytes: no network stores code of more than 15728594 bytes.",
        ),
    ] {
        for tx in [None, Some(7)] {
            let (origin, from) = if tx.is_some() {
                ("appstore", "appstore")
            } else {
                ("accounts", VIEW)
            };
            assert_eq!(
                host.call_on(origin, from, "set_code", set_code_as_given("alice", size, &code, tx)),
                Err(words.to_string()),
                "{origin}"
            );
        }
    }
    // Nothing was sent, nothing was added to a transaction, nobody was asked.
    assert!(host.requests().is_empty());
    assert!(host.quiet());
    // The most that any chain takes is sent: the size stated, and the code.
    let most = set_code_as_given("alice", api::MAX_CODE as u32, &vec![0u8; MAX_STREAM], None);
    assert_eq!(
        (host.view("set_code", most).is_ok(), host.submitted.len()),
        (true, 1)
    );
}

// `check_given` itself: each refusal by code that only it refuses, in its
// own words, and beside each limit the most that is still taken.

#[test]
fn code_of_no_bytes_is_no_program_whatever_size_is_stated_with_it() {
    assert_eq!(
        check_given(7, b""),
        Err("There is no program to send: the code is empty.".to_string())
    );
}

#[test]
fn code_stated_to_inflate_to_no_bytes_is_no_program() {
    assert_eq!(
        check_given(0, b"\x06"),
        Err("There is no program to send: the code is stated to inflate to no bytes.".to_string())
    );
}

/// WHAT THE PLUGIN REFUSES FOR ITS SIZE IS WHAT NO CHAIN TAKES, by the
/// node's own numbers. The most a module may be is the node's limit, the
/// same on every chain (`psibase::MAX_INFLATED_CODE`:
/// doc/consensus/claims.md section 5, check 5).
#[test]
fn a_size_stated_above_what_any_chain_takes_is_refused_and_the_most_is_taken() {
    let most = psibase::MAX_INFLATED_CODE;
    assert_eq!(
        check_given(most + 1, b"\x06"),
        Err("The code is stated to inflate to 15728641 bytes: no network takes a program of more than 15728640 bytes.".to_string())
    );
    assert_eq!(check_given(most, b"\x06"), Ok(()));
}

/// THE MOST CODE MAY BE is what a code's row has room for. The row a node
/// stores is the code and the row's own bytes, which are counted here on a
/// row of no code (46); and no chain's `maxValueSize` is above 15 MiB
/// (check 1). A chain's own limits are rows of the chain, which no plugin
/// reads.
#[test]
fn code_longer_than_any_chain_stores_is_refused_and_the_longest_is_taken() {
    let own = psio::to_pssz(&psibase::CodeByHashRow::of_code(Vec::new(), 0, 0, 0)).len();
    let longest = (15 << 20) - own;
    assert_eq!(
        check_given(7, &vec![0u8; longest + 1]),
        Err("The code is 15728595 bytes: no network stores code of more than 15728594 bytes.".to_string())
    );
    assert_eq!(check_given(7, &vec![0u8; longest]), Ok(()));
}

/// THE FAULT THIS CATCHES (it was in the plugin): the size stated for code
/// held to 8 MiB, which is a chain's DEFAULT limit of a module and not the
/// most a chain can set. A chain that set more takes a larger module, and
/// the plugin refused it before the chain was asked.
#[test]
fn a_size_stated_above_a_chains_default_limit_is_a_chains_to_take_or_refuse() {
    assert_eq!(check_given((8 << 20) + 1, b"\x06"), Ok(()));
}

/// THE FAULT THIS CATCHES (it was in the plugin): the CODE held to the 8 MiB
/// that a module was held to. Code is not its module: a stream that holds a
/// module not compressed is longer than the module (here by 385 bytes), and
/// how long a code's row may be is a chain's own `maxValueSize`.
#[test]
fn code_longer_than_a_chains_default_limit_is_a_chains_to_take_or_refuse() {
    let module = filled(8 << 20);
    let code = psibase::code_not_compressed(&module);
    assert_eq!(
        (code.len(), check_given(module.len() as u32, &code)),
        ((8 << 20) + 385, Ok(()))
    );
}

#[test]
fn accounts_own_view_sends_one_transaction_with_setcodes_action_packed_as_the_service_packs_it() {
    let mut host = Host::start();
    let answer = host
        .view("set_code", set_code("alice", MODULE, None))
        .unwrap();
    assert_eq!(
        psio::from_pssz::<Option<String>>(&answer).unwrap(),
        Some("abcd".to_string()),
        "the transaction's id"
    );
    assert_eq!(host.submitted, vec![the_action("alice", MODULE)]);
    // The same bytes read back as the service's action: the account, the default VM, the stated size, the
    // code whole.
    let read: setCode = psio::from_pssz(&host.submitted[0][0].data).unwrap();
    assert_eq!(read.service.to_string(), "alice");
    assert_eq!((read.vmType, read.vmVersion), (0, 0));
    let (size, code) = upload(MODULE);
    assert_eq!((read.inflatedSize, read.code.to_vec()), (size, code));
    // Nobody is asked by the plugin, and no word is said: it is accounts' own transaction.
    assert!(host.allowed.is_empty() && host.presented.is_empty());
    assert_eq!(host.store.len("Asked"), 0);
}

#[test]
fn only_the_signed_in_account_has_its_own_program_replaced() {
    let mut host = Host::start();
    for (origin, from, tx) in [("accounts", VIEW, None), ("appstore", "appstore", Some(7))] {
        let refused = host
            .call_on(origin, from, "set_code", set_code("bob", MODULE, tx))
            .unwrap_err();
        assert_eq!(
            refused,
            "refused: You are signed in as alice. Only bob can replace its own program: sign in as bob first."
        );
        let refused = host
            .call_on(origin, from, "set_code", set_code("Not A Name", MODULE, tx))
            .unwrap_err();
        assert!(refused.contains("is not an account's name"), "{refused}");
    }
    // Not even where the app is always trusted for alice.
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, true).unwrap();
    host.presented.clear();
    assert!(host.app_sets("appstore", "bob", MODULE).is_err());
    assert!(host.quiet());
}

#[test]
fn an_app_that_is_not_trusted_is_asked_about_and_nothing_is_added() {
    let mut host = Host::start();
    let asked = host.app_sets("appstore", "alice", MODULE).unwrap_err();
    let id = needed(&asked);
    assert!(
        asked
            .ends_with(": Accounts needs your OK: Allow appstore to replace the program of alice?"),
        "{asked}"
    );
    assert!(host.allowed.is_empty() && host.submitted.is_empty());
    assert_eq!(host.presented, vec![("request".to_string(), id.clone())]);
    // What accounts' view shows of it.
    let rows = host.requests();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], id.as_str());
    assert_eq!(
        (rows[0]["app"].as_str(), rows[0]["account"].as_str()),
        (Some("appstore"), Some("alice"))
    );
    assert_eq!(
        rows[0]["question"],
        "Allow appstore to replace the program of alice?"
    );
    assert_eq!(rows[0]["always"], "Always trust appstore for this");
    // The size as it was stated, and the hash of the code as it was handed over (the chain's id of it).
    let (size, code) = upload(MODULE);
    assert_eq!(rows[0]["size"], size);
    assert_eq!(rows[0]["codeHash"], hash_hex(&code).as_str());
    // Asking again is the same request, and still nothing is added.
    assert_eq!(
        needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err()),
        id
    );
    assert_eq!(host.requests().len(), 1);
    assert!(host.allowed.is_empty());
}

#[test]
fn an_approval_is_used_once_for_exactly_the_program_that_was_asked_about() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, false).unwrap();
    assert_eq!(host.dismissed, vec![id.clone()]);
    assert!(host.allowed.is_empty(), "the answer adds nothing by itself");
    // Decided is decided: it is not listed as waiting, and no second answer makes a once into an always.
    assert!(host.requests().is_empty());
    assert!(host.answer(&id, true, true).is_err());
    assert_eq!(host.trusted(), vec![]);

    // The call, delivered once more: added to the app's transaction, with the word `once`.
    let answer = host.app_sets("appstore", "alice", MODULE).unwrap();
    assert_eq!(psio::from_pssz::<Option<String>>(&answer).unwrap(), None);
    assert_eq!(host.allowed, vec![(7, the_action("alice", MODULE), 1)]);
    assert!(
        host.submitted.is_empty(),
        "the opener submits, not accounts"
    );

    // Used up: the same again is asked about again, under a new id.
    host.allowed.clear();
    let again = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    assert_ne!(again, id);
    assert!(host.allowed.is_empty());
}

#[test]
fn an_approval_covers_no_other_program_no_other_app_and_runs_out() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, false).unwrap();
    // Another app: asked about on its own.
    let other = needed(&host.app_sets("shop", "alice", MODULE).unwrap_err());
    assert_ne!(other, id);
    assert!(host.allowed.is_empty());
    // Other bytes from the approved app: not added; the approval is gone with the request it was for.
    let newer = needed(
        &host
            .app_sets("appstore", "alice", OTHER_MODULE)
            .unwrap_err(),
    );
    assert_ne!(newer, id);
    assert!(host.allowed.is_empty());
    assert!(host.app_sets("appstore", "alice", MODULE).is_err());
    assert!(host.allowed.is_empty());

    // An approval nobody used within the time is not used after it.
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, false).unwrap();
    broker::advance(api::REQUEST_KEPT_S * 1000 + 1000);
    let late = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    assert_ne!(late, id);
    assert!(host.allowed.is_empty());
    // And a request nobody decided within the time cannot be decided after it.
    broker::advance(api::REQUEST_KEPT_S * 1000 + 1000);
    assert!(host.requests().is_empty());
    assert!(host.answer(&late, true, true).is_err());
    assert_eq!(host.trusted(), vec![]);
}

#[test]
fn a_refusal_is_heard_once_and_adds_nothing() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, false, true).unwrap();
    assert_eq!(host.trusted(), vec![]);
    let refused = host.app_sets("appstore", "alice", MODULE).unwrap_err();
    assert_eq!(
        refused,
        "declined: You did not allow appstore to replace the program of alice."
    );
    assert!(host.allowed.is_empty());
    // Heard: the next call is a new request.
    assert_ne!(
        needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err()),
        id
    );
    assert!(host.allowed.is_empty());
}

#[test]
fn an_app_that_is_always_trusted_for_the_account_is_not_asked_about() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, true).unwrap();
    assert_eq!(
        host.other,
        Vec::<String>::new(),
        "the trust is accounts' own row: no host is told of it"
    );
    assert_eq!(
        host.trusted(),
        vec![("alice".to_string(), "appstore".to_string())]
    );
    assert!(host.requests().is_empty());
    host.presented.clear();

    // Any program, any number of times: added with the word `standing`, nobody asked, nothing recorded.
    host.app_sets("appstore", "alice", MODULE).unwrap();
    host.app_sets("appstore", "alice", OTHER_MODULE).unwrap();
    assert_eq!(
        host.allowed,
        vec![
            (7, the_action("alice", MODULE), 2),
            (7, the_action("alice", OTHER_MODULE), 2)
        ]
    );
    assert!(host.presented.is_empty());
    assert_eq!(host.store.len("Asked"), 0);

    // The trust is of that app for that account: another app is asked about ...
    host.allowed.clear();
    needed(&host.app_sets("shop", "alice", MODULE).unwrap_err());
    assert!(host.allowed.is_empty());
    // ... and so is the same app for another account (the same device's tables, another account signed in).
    host.sign_in("bob");
    needed(&host.app_sets("appstore", "bob", MODULE).unwrap_err());
    assert!(host.allowed.is_empty());
}

#[test]
fn a_trust_taken_back_is_gone_and_the_app_is_asked_about_again() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, true).unwrap();
    host.view(
        "distrust",
        psio::to_pssz(&("alice".to_string(), "appstore".to_string())),
    )
    .unwrap();
    assert_eq!(host.other, Vec::<String>::new(), "no host is told");
    assert_eq!(host.trusted(), vec![]);
    needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    assert!(host.allowed.is_empty());
}

#[test]
fn nobody_but_accounts_own_view_decides_and_nobody_but_an_apps_own_plugin_on_its_own_page_asks() {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.presented.clear();
    // The decision: not the asking app's plugin, not its view, not accounts' view on a request another app started.
    let body = || psio::to_pssz(&(id.clone(), true, true));
    for (origin, from) in [
        ("appstore", "appstore"),
        ("appstore", "appstore/view"),
        ("appstore", VIEW),
        ("accounts", "appstore"),
    ] {
        let refused = host
            .call_on(origin, from, "answer_request", body())
            .unwrap_err();
        assert!(refused.contains("own view"), "{origin} {from}: {refused}");
        // Nor does any of them watch the person's decisions, or take a trust back.
        for (method, body) in [
            (
                "live",
                psio::to_pssz(&(Prepared::new(REQUESTS).request("{}"),)),
            ),
            (
                "distrust",
                psio::to_pssz(&("alice".to_string(), "appstore".to_string())),
            ),
        ] {
            let refused = host.call_on(origin, from, method, body).unwrap_err();
            assert!(
                refused.contains("own view"),
                "{method} {origin} {from}: {refused}"
            );
        }
    }
    assert_eq!(host.requests().len(), 1, "still waiting");
    assert_eq!(host.trusted(), vec![]);

    // Who has a program set. Trust appstore first, so that only WHO ASKS stands between a call and the action.
    host.answer(&id, true, true).unwrap();
    let who = "refused: An account's program is replaced from the Accounts app, or by an app's own plugin while you are on that app's page.";
    for (origin, from, tx) in [
        // another app's view, with or without a transaction's number
        ("appstore", "appstore/view", Some(7)),
        ("appstore", "appstore/view", None),
        // the trusted app's plugin, on a page of another app; another app's plugin on the trusted app's page
        ("shop", "appstore", Some(7)),
        ("accounts", "appstore", Some(7)),
        // accounts' own plugin or view on a request another app's view started
        ("appstore", "accounts", Some(7)),
        ("accounts", "accounts", Some(7)),
        ("appstore", VIEW, None),
        // the host
        ("appstore", HOST, Some(7)),
    ] {
        assert_eq!(
            host.call_on(origin, from, "set_code", set_code("alice", MODULE, tx))
                .unwrap_err(),
            who,
            "{origin} {from}"
        );
    }
    // The trusted app's own plugin without a transaction of its own; accounts' own view with one.
    let refused = host
        .call_on(
            "appstore",
            "appstore",
            "set_code",
            set_code("alice", MODULE, None),
        )
        .unwrap_err();
    assert!(refused.starts_with("refused: Another app has"), "{refused}");
    let refused = host
        .view("set_code", set_code("alice", MODULE, Some(7)))
        .unwrap_err();
    assert!(
        refused.starts_with("refused: The Accounts app sends its own"),
        "{refused}"
    );
    assert!(host.quiet());
}

#[test]
fn a_chosen_file_is_read_and_checked_on_the_device_and_nothing_is_sent() {
    let mut host = Host::start();
    // Nothing chosen: nothing to show.
    assert_eq!(host.choose(), None);
    assert_eq!(
        host.choosers,
        vec![PickOptions {
            title: api::CHOOSE_TITLE.to_string(),
            multiple: false,
            files: true,
            folders: false,
        }]
    );

    // A program: its name, the bytes that were read, and nothing wrong. (Its hash: the tests below.)
    host.has_file(5, "service.wasm", MODULE);
    let chosen = host.choose().unwrap();
    assert_eq!(
        (chosen.handle, chosen.name.as_str(), chosen.size, chosen.problem.as_str()),
        (5, "service.wasm", MODULE.len() as u64, "")
    );

    // A file that is no program: the words of the check, and no hash, for there is no code.
    host.has_file(6, "notes.txt", b"#!/bin/sh\necho hello\n");
    let text = host.choose().unwrap();
    assert_eq!(
        text.problem,
        check_code(b"#!/bin/sh\necho hello\n").unwrap_err()
    );
    assert_eq!(
        (text.handle, text.name.as_str(), text.code_hash.as_str()),
        (6, "notes.txt", "")
    );
    host.has_file(7, "empty.wasm", b"");
    assert_eq!(host.choose().unwrap().problem, check_code(b"").unwrap_err());

    // Choosing sends nothing, asks nobody and writes nothing down.
    assert!(host.submitted.is_empty() && host.allowed.is_empty() && host.presented.is_empty());
    assert!(host.requests().is_empty());

    // Only accounts' own view has the person choose.
    host.pick = Some(5);
    let refused = host
        .call_on("shop", "shop", "choose_program", psio::to_pssz(&()))
        .unwrap_err();
    assert!(refused.contains("own view"), "{refused}");
    assert_eq!(host.choosers.len(), 4);
}

/// THE SIZE SHOWN IS COUNTED, NOT HEARD. The host says a size with every
/// file it lets a person choose; what the plugin shows, and what it takes
/// the file to be, is of the bytes it was handed.
///
/// THE FAULTS THIS CATCHES (they were in the plugin): the host's number
/// shown as the file's size; and a file the host said was larger than a
/// program refused without one byte of it read.
#[test]
fn the_size_shown_of_a_chosen_file_is_of_the_bytes_read_whatever_the_host_says_its_size_is() {
    let mut host = Host::start();
    for said in [3, api::MAX_CODE as u64 + 1, u64::MAX] {
        host.has_file(5, "service.wasm", MODULE);
        host.said_size = Some(said);
        let chosen = host.choose().unwrap();
        assert_eq!(chosen.size, MODULE.len() as u64, "the host said {said}");
        assert_eq!(chosen.problem, "", "the host said {said}");
    }
}

/// A FILE LONGER THAN ANY MODULE MAY BE is read as far as one byte past the
/// most, which tells, and no further: the size shown is that many bytes,
/// and there is no code and so no hash.
#[test]
fn a_file_longer_than_any_program_is_read_one_byte_past_the_most_and_has_no_code() {
    let mut host = Host::start();
    host.has_file(8, "huge.wasm", &filled(api::MAX_CODE + 5));
    let huge = host.choose().unwrap();
    assert_eq!(
        (huge.problem.as_str(), huge.code_hash.as_str()),
        (
            "The file is too large: no network takes a program of more than 15728640 bytes.",
            ""
        )
    );
    assert_eq!(huge.size, api::MAX_CODE as u64 + 1);
}

#[test]
fn a_file_longer_than_one_read_is_read_whole_in_the_hosts_pieces() {
    let mut host = Host::start();
    // A module with one custom section that fills it, longer than one read.
    let total = MAX_READ as usize + 1000;
    let mut module = filled(total);
    // (A byte past the first read that tells the pieces apart.)
    module[total - 1] = 9;

    host.has_file(5, "large.wasm", &module);
    let chosen = host.choose().unwrap();
    assert_eq!(chosen.problem, "");
    assert_eq!(chosen.size, total as u64);
    assert_eq!(host.reads[..2], [(5, 0), (5, MAX_READ as u64)]);

    assert_eq!(
        host.replace("alice", 5, &chosen.code_hash),
        Ok("abcd".to_string())
    );
    assert_eq!(as_a_node_reads(&sent(&host)).as_deref(), Ok(&module[..]));
}

// ------------------------------------------- a file the person chose, confirmed
//
// The plugin KEEPS the code of the file chosen last, from `choose_program` to
// `replace_program`: the file is read once and compressed once, the person
// is shown the hash of that code, and exactly those bytes are sent.

const NOT_CHOSEN: &str = "refused: That file is not chosen any more. Choose it again.";

/// Alice chose the file `file`, which the host has under the number 5: the
/// host, and what she is shown.
fn chose(file: &[u8]) -> (Host, api::Chosen) {
    let mut host = Host::start();
    host.has_file(5, "service.wasm", file);
    let chosen = host.choose().unwrap();
    (host, chosen)
}

/// The same, confirmed as it was shown: what was sent.
fn sent_of(file: &[u8]) -> setCode {
    let (mut host, chosen) = chose(file);
    host.replace("alice", chosen.handle, &chosen.code_hash)
        .unwrap();
    sent(&host)
}

#[test]
fn only_the_signed_in_account_confirms_a_file_and_only_in_accounts_own_view() {
    let (mut host, chosen) = chose(MODULE);
    let other = host.replace("bob", 5, &chosen.code_hash).unwrap_err();
    assert!(other.contains("You are signed in as alice"), "{other}");
    let foreign = host
        .call_on(
            "shop",
            "shop",
            "replace_program",
            psio::to_pssz(&("alice".to_string(), 5u64, chosen.code_hash.clone())),
        )
        .unwrap_err();
    assert!(foreign.contains("own view"), "{foreign}");
    assert!(host.submitted.is_empty());
}

/// (The other hash here is the hash of the FILE, which is not the hash of
/// its code.)
#[test]
fn another_hash_than_the_one_shown_sends_nothing() {
    let (mut host, _) = chose(MODULE);
    assert_eq!(
        host.replace("alice", 5, &hash_hex(MODULE)),
        Err("refused: That is not the code you were shown. Choose the file again.".to_string())
    );
}

#[test]
fn a_file_that_is_not_the_one_chosen_sends_nothing() {
    let (mut host, chosen) = chose(MODULE);
    assert_eq!(
        host.replace("alice", 99, &chosen.code_hash),
        Err(NOT_CHOSEN.to_string())
    );
}

/// A FILE THAT IS NO PROGRAM HAS NO CODE. Confirmed all the same (a view's
/// fault), it is refused in the words it was shown with. What would go out
/// otherwise is `setCode` with no code: the REMOVAL of the account's
/// program.
#[test]
fn a_file_that_is_no_program_is_not_sent_though_the_view_confirms_it() {
    let (mut host, text) = chose(b"hello");
    assert_eq!(
        host.replace("alice", 5, &text.code_hash),
        Err(format!("refused: {}", text.problem))
    );
}

/// THE FILE IS READ WHEN IT IS CHOSEN, AND NOT AGAIN TO BE SENT: what goes
/// out is the code that was hashed for the person, whatever became of the
/// file on the device since.
#[test]
fn a_confirmed_file_is_not_read_again() {
    let (mut host, chosen) = chose(MODULE);
    let reads = host.reads.len();
    host.replace("alice", 5, &chosen.code_hash).unwrap();
    assert_eq!(host.reads.len(), reads);
}

#[test]
fn a_file_that_was_sent_is_let_go_of() {
    let (mut host, chosen) = chose(MODULE);
    host.replace("alice", 5, &chosen.code_hash).unwrap();
    assert_eq!(
        host.replace("alice", 5, &chosen.code_hash),
        Err(NOT_CHOSEN.to_string())
    );
}

/// ONE HASH, ONE MEANING (doc/consensus/claims.md, section 5: `codeHash =
/// SHA-256( code )`, "the hash of the COMPRESSED bytes: how code is known
/// and stored"). The hash a person is shown of a file they chose is the
/// hash the chain will hold for what gets installed, so they can compare it
/// with the chain afterwards: the hash in the row a node stores for exactly
/// the code that was sent.
///
/// THE FAULT THIS CATCHES (it was in the plugin): the hash of the FILE
/// shown, under the name the chain's hash has in a request. No chain holds
/// that hash for anything.
#[test]
fn the_hash_shown_of_a_chosen_file_is_the_hash_the_chain_holds_for_the_code_that_is_sent() {
    let (mut host, chosen) = chose(MODULE);
    host.replace("alice", 5, &chosen.code_hash).unwrap();
    let sent = sent(&host);
    let row = psibase::CodeByHashRow::of_code(sent.code.to_vec(), sent.inflatedSize, 0, 0);
    assert_eq!(chosen.code_hash, hex(row.codeHash.as_ref()));
}

/// THE PLUGIN KEEPS ONE FILE, the one that is on the person's screen. The
/// chooser opened again lets go of it, also where nothing is chosen then.
#[test]
fn opening_the_chooser_again_lets_go_of_the_file_chosen_before() {
    let (mut host, chosen) = chose(MODULE);
    // (Nothing is chosen this time: the person closed the chooser.)
    assert_eq!(
        (host.choose(), host.replace("alice", 5, &chosen.code_hash)),
        (None, Err(NOT_CHOSEN.to_string()))
    );
}

#[test]
fn what_one_person_chose_is_not_the_next_persons_to_send() {
    let (mut host, hers) = chose(MODULE);
    host.sign_in("bob");
    assert_eq!(
        host.replace("bob", 5, &hers.code_hash),
        Err(NOT_CHOSEN.to_string())
    );
}

/// A TRANSACTION THAT FAILED LEAVES THE CHOICE AS IT WAS: the person
/// confirms again and the same code goes out, with nothing chosen again.
#[test]
fn a_file_whose_transaction_failed_is_still_the_chosen_one() {
    let (mut host, chosen) = chose(MODULE);
    host.refuse_submit = Some("chain: the account has no fuel".to_string());
    host.replace("alice", 5, &chosen.code_hash).unwrap_err();
    host.refuse_submit = None;
    assert_eq!(
        host.replace("alice", 5, &chosen.code_hash),
        Ok("abcd".to_string())
    );
}

// ------------------------------------------------- what a chosen file goes out as

/// A module a compressor shortens, and not to the same bytes whichever
/// compressor: 20,000 bytes, nearly all of them one custom section whose
/// bytes come round again every 251.
fn patterned() -> Vec<u8> {
    let mut module = filled(20_000);
    for (at, byte) in module[15..].iter_mut().enumerate() {
        *byte = (at * at % 251) as u8;
    }
    module
}

/// The size stated is the module's own length, the file's: not the length of
/// what is sent.
#[test]
fn the_size_stated_with_the_code_of_a_chosen_file_is_the_files_own_length() {
    assert_eq!(sent_of(&patterned()).inflatedSize, 20_000);
}

#[test]
fn a_chosen_file_goes_out_compressed() {
    let code = sent_of(&patterned()).code.len();
    assert!(code < 20_000 / 10, "{code} bytes of code for a module of 20000 bytes");
}

/// THE STREAM IS THE ONE THE TOOL THAT INSTALLS A PACKAGE MAKES of the same
/// module (`psibase::compress_code`): one code, under one hash, from both.
/// (That equality is the claim, so the compressor is named here.)
#[test]
fn the_code_of_a_chosen_file_is_the_stream_the_package_tool_makes_of_it() {
    let module = patterned();
    assert_eq!(
        sent_of(&module).code.to_vec(),
        psibase::compress_code(&module)
    );
}

/// WHAT IS SENT IS CODE AS A NODE TAKES IT. `psibase::stored_module` is the
/// rule a node holds a code's row to (doc/consensus/claims.md, section 5):
/// one complete Brotli stream, nothing after its end, no window beyond what
/// the rule allows, and it inflates to exactly the size stated. Here it
/// reads what the plugin sent and gives back the file, byte for byte. (A
/// test may inflate; the plugin never does.)
#[test]
fn what_a_chosen_file_goes_out_as_is_code_a_node_reads_back_as_exactly_the_file() {
    let files = [
        // The smallest module there is, and one with a section.
        EMPTY_MODULE.to_vec(),
        MODULE.to_vec(),
        // Longer than the 64 KiB one piece of a stream holds.
        filled(65_537),
        // Bytes no compressor shortens.
        noise(200_000),
    ];
    for module in &files {
        assert_eq!(
            as_a_node_reads(&sent_of(module)).as_deref(),
            Ok(&module[..]),
            "a file of {} bytes",
            module.len()
        );
    }
}

/// THE CODE OF A CHOSEN FILE IS HELD TO THE RULE FOR ALL CODE THAT IS SENT
/// (`check_given`). A stream of bytes that nothing shortens is a little
/// longer than its module: a module within the most can have code that is
/// longer than any chain stores. (The compressor is played: one that gives
/// a stream one byte too long.)
#[test]
fn the_code_of_a_chosen_file_is_held_to_the_rule_for_all_code_that_is_sent() {
    assert_eq!(
        chosen_code(MODULE, |_| vec![0u8; MAX_STREAM + 1]),
        Err("The code is 15728595 bytes: no network stores code of more than 15728594 bytes.".to_string())
    );
}

/// A FILE THAT IS NO PROGRAM IS NOT COMPRESSED AT ALL: it is refused as the
/// plain file it is, in the words `choose_program` shows, before the
/// compressor is given anything. (Once it were a stream, nothing in a
/// plugin could tell a program from any other bytes: it inflates nothing.)
#[test]
fn a_file_that_is_no_program_is_refused_before_anything_is_compressed() {
    let ran = std::cell::Cell::new(0);
    let counted = |module: &[u8]| {
        ran.set(ran.get() + 1);
        psibase::compress_code(module)
    };
    let files: [&[u8]; 4] = [
        b"",
        b"#!/bin/sh\necho hello\n",
        // A module cut short, and a component.
        &MODULE[..MODULE.len() - 2],
        b"\0asm\x0d\0\x01\0",
    ];
    for file in files {
        assert_eq!(
            chosen_code(file, &counted),
            Err(check_code(file).unwrap_err()),
            "{file:?}"
        );
    }
    assert_eq!(
        ran.get(),
        0,
        "the compressor was given a file that is refused"
    );
}

// ------------------------------ an account whose name does not fit its number
//
// gofractally/psibase#2718 item 9. An account is a NUMBER. A name that does
// not fit the number is hashed: the number's own text is `#` and 13
// characters, and is never the name. The host signs the plugin in with the
// NAME. A caller names the account whose program is replaced by a text: its
// name, or (a plugin that holds accounts as numbers, as the library's rule
// has it) the text of its number. Whether that is the signed-in account is
// therefore said by comparing numbers.

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

/// The text of an account's number: `#...` for a hashed one.
fn written(name: &str) -> String {
    psibase::AccountNumber::from_exact(name)
        .unwrap()
        .to_string()
}

/// THE FAULT THIS CATCHES (`may_replace`): the account a caller names
/// compared, as text, with the name signed in with. For an account whose
/// name is hashed, named by the text of its number, the two are different
/// texts of one account: its own program was refused ("You are signed in as
/// tkbznonku. Only #lahl5g6q6hxia can replace its own program: sign in as
/// #lahl5g6q6hxia first."). Also: a request or a trust recorded under one
/// text of the account and not found under the other.
#[test]
fn the_signed_in_account_has_its_own_program_replaced_whichever_text_names_it() {
    assert!(written(HASHED).starts_with('#') && written(OTHER_HASHED).starts_with('#'));
    assert_eq!(written(READABLE), READABLE);
    for user in [READABLE, HASHED] {
        let mut host = Host::default();
        host.sign_in(user);
        // Accounts' own view, by the name and by the number's text: one
        // transaction each, of the same action.
        for named in [user.to_string(), written(user)] {
            host.submitted.clear();
            host.view("set_code", set_code(&named, MODULE, None))
                .unwrap_or_else(|refusal| panic!("{user} named as {named}: {refusal}"));
            assert_eq!(host.submitted, vec![the_action(user, MODULE)]);
        }
        // Another app's plugin, naming the account by its number's text:
        // the person is asked about the account by the name signed in with.
        let asked = host
            .app_sets("appstore", &written(user), MODULE)
            .unwrap_err();
        let id = needed(&asked);
        assert!(
            asked.ends_with(&format!(
                ": Accounts needs your OK: Allow appstore to replace the program of {user}?"
            )),
            "{asked}"
        );
        // The same request, whichever text names the account.
        assert_eq!(
            needed(&host.app_sets("appstore", user, MODULE).unwrap_err()),
            id
        );
        assert_eq!(host.requests().len(), 1);
        // A trust given is of the ACCOUNT: it covers both texts of it.
        host.answer(&id, true, true).unwrap();
        assert_eq!(
            host.trusted(),
            vec![(user.to_string(), "appstore".to_string())]
        );
        host.app_sets("appstore", user, MODULE).unwrap();
        host.app_sets("appstore", &written(user), OTHER_MODULE)
            .unwrap();
        assert_eq!(
            host.allowed,
            vec![
                (7, the_action(user, MODULE), 2),
                (7, the_action(user, OTHER_MODULE), 2)
            ]
        );
        // Another account's program is not the user's to replace, hashed
        // or not, trusted app or not.
        for other in [
            OTHER_HASHED.to_string(),
            written(OTHER_HASHED),
            "bob".into(),
        ] {
            for (origin, from, tx) in [("accounts", VIEW, None), ("appstore", "appstore", Some(7))]
            {
                let refused = host
                    .call_on(origin, from, "set_code", set_code(&other, MODULE, tx))
                    .unwrap_err();
                assert_eq!(
                    refused,
                    format!("refused: You are signed in as {user}. Only {other} can replace its own program: sign in as {other} first.")
                );
            }
        }
    }
}
