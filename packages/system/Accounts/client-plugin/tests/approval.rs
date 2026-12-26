//! What becomes of a one-time approval when the action it was used for was
//! NOT ADDED to the app's transaction. The plugin uses an approval up before
//! it asks the host to add the action (the host signs on that word, unasked).
//! Where the host then says no, nothing was signed on it: the approval is
//! given back, and the person is not asked a second time for what they
//! already allowed.
//!
//! What becomes of the TRANSACTION after the action was added is not told to
//! this plugin (its opener hears it; a plugin that joined does not): an
//! approval whose action the chain refused stays used. No test here says
//! otherwise.

mod common;

use common::*;

/// Alice allowed appstore, this once, to replace her program with `MODULE`.
fn allowed_once() -> Host {
    let mut host = Host::start();
    let id = needed(&host.app_sets("appstore", "alice", MODULE).unwrap_err());
    host.answer(&id, true, false).unwrap();
    host
}

/// THE FAULT THIS CATCHES (it was in the plugin): the approval erased before
/// the host was asked, and gone for good when the host said no. The person
/// had allowed it, nothing was added or signed, and the same call was asked
/// about again.
#[test]
fn an_approval_whose_action_the_host_refused_to_add_is_given_back() {
    let mut host = allowed_once();
    host.refuse_add = Some("refused: that transaction is closed".to_string());
    host.app_sets("appstore", "alice", MODULE).unwrap_err();
    host.refuse_add = None;
    // The same call again: added on the approval the person gave.
    let again = host.app_sets("appstore", "alice", MODULE);
    assert!(again.is_ok(), "the person is asked again: {again:?}");
}

/// NOT WHERE NOBODY KNOWS: no answer came from the host in time, so the
/// action may be in the transaction, signed on the approval. The approval
/// stays used, and the same call is asked about again.
#[test]
fn an_approval_is_not_given_back_where_the_host_gave_no_answer() {
    let mut host = allowed_once();
    host.refuse_add = Some("timed out".to_string());
    host.app_sets("appstore", "alice", MODULE).unwrap_err();
    host.refuse_add = None;
    let again = host.app_sets("appstore", "alice", MODULE);
    assert!(
        again.is_err(),
        "added a second time on an approval that may have been used"
    );
}
