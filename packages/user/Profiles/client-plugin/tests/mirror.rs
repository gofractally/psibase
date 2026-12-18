//! What the Profiles plugin answers a CALL from (`profile`, `profiles`):
//! while the service's events are not followed (no live query is open),
//! from the node, each time it is asked and never because time passed.
//! That a profile names a picture only where there is one, and that an
//! answer of an earlier block never puts the old back. No node and no
//! broker: a host is played here, and it counts what it is asked to read.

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
fn a_call_while_nothing_is_followed_reads_the_node_and_nothing_is_read_as_time_passes() {
    let mut host = Host::start();
    // No live query is open: the service's events are not followed.
    assert_eq!(host.mine().display_name, "");
    assert_eq!(host.of("bob"), None);
    assert_eq!(host.reads.len(), 2);
    // Written elsewhere meanwhile. An hour passes: the plugin asks for nothing.
    host.node_has("alice", "Alice of the Host", "written elsewhere");
    host.node_has("bob", "Bob", "");
    broker::advance(3_600_000);
    host.serve();
    assert_eq!((host.reads.len(), host.pauses), (2, 0));
    // Asked again: read again, each time, and as the node has it now.
    let now = host.mine();
    assert_eq!(
        (now.display_name.as_str(), now.bio.as_str()),
        ("Alice of the Host", "written elsewhere")
    );
    assert_eq!(
        host.of("bob").map(|p| p.display_name),
        Some("Bob".to_string())
    );
    assert_eq!(host.reads.len(), 4);
    host.mine();
    assert_eq!((host.reads.len(), host.pauses), (5, 0));
    assert!(host.subscriptions.is_empty(), "a call follows nothing");
}

#[test]
fn the_profiles_of_one_call_are_one_read() {
    let mut host = Host::start();
    host.node_has("bob", "Bob", "");
    host.node_has("carol", "Carol", "");
    let names: Vec<String> = ["bob", "Not A Name", "carol", "dave"]
        .map(str::to_string)
        .into();
    let all: Vec<Profile> =
        psio::from_pssz(&host.view("profiles", psio::to_pssz(&(names,))).unwrap()).unwrap();
    assert_eq!(
        all.iter()
            .map(|p| (p.account.as_str(), p.display_name.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("bob", "Bob"),
            ("Not A Name", ""),
            ("carol", "Carol"),
            ("dave", "")
        ]
    );
    assert_eq!(host.reads.len(), 1, "{:?}", host.reads);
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
    let reads = host.reads.len();
    assert_eq!(host.mine().display_name, "Alice B.");
    assert_eq!(host.reads.len(), reads + 1, "it was asked");
    // The node caught up: its answer stands.
    host.node_has("alice", "Alice C.", "");
    assert_eq!(host.mine().display_name, "Alice C.");
}
