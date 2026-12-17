//! How long the Profiles plugin answers from what it last read: a profile
//! that is there for a minute; "the signed-in user has no profile" for two
//! seconds only (it is what a node a block behind the user's own first save
//! says, and what the user's form is filled from); another account's
//! missing profile for a minute as before. No node and no broker: a host is
//! played here, and it counts what it is asked to read.

mod common;

use common::Host;
use profiles_client_plugin::api::Profile;
use psibase_client_plugin::rt::testing as broker;

trait Reads {
    fn of(&mut self, account: &str) -> Option<Profile>;
    fn mine(&mut self) -> Profile;
}

impl Reads for Host {
    /// An account's profile, asked by Profiles' own view.
    fn of(&mut self, account: &str) -> Option<Profile> {
        psio::from_pssz(
            &self
                .view("profile", psio::to_pssz(&(account.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    }

    /// The signed-in user's.
    fn mine(&mut self) -> Profile {
        self.of("alice").unwrap_or_default()
    }
}

#[test]
fn that_the_user_has_no_profile_is_held_for_two_seconds_and_then_asked_again() {
    let mut host = Host::start();
    // Just started, nothing held: the node (a block behind the user's save of a moment ago) says there is none.
    assert_eq!(host.mine().display_name, "");
    assert_eq!(host.reads.len(), 1);
    // The calls of one page as it opens are answered from that: the node is not asked for each.
    broker::advance(500);
    assert_eq!(host.mine().display_name, "");
    broker::advance(1_400);
    assert_eq!(host.mine().display_name, "");
    assert_eq!(host.reads.len(), 1, "within two seconds the answer is held");
    // The node has caught up meanwhile. Two seconds after the empty answer it is asked again: not a minute later.
    host.node_has("alice", "Alice of the Host", "written elsewhere");
    broker::advance(200);
    let now = host.mine();
    assert_eq!(
        host.reads.len(),
        2,
        "after two seconds the node is asked again"
    );
    assert_eq!(
        (now.display_name.as_str(), now.bio.as_str()),
        ("Alice of the Host", "written elsewhere")
    );
    // What is there is held as long as before.
    broker::advance(59_000);
    assert_eq!(host.mine().display_name, "Alice of the Host");
    assert_eq!(
        host.reads.len(),
        2,
        "a profile that is there is held for a minute"
    );
    broker::advance(1_100);
    host.mine();
    assert_eq!(host.reads.len(), 3);
}

#[test]
fn while_the_user_has_none_the_node_is_asked_at_most_once_in_two_seconds() {
    let mut host = Host::start();
    for _ in 0..20 {
        assert_eq!(host.mine().display_name, "");
        broker::advance(500);
    }
    // Ten seconds, twenty calls: one read for each two seconds begun.
    assert_eq!(host.reads.len(), 5);
}

#[test]
fn that_another_account_has_no_profile_is_held_for_a_minute_as_before() {
    let mut host = Host::start();
    assert_eq!(host.of("bob"), None);
    broker::advance(30_000);
    host.node_has("bob", "Bob", "");
    assert_eq!(
        host.of("bob"),
        None,
        "held: another account's missing profile is not asked for again every two seconds"
    );
    assert_eq!(host.reads.len(), 1);
    broker::advance(30_100);
    assert_eq!(
        host.of("bob").map(|p| p.display_name),
        Some("Bob".to_string())
    );
    assert_eq!(host.reads.len(), 2);
}

/// A NEW ACCOUNT HAS NO PICTURE, and the address of a picture that is not
/// there answers "not found": a view that asked for `/avatar/<account>` for
/// every account it showed logged an error for each (seen 2026-12-10 in
/// Forum and the Wallet). So the plugin says where the picture is only
/// when the service says there is one (`avatar(account)`), and says
/// nothing (empty) otherwise: a view asks for no picture then.
#[test]
fn a_profile_names_a_picture_only_when_the_service_says_the_account_has_one() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "");
    host.node_has("bob", "Bob", "");
    host.node.pictures.insert("bob".to_string());
    assert_eq!(host.mine().avatar, "", "no picture: nothing to ask for");
    assert_eq!(
        host.of("bob").map(|p| p.avatar),
        Some("/avatar/bob".to_string())
    );
    // The one query asks for both, of the same account.
    assert!(
        host.reads[0].contains(r#"p0: profile(account: "alice")"#)
            && host.reads[0].contains(r#"a0: avatar(account: "alice")"#),
        "{}",
        host.reads[0]
    );
    assert_eq!(host.reads.len(), 2);
}

/// A node that is behind answers as of an earlier block than the one the
/// user's own change was applied in: what it says is dropped, and what is
/// held (the change) stays.
#[test]
fn an_answer_of_an_earlier_block_than_the_users_own_change_does_not_put_the_old_back() {
    let mut host = Host::start();
    host.node_has("alice", "Alice", "before");
    assert_eq!(host.mine().display_name, "Alice");
    host.view(
        "save",
        psio::to_pssz(&(
            Some(profiles_client_plugin::api::Words {
                display_name: "Alice B.".to_string(),
                bio: "after".to_string(),
            }),
            None::<String>,
        )),
    )
    .unwrap();
    // (Applied in block 42. This node still has block 41, and the old words.)
    host.node.block = 41;
    broker::advance(61_000);
    let reads = host.reads.len();
    assert_eq!(host.mine().display_name, "Alice B.");
    assert_eq!(host.reads.len(), reads + 1, "it was asked");
    // The node caught up: its answer stands.
    host.node_has("alice", "Alice C.", "");
    broker::advance(61_000);
    assert_eq!(host.mine().display_name, "Alice C.");
}
