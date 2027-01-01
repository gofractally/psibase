//! An account's record as auth-sig's own page is handed it
//! (`queries.account-status`), from the record as its one read gave it
//! (`types::Status`) and the node's list of checkers.
//!
//! A KEY'S CHECKER IS A HASH: the hash of the code that checks the key's
//! signatures, whole (doc/consensus/claims-build.md, H.2). A page is handed
//! those 32 bytes as they were read. Beside them, FOR SHOWING ONLY, it is
//! handed the account that holds that code now, where a checker account of
//! this chain does: the name is looked up by the hash in the node's list
//! and is never made from the hash, handed back or parsed.
//!
//! Nothing here asks anything: the two reads are `helpers::read_records`
//! and `helpers::current_checkers`.

use crate::bindings::exports::auth_sig::plugin::queries::{
    AccountStatus, KeyInfo, PendingChange, RecoveryRequest,
};
use crate::types;
use psibase::{AccountNumber, Checkers, Checksum256};

/// The account of `checkers` (the node's list, as the library read it)
/// that holds the code of the hash `checker` now: the first entry with
/// that hash, in the list's order (two accounts may hold the same code).
/// None: no entry has it, and the key is checked by code that no checker
/// account holds any more.
pub fn checker_account(checkers: &Checkers, checker: &Checksum256) -> Option<AccountNumber> {
    checkers
        .entries()
        .iter()
        .find(|entry| entry.code_hash == *checker)
        .map(|entry| entry.account)
}

pub fn key_info(key: types::StatusKey, checkers: &Checkers) -> KeyInfo {
    KeyInfo {
        checker_account: checker_account(checkers, &key.checker).map(|account| account.to_string()),
        checker: key.checker.to_vec(),
        key: key.key,
        seq: key.seq,
    }
}

