//! THE PERSON'S SETTINGS FILE (issue 3051: the starred markets, kept with
//! the account and not with one browser), with the Files app's plugin
//! played (`common`: `Files`, as the real one answers another app's plugin).
//!
//! The settings rule (`Supervisor/DOCK-APPS.md`, "An app's settings") has
//! the PAGE keep them with the shared library's helper: the vault seals,
//! and the app's own plugin is the store, a pair `settings_read` /
//! `settings_write` of one file of the account's own files. That pair is
//! all the plugin has of it: it neither seals nor opens, and holds
//! nothing.
//!
//!   - what was written is what is read; where nothing was written,
//!     nothing is kept (none);
//!   - a read that failed or was refused is a failure: never "nothing
//!     kept", which a page would draw as no star;
//!   - a write is the one file `apps/ex/preferences`, of the account the
//!     person acts as;
//!   - an account that keeps no folder for the exchange: the write is
//!     refused with the kind `no-folder`, and Files is not asked to write
//!     (it would put its own question to the person);
//!   - only the exchange's own page is answered, and for nobody signed in
//!     nobody is asked.

mod common;
use common::*;
use std::collections::BTreeMap;

/// The one file, as the Files app's plugin makes its path of what it is asked.
const FILE: &str = "/apps/ex/preferences";

fn read(host: &mut Host) -> Result<Option<Vec<u8>>, String> {
    host.view("settings_read", psio::to_pssz(&()))
        .map(|answer| psio::from_pssz(&answer).unwrap())
}

fn write(host: &mut Host, bytes: &[u8]) -> Result<(), String> {
    host.view("settings_write", psio::to_pssz(&(bytes.to_vec(),)))
        .map(|_| ())
}

/// alice signed in, and she let the exchange keep files.
fn granted() -> Host {
    let mut host = Host::start();
    host.files.granted = true;
    host
}

#[test]
fn what_was_written_is_what_is_read_and_before_any_write_nothing_is_kept() {
    let mut host = granted();
    assert_eq!(read(&mut host), Ok(None));
    write(&mut host, b"sealed by the vault").unwrap();
    assert_eq!(read(&mut host), Ok(Some(b"sealed by the vault".to_vec())));
}

/// The store could not be reached; the file is there and Files does not hand it out. Neither is "there is none".
#[test]
fn a_read_that_failed_or_was_refused_is_a_failure_and_never_nothing_kept() {
    for words in [
        "host: the file store did not answer",
        "that file is larger than an app's folder hands out in one piece (1,048,576 bytes)",
    ] {
        let mut host = granted();
        host.files.fail.insert("app_read", words.to_string());
        assert_eq!(read(&mut host), Err(words.to_string()));
    }
}

#[test]
fn a_write_is_the_one_file_of_the_exchanges_own_folder() {
    let mut host = granted();
    write(&mut host, b"one star").unwrap();
    write(&mut host, b"two stars").unwrap();
    assert_eq!(
        host.files.kept,
        BTreeMap::from([(
            ("alice".to_string(), FILE.to_string()),
            b"two stars".to_vec()
        )])
    );
}

/// THE PERSON ACTS AS ANOTHER ACCOUNT (a shared account is an account: Home tells the plugin `login`, on the
/// module as it runs). The file is that account's; nothing read or written for the account before is said.
#[test]
fn the_file_is_the_one_of_the_account_acted_as() {
    let mut host = granted();
    write(&mut host, b"alice's stars").unwrap();
    host.becomes("bob");
    let as_bob = read(&mut host);
    write(&mut host, b"bob's stars").unwrap();
    host.becomes("alice");
    let as_alice_again = read(&mut host);
    assert_eq!(
        (as_bob, as_alice_again),
        (Ok(None), Ok(Some(b"alice's stars".to_vec())))
    );
}

/// (The network gives `ex` no folder by default: a person who never let it keep files has none.)
#[test]
fn an_account_with_no_folder_for_the_exchange_is_told_no_folder_and_files_is_not_asked_to_write() {
    let mut host = Host::start();
    let refusal = write(&mut host, b"sealed").unwrap_err();
    assert!(refusal.starts_with("no-folder: "), "{refusal}");
    assert_eq!(host.files.asked, vec!["app_usage"]);
}

#[test]
fn a_grant_that_could_not_be_asked_about_is_a_failure_and_not_no_folder() {
    let mut host = granted();
    let words = "host: the node did not answer";
    host.files.fail.insert("app_usage", words.to_string());
    assert_eq!(write(&mut host, b"sealed"), Err(words.to_string()));
}

#[test]
fn a_write_that_was_refused_is_said_so() {
    let mut host = granted();
    let words = "chain: the exchange's folder would be over its quota";
    host.files.fail.insert("app_write", words.to_string());
    assert_eq!(write(&mut host, b"sealed"), Err(words.to_string()));
}

/// Another app's page; another app's plugin, asked in the course of a call of the exchange's page.
#[test]
fn only_the_exchanges_own_page_is_answered() {
    let mut host = granted();
    write(&mut host, b"sealed").unwrap();
    for (origin, from) in [("other", "other/view"), ("ex", "other")] {
        assert_eq!(
            host.call_on(origin, from, "settings_read", psio::to_pssz(&())),
            Err(api::NOT_YOURS.to_string()),
            "{origin} {from}"
        );
        assert_eq!(
            host.call_on(
                origin,
                from,
                "settings_write",
                psio::to_pssz(&(b"theirs".to_vec(),))
            ),
            Err(api::NOT_YOURS.to_string()),
            "{origin} {from}"
        );
    }
}

#[test]
fn the_file_is_at_most_what_settings_are() {
    let mut host = granted();
    assert_eq!(write(&mut host, &vec![7u8; api::MAX_SETTINGS]), Ok(()));
    let refusal = write(&mut host, &vec![7u8; api::MAX_SETTINGS + 1]).unwrap_err();
    assert_eq!(refusal, "the exchange's settings are at most 32768 bytes");
}

#[test]
fn for_nobody_signed_in_files_is_asked_nothing() {
    let mut host = granted();
    host.becomes("");
    let _ = read(&mut host);
    assert_eq!(host.files.asked, Vec::<String>::new());
    let _ = write(&mut host, b"sealed");
    assert_eq!(host.files.asked, Vec::<String>::new());
}
