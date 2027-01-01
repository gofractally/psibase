//! A SHARED ACCOUNT PUBLISHES ITS PAGES BY ONE PROPOSAL
//! (gofractally/psibase#3374).
//!
//! An account's pages are the folder its code entry names, and the entry
//! is written by the account's OWN `setcode.setEntry`. A shared account
//! has no key: it acts by a proposal its members approve. So its pages
//! are put up as a tool puts up anybody's, with THE SWITCH as the
//! proposal: a member uploads what the pages are made of, and holds it;
//! the proposal carries the three actions of the switch as the shared
//! account (the path, the account's code entry, the file store's follow:
//! `psibase::SitePlan::switch_actions`); and the member lets go of what
//! she uploaded once the proposal is sent.

use super::*;
use psibase::services::{ipfs, setcode};
use std::collections::HashSet;

const PAGE: &str = "<p>the board's page</p>";

/// What `board.<network>/` answers: the status, the body, and the folder
/// the reply says it is of.
fn front_page(chain: &Chain) -> (u16, String, String) {
    let reply = chain
        .http(&HttpRequest {
            host: format!("{BOARD}.psibase.io"),
            method: "GET".into(),
            target: "/".into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: Vec::new(),
        })
        .unwrap();
    let version = reply
        .headers
        .iter()
        .find(|header| header.matches("Psibase-Site-Version"))
        .map(|header| header.value.to_string_lossy().to_string())
        .unwrap_or_default();
    (
        reply.status,
        String::from_utf8_lossy(&reply.body).into_owned(),
        version,
    )
}

/// The folder the board's code entry of its pages names: read from the
/// node's row of the account's code entries, through the one check of its
/// form.
fn site_entry(chain: &Chain) -> Option<[u8; 32]> {
    let key = psio::to_key(&code_entries_key(BOARD));
    let row = chain.kv_get_bytes(DbId::Native, &key)?;
    CodeEntriesRow::canonical(&key, &row)
        .expect("a row of code entries is in its form")
        .entry(SITE_KIND)
        .copied()
        .map(Into::into)
}

fn sent_as(actions: &[Action]) -> Vec<(AccountNumber, AccountNumber, MethodNumber)> {
    actions
        .iter()
        .map(|action| (action.sender, action.service, action.method))
        .collect()
}

// FAULT: the account's own `setEntry` is refused when it is a proposal
// that sends it (so that an account with no key can never publish); or
// the entry is written before the approvals are there.
// NOT HELD HERE: that what is published does not hang on an uploader's
// hold. Here the board's own files name the folder too, so her letting go
// could not take the pages down whatever the file store did with what is
// published. The file store's own test holds it, where nothing else names
// the folder: Ipfs/service/src/tests/published.rs, the test
// the_published_folder_stays_whole_whatever_the_accounts_files_become_and_is_released_when_let_go
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_shared_account_publishes_its_pages_by_one_proposal_from_what_a_member_uploaded(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    board_of_three(&chain);
    let plan = SitePlan::new(
        BOARD,
        vec![("/index.html".to_string(), PAGE.as_bytes().to_vec())],
    )
    .unwrap();
    let id = plan.id.to_string();
    let method = |name: &str| MethodNumber::from(name);

    // ALICE, A MEMBER, UPLOADS what the pages are made of, as herself: she
    // holds it, and nothing of the board's changes.
    let nothing = HashSet::new();
    let mut uploaded = plan.chunk_actions(ALICE, &nothing);
    uploaded.extend(plan.structure_actions(ALICE, &nothing));
    assert!(!uploaded.is_empty());
    for action in uploaded {
        assert_eq!(action.sender, ALICE);
        ok(push(&chain, vec![action], &[]));
    }
    chain.finish_block();
    assert_eq!(site_entry(&chain), None);
    let before = front_page(&chain);
    assert_eq!((before.0, before.2.as_str()), (404, ""), "{}", before.1);

    // THE SWITCH, as a tool makes it for an uploader who is not the
    // account: the board's three actions are the proposal, hers is for
    // afterwards.
    let (boards, hers): (Vec<Action>, Vec<Action>) = plan
        .switch_actions(ALICE)
        .into_iter()
        .partition(|action| action.sender == BOARD);
    assert_eq!(
        sent_as(&boards),
        [
            (BOARD, ipfs::SERVICE, method("setPath")),
            (BOARD, setcode::SERVICE, method("setEntry")),
            (BOARD, ipfs::SERVICE, method("followEntry")),
        ]
    );
    assert_eq!(sent_as(&hers), [(ALICE, ipfs::SERVICE, method("unhold"))]);

    // The board has no key: the three sent as its own transaction are
    // refused, and nothing is written.
    refused(push(&chain, boards.clone(), &[]), &no_authority(BOARD));
    assert_eq!(site_entry(&chain), None);

    // PROPOSED by alice and APPROVED by bob (2 of 3). Until it is sent
    // nothing is published.
    let proposal = propose(&chain, ALICE, BOARD, boards);
    assert!(Wrapper::push_from(&chain, BOB).approve(proposal).get()?);
    chain.finish_block();
    assert_eq!(site_entry(&chain), None);
    assert_eq!(front_page(&chain).0, 404);

    // THE SEND: one transaction, in which the three run as the board.
    let sent = send(&chain, BOARD, proposal);
    for (service, name) in [
        (ipfs::SERVICE, "setPath"),
        (setcode::SERVICE, "setEntry"),
        (ipfs::SERVICE, "followEntry"),
    ] {
        assert_eq!(called(&sent, service, name), [BOARD], "{name}");
    }
    ok(sent);
    chain.finish_block();
    // The entry, read as a content id, is the id of the folder alice
    // uploaded, and the board's address serves that folder.
    assert_eq!(site_entry(&chain), Some(plan.id.digest));
    assert_eq!(front_page(&chain), (200, PAGE.to_string(), id.clone()));

    // ALICE LETS GO of what she uploaded, by the action the tool made for
    // afterwards: it goes through, and the board's own files name the
    // folder, so its pages are as they were.
    for action in hers {
        ok(push(&chain, vec![action], &[]));
    }
    chain.finish_block();
    assert_eq!(front_page(&chain), (200, PAGE.to_string(), id));
    Ok(())
}