pub fn account_status(s: types::Status, checkers: &Checkers) -> AccountStatus {
    AccountStatus {
        account: s.account,
        owner: key_info(s.owner, checkers),
        active: key_info(s.active, checkers),
        partner: s.partner.filter(|p| !p.is_empty()),
        pause_seconds: s.pauseSeconds,
        freeze_seconds: s.freezeSeconds,
        state: s.state.to_lowercase(),
        state_since: s.stateSince,
        state_until: s.stateUntil,
        pending: s.pending.map(|p| PendingChange {
            kind: p.kind,
            owner: p.owner.map(|key| key_info(key, checkers)),
            partner: p.partner.filter(|p| !p.is_empty()),
            pause_seconds: p.pauseSeconds,
            freeze_seconds: p.freezeSeconds,
            requested: p.requested,
        }),
        // AS IT WAS READ, OR NOT READ: none where the requests were not
        // asked (one account's record), the list where they were (an entry
        // of a partner's lists), empty or not and in its order. "Not read"
        // is never handed on as "there are none".
        recovery_requests: s.recoveryRequests.map(|requests| {
            requests
                .into_iter()
                .map(|r| RecoveryRequest {
                    id: r.id,
                    owner: key_info(r.owner, checkers),
                    active: key_info(r.active, checkers),
                    time: r.time,
                })
                .collect()
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Status, StatusKey, StatusPending, StatusRecovery};

    /// The hashes of the code `verify-k1` holds, and of the code
    /// `verify-r1` and `verify-br1` both hold, in the case of the vectors
    /// below.
    const K1_NOW: Checksum256 = Checksum256([
        0x93, 0xa4, 0x4b, 0xbb, 0x96, 0xc7, 0x51, 0x21, 0x8e, 0x4c, 0x00, 0xd4, 0x79, 0xe4, 0xc1,
        0x43, 0x58, 0x12, 0x2a, 0x38, 0x9a, 0xcc, 0xa1, 0x62, 0x05, 0xb1, 0xe4, 0xd0, 0xdc, 0x5f,
        0x94, 0x76,
    ]);
    const R1_NOW: Checksum256 = Checksum256([
        0x98, 0xa7, 0x9e, 0x4e, 0xef, 0x21, 0x5b, 0x72, 0x9d, 0x0f, 0x55, 0x43, 0xa5, 0xac, 0x04,
        0x39, 0x47, 0x66, 0xdd, 0x44, 0xf1, 0xea, 0xd4, 0x1a, 0xc1, 0x72, 0x84, 0x02, 0x18, 0xec,
        0x82, 0x11,
    ]);
    /// The hash of code a key was once stored with and no checker account
    /// holds any more.
    const HELD_BY_NOBODY: Checksum256 = Checksum256([
        0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d, 0x52, 0xe9, 0x06, 0xb4, 0x1c, 0x77, 0xd8,
        0x20, 0x93, 0x4a, 0x65, 0x0e, 0xf1, 0x38, 0xac, 0x5b, 0x07, 0xc2, 0x19, 0x6d, 0xe4, 0x80,
        0x3f, 0xb6,
    ]);

    fn name(text: &str) -> AccountNumber {
        AccountNumber::from_exact(text).unwrap()
    }

    /// The node's list of checkers: what a node answers
    /// `GET /common/checkers` in one case of the vectors that hold every
    /// reader of it, read by the library's reader. Here: `verify-k1` with
    /// one code, `verify-r1` and `verify-br1` with one and the same other
    /// code, `verify-384` with a third.
    fn checkers() -> Checkers {
        let vectors: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../doc/consensus/vectors/checkers.json"
        ))
        .unwrap();
        let case = vectors["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| {
                case["name"] == "two accounts holding the same hash (verify-r1 and verify-br1)"
            })
            .expect("the case of the vectors");
        let packed = case["packed"].as_str().unwrap();
        let bytes: Vec<u8> = (0..packed.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&packed[at..at + 2], 16).unwrap())
            .collect();
        Checkers::of_bytes(&bytes).unwrap()
    }

    fn key(pem: &str, checker: Checksum256, seq: u64) -> StatusKey {
        StatusKey {
            key: pem.to_string(),
            checker,
            seq,
        }
    }

    /// THE FAULT THIS CATCHES: a key's checker shown under a name that the
    /// node's list does not give for its hash. The name is that of the
    /// entry whose hash is the key's checker, WHOLE, and of nothing else:
    /// not of an entry that has only the first 8 bytes of it, not of the
    /// first entry, and none where no entry has the hash.
    #[test]
    fn a_keys_checker_is_named_by_the_account_that_holds_its_code_now() {
        let list = checkers();
        assert_eq!(list.entries().len(), 4);
        assert_eq!(checker_account(&list, &K1_NOW), Some(name("verify-k1")));
        // Two accounts hold the same code: the first of the list, which is
        // in the order of the table of verifiers.
        assert_eq!(checker_account(&list, &R1_NOW), Some(name("verify-r1")));
        assert_eq!(checker_account(&list, &HELD_BY_NOBODY), None);
        // A hash that begins as the one `verify-k1` holds and ends
        // otherwise is the hash of other code: no name.
        let mut begins_alike = K1_NOW;
        begins_alike[8..].fill(0x5c);
        assert_eq!(checker_account(&list, &begins_alike), None);
        // A chain with no checker of keys: nobody holds anything.
        assert_eq!(checker_account(&Checkers::default(), &K1_NOW), None);
    }

    /// THE FAULT THIS CATCHES: a page handed a key's checker as anything
    /// but the 32 bytes that were read, or a name that is not the list's
    /// for those 32 bytes. Every key of a record goes the same way: owner,
    /// active, the owner key of a pending change, the keys of a recovery
    /// request.
    #[test]
    fn every_key_of_a_record_is_handed_on_with_its_checkers_32_bytes_and_that_codes_holder() {
        let record = Status {
            account: "alice".to_string(),
            owner: key("OWNER", K1_NOW, 3),
            active: key("ACTIVE", HELD_BY_NOBODY, 7),
            partner: Some("bob".to_string()),
            pauseSeconds: 86400,
            freezeSeconds: 604800,
            state: "PAUSED".to_string(),
            stateSince: Some("2026-12-14T02:15:00Z".to_string()),
            stateUntil: None,
            pending: Some(StatusPending {
                kind: "ownerKeys".to_string(),
                owner: Some(key("NEXT OWNER", R1_NOW, 4)),
                partner: Some(String::new()),
                pauseSeconds: None,
                freezeSeconds: None,
                requested: "2026-12-14T02:15:00Z".to_string(),
            }),
            recoveryRequests: Some(vec![StatusRecovery {
                id: 9,
                owner: key("RECOVERY OWNER", HELD_BY_NOBODY, 1),
                active: key("RECOVERY ACTIVE", K1_NOW, 2),
                time: "2026-12-15T00:00:00Z".to_string(),
            }]),
        };
        let told = account_status(record, &checkers());

        let said = |key: &KeyInfo| {
            (
                key.key.clone(),
                key.checker.clone(),
                key.checker_account.clone(),
                key.seq,
            )
        };
        let k1 = Some("verify-k1".to_string());
        let r1 = Some("verify-r1".to_string());
        assert_eq!(
            said(&told.owner),
            ("OWNER".to_string(), K1_NOW.to_vec(), k1.clone(), 3)
        );
        // Code no checker account holds any more: the 32 bytes all the
        // same, and no name.
        assert_eq!(
            said(&told.active),
            ("ACTIVE".to_string(), HELD_BY_NOBODY.to_vec(), None, 7)
        );
        let pending = told.pending.unwrap();
        assert_eq!(
            said(pending.owner.as_ref().unwrap()),
            ("NEXT OWNER".to_string(), R1_NOW.to_vec(), r1, 4)
        );
        let requests = told.recovery_requests.expect("the requests were read");
        let recovery = &requests[0];
        assert_eq!(
            said(&recovery.owner),
            (
                "RECOVERY OWNER".to_string(),
                HELD_BY_NOBODY.to_vec(),
                None,
                1
            )
        );
        assert_eq!(
            said(&recovery.active),
            ("RECOVERY ACTIVE".to_string(), K1_NOW.to_vec(), k1, 2)
        );

        // The rest of the record is told as it was: the state in small
        // letters, no partner where the text is empty.
        assert_eq!(told.account, "alice");
        assert_eq!(told.partner.as_deref(), Some("bob"));
        assert_eq!(told.state, "paused");
        assert_eq!(pending.partner, None);
        assert_eq!((told.pause_seconds, told.freeze_seconds), (86400, 604800));
        assert_eq!(recovery.id, 9);
    }

    /// A record with nothing pending, and its recovery requests as given.
    fn frozen(requests: Option<Vec<StatusRecovery>>) -> Status {
        Status {
            account: "frank".to_string(),
            owner: key("OWNER", K1_NOW, 1),
            active: key("ACTIVE", K1_NOW, 2),
            partner: Some("pat".to_string()),
            pauseSeconds: 86400,
            freezeSeconds: 604800,
            state: "frozen".to_string(),
            stateSince: Some("2099-12-30T00:00:00Z".to_string()),
            stateUntil: None,
            pending: None,
            recoveryRequests: requests,
        }
    }

    fn asks(id: u32, time: &str) -> StatusRecovery {
        StatusRecovery {
            id,
            owner: key("NEW OWNER", R1_NOW, 6),
            active: key("NEW ACTIVE", R1_NOW, 7),
            time: time.to_string(),
        }
    }

    /// THE FAULT THIS CATCHES: a page told "no set of new keys waits" of an
    /// account whose requests were not read. The read of one account's
    /// record does not ask for them (`helpers::Asked::Account` hands on
    /// none), and none is what the page is handed: not an empty list.
    #[test]
    fn requests_that_were_not_read_are_handed_on_as_not_read() {
        let told = account_status(frozen(None), &checkers());
        assert!(
            told.recovery_requests.is_none(),
            "requests that were not read were handed on as {} read",
            told.recovery_requests.map_or(0, |requests| requests.len())
        );
    }

    /// THE FAULT THIS CATCHES: an entry of a partner's lists, whose
    /// requests were read and are none, handed on as if they had not been
    /// read: the page could not say "nothing waits" of an answer that says
    /// so.
    #[test]
    fn requests_that_were_read_and_are_none_are_handed_on_as_an_empty_list() {
        let told = account_status(frozen(Some(Vec::new())), &checkers());
        assert_eq!(
            told.recovery_requests.map(|requests| requests.len()),
            Some(0)
        );
    }

    /// THE FAULT THIS CATCHES: a request of a partner's entry lost, doubled
    /// or out of its order on the way to the page. The partner picks one by
    /// its id; ids need not be in a row (one that was turned down is gone).
    #[test]
    fn the_requests_of_a_partners_entry_are_handed_on_each_in_its_order() {
        let read = Some(vec![
            asks(1, "2099-12-30T01:00:00Z"),
            asks(3, "2099-12-30T03:00:00Z"),
        ]);
        let told = account_status(frozen(read), &checkers());
        let said: Option<Vec<(u32, String)>> = told.recovery_requests.map(|requests| {
            requests
                .into_iter()
                .map(|request| (request.id, request.time))
                .collect()
        });
        assert_eq!(
            said,
            Some(vec![
                (1, "2099-12-30T01:00:00Z".to_string()),
                (3, "2099-12-30T03:00:00Z".to_string()),
            ])
        );
    }
}
