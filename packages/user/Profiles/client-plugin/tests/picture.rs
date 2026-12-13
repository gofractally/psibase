//! The user's own picture (`set_picture`): what the view hands over as text
//! becomes ONE transaction of the service's `uploadAvatar(image,
//! contentType)` with the picture's bytes; what is not a picture, or is too
//! large, is refused before anything is sent. No node and no broker: a host
//! is played here.

use profiles_client_plugin::__dispatcher as plugin;
use profiles_client_plugin::api::Profile;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;

const VIEW: &str = "profiles/view";

struct Host {
    store: Store,
    /// Whether the node has a profile row for alice.
    has_profile: bool,
    /// Every transaction the plugin had the host submit.
    submitted: Vec<Vec<Action>>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            has_profile: false,
            submitted: Vec::new(),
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
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "read" => {
                        let answer = if self.has_profile {
                            r#"{"data":{"profile":{"displayName":"Alice","bio":""},"avatar":""}}"#
                        } else {
                            r#"{"data":{"profile":null,"avatar":""}}"#
                        };
                        psio::to_pssz(&Stamped {
                            body: answer.as_bytes().to_vec(),
                            block: Some(Stamp {
                                number: 40,
                                id: "ab".repeat(32),
                            }),
                        })
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        psio::to_pssz(&Applied {
                            id: "cd".repeat(32),
                            block: Some(Stamp {
                                number: 41,
                                id: "ef".repeat(32),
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

    /// A request of Profiles' own view; its reply.
    fn view(&mut self, method: &str, body: Vec<u8>) -> Envelope {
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
        self.serve(Some(request)).expect("an answer")
    }

    fn set_picture(&mut self, image: &str, content_type: &str) -> Envelope {
        self.view(
            "set_picture",
            psio::to_pssz(&(image.to_string(), content_type.to_string())),
        )
    }

    fn mine(&mut self) -> Profile {
        let reply = self.view("my_profile", psio::to_pssz(&()));
        assert_eq!(reply.method, OK);
        psio::from_pssz(&reply.body).unwrap()
    }
}

#[test]
fn a_picture_is_one_transaction_of_upload_avatar_with_its_bytes() {
    let mut host = Host::start();
    // "hello" in base64, as a PNG (the service does not look inside; neither does the plugin).
    let reply = host.set_picture("aGVsbG8=", "image/png");
    assert_eq!(reply.method, OK, "{}", String::from_utf8_lossy(&reply.body));
    let id: String = psio::from_pssz(&reply.body).unwrap();
    assert_eq!(id, "cd".repeat(32));
    assert_eq!(host.submitted.len(), 1);
    assert_eq!(host.submitted[0].len(), 1);
    assert_eq!(host.submitted[0][0].method, "uploadAvatar");
    // (PNG is 0 in the service's list of picture kinds.)
    assert_eq!(
        host.submitted[0][0].data,
        psio::to_pssz(&(b"hello".to_vec(), 0u8))
    );
    // Unpadded base64, and a JPEG (1).
    let reply = host.set_picture("aGVsbG8", "image/jpeg");
    assert_eq!(reply.method, OK);
    assert_eq!(
        host.submitted[1][0].data,
        psio::to_pssz(&(b"hello".to_vec(), 1u8))
    );
}

#[test]
fn what_is_not_a_picture_or_is_too_large_is_refused_and_nothing_is_sent() {
    let mut host = Host::start();
    for (image, content_type) in [
        ("aGVsbG8=", "text/html"),
        ("aGVsbG8=", "image/svg+xml"),
        ("not base64!", "image/png"),
        ("", "image/png"),
    ] {
        let reply = host.set_picture(image, content_type);
        assert_eq!(reply.method, ERROR, "{image:?} as {content_type}");
    }
    // One byte more than the service takes (100 KiB).
    let large = "A".repeat((100 * 1024 + 1) * 4 / 3 + 4);
    assert_eq!(host.set_picture(&large, "image/png").method, ERROR);
    assert!(host.submitted.is_empty());
}

#[test]
fn the_picture_shows_on_the_profile_that_is_held() {
    let mut host = Host::start();
    host.has_profile = true;
    assert_eq!(host.mine().avatar, "");
    assert_eq!(host.set_picture("aGVsbG8=", "image/png").method, OK);
    // Held as of the block the transaction was applied in: the node is not asked again to learn of it.
    assert_eq!(host.mine().avatar, "/avatar/alice");
}

#[test]
fn an_account_with_no_profile_yet_is_not_given_one_by_a_picture() {
    let mut host = Host::start();
    assert_eq!(host.set_picture("aGVsbG8=", "image/png").method, OK);
    let mine = host.mine();
    assert_eq!((mine.display_name.as_str(), mine.avatar.as_str()), ("", ""));
}
