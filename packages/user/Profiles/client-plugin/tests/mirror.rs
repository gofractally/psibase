//! How long the Profiles plugin answers from what it last read: a profile
//! that is there for a minute; "the signed-in user has no profile" for two
//! seconds only (it is what a node a block behind the user's own first save
//! says, and what the user's form is filled from); another account's
//! missing profile for a minute as before. No node and no broker: a host is
//! played here, and it counts what it is asked to read.

use profiles_client_plugin::__dispatcher as plugin;
use profiles_client_plugin::api::Profile;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;

const VIEW: &str = "profiles/view";

/// The host: the tables, and a node that answers every read of an
/// account's profile from `profiles`, as of `block`.
struct Host {
    store: Store,
    /// account -> (display name, bio), as the node has them now.
    profiles: Vec<(String, String, String)>,
    /// The accounts that have a picture, as the node has them now.
    pictures: Vec<String>,
    block: u32,
    /// The queries the plugin had the host read.
    reads: Vec<String>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            profiles: Vec::new(),
            pictures: Vec::new(),
            block: 40,
            reads: Vec::new(),
            next: 10,
        };
        broker::login(plugin, "alice", "profiles", "c0ffee");
        host.serve(None);
        host
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..200 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.to != HOST || envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body.clone()).unwrap();
                        let found = self
                            .profiles
                            .iter()
                            .find(|(account, _, _)| query.contains(&format!("\"{account}\"")));
                        // (As the service answers `avatar(account)`: the picture's path, or empty for none.)
                        let avatar = self
                            .pictures
                            .iter()
                            .find(|account| {
                                query.contains(&format!("avatar(account: \"{account}\")"))
                            })
                            .map(|account| format!("/avatar/{account}"))
                            .unwrap_or_default();
                        let answer = match found {
                            Some((_, name, bio)) => format!(
                                r#"{{"data":{{"profile":{{"displayName":"{name}","bio":"{bio}"}},"avatar":"{avatar}"}}}}"#
                            ),
                            None => format!(r#"{{"data":{{"profile":null,"avatar":"{avatar}"}}}}"#),
                        };
                        self.reads.push(query);
                        psio::to_pssz(&Stamped {
                            body: answer.into_bytes(),
                            block: Some(Stamp {
                                number: self.block,
                                id: "ab".repeat(32),
                            }),
                        })
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request of Profiles' own view; its answer's bytes.
    fn view(&mut self, method: &str, body: Vec<u8>) -> Vec<u8> {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: VIEW.to_string(),
            origin: Some("profiles".to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
        reply.body
    }

    fn mine(&mut self) -> Profile {
        psio::from_pssz(&self.view("my_profile", psio::to_pssz(&()))).unwrap()
    }

    fn of(&mut self, account: &str) -> Option<Profile> {
        psio::from_pssz(&self.view("profile", psio::to_pssz(&(account.to_string(),)))).unwrap()
    }

    /// The node has this profile from now on (saved elsewhere: the plugin is not told).
    fn node_has(&mut self, account: &str, name: &str, bio: &str) {
        self.profiles.retain(|(a, _, _)| a != account);
        self.profiles
            .push((account.to_string(), name.to_string(), bio.to_string()));
        self.block += 1;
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
    host.pictures.push("bob".to_string());
    assert_eq!(host.mine().avatar, "", "no picture: nothing to ask for");
    assert_eq!(
        host.of("bob").map(|p| p.avatar),
        Some("/avatar/bob".to_string())
    );
    // The one query asks for both, of the same account.
    assert!(
        host.reads[0].contains(r#"profile(account: "alice")"#)
            && host.reads[0].contains(r#"avatar(account: "alice")"#),
        "{}",
        host.reads[0]
    );
    assert_eq!(host.reads.len(), 2);
}
