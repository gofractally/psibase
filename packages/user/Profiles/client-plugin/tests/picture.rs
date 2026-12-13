//! The user's own picture (`set_picture`, `remove_picture`;
//! gofractally/psibase#2524): a file of the user's OWN files, at one fixed
//! path of this app's folder there, which THE FILES APP'S PLUGIN writes.
//! This plugin asks Files' plugin and builds no transaction: it sends no
//! action of its own service and none of the file store's. What is not a
//! picture (by its bytes, whatever it is called), or is too large, is
//! refused in plain words before anybody is asked. Where the user has not
//! let this app keep files, the question is Files' to put, and its refusal
//! (`needs-user`) is the caller's answer as it is. No node and no broker:
//! a host and a Files plugin are played here.

use ipfs_client_api::apps::Usage;
use profiles_client_plugin::__dispatcher as plugin;
use profiles_client_plugin::api::Profile;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::store::Store;

const VIEW: &str = "profiles/view";
const NEEDS: &str = "needs-user: ipfs grant-profiles: whether profiles may keep files for you is yours to decide, in Files";

/// A PNG, a JPEG and a WebP by their first bytes, in base64.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR and the rest";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF and the rest";
const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 and the rest";

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for group in bytes.chunks(3) {
        let n = (u32::from(group[0]) << 16) | (u32::from(*group.get(1).unwrap_or(&0)) << 8) | u32::from(*group.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= group.len() {
                out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

struct Host {
    store: Store,
    /// Whether the node has a profile row for alice.
    has_profile: bool,
    /// Whether the user has let this app keep files (the file store's grant).
    granted: bool,
    /// What Files' plugin was asked, in order: the method and its arguments.
    files: Vec<(String, Vec<u8>)>,
    /// The file Files holds at `avatar` of this app's folder.
    file: Option<Vec<u8>>,
    /// Every transaction the plugin had the host submit.
    submitted: Vec<Vec<Action>>,
    next: u64,
}

impl Host {
    fn start() -> Host {
        broker::reset();
        let mut host = Host { store: Store::default(), has_profile: false, granted: true, files: Vec::new(), file: None, submitted: Vec::new(), next: 10 };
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
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                if envelope.to == "ipfs" {
                    self.files.push((envelope.method.clone(), envelope.body.clone()));
                    let answer = match envelope.method.as_str() {
                        "app_request" if !self.granted => Err(NEEDS),
                        "app_request" => Ok(psio::to_pssz(&Usage { granted: true, quota: 131072, used: 0 })),
                        "app_write" => {
                            let (path, bytes): (String, Vec<u8>) = psio::from_pssz(&envelope.body).unwrap();
                            assert_eq!(path, "avatar");
                            self.file = Some(bytes);
                            Ok(Vec::new())
                        }
                        "app_remove" => {
                            let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                            assert_eq!(path, "avatar");
                            self.file = None;
                            Ok(Vec::new())
                        }
                        other => panic!("the plugin asked Files for {other}"),
                    };
                    match answer {
                        Ok(body) => broker::reply(plugin, envelope.request, OK, body),
                        Err(text) => broker::reply(plugin, envelope.request, ERROR, text.as_bytes().to_vec()),
                    }
                    continue;
                }
                assert_eq!(envelope.to, HOST, "the plugin asks the host and Files' plugin, nobody else");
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
                        // (As the service answers: a picture where the file is one, with or without a profile.)
                        let avatar = if self.file.is_some() { "/avatar/alice" } else { "" };
                        let answer = if self.has_profile { format!(r#"{{"data":{{"profile":{{"displayName":"Alice","bio":""}},"avatar":"{avatar}"}}}}"#) } else { format!(r#"{{"data":{{"profile":null,"avatar":"{avatar}"}}}}"#) };
                        psio::to_pssz(&Stamped { body: answer.into_bytes(), block: Some(Stamp { number: 40, id: "ab".repeat(32) }) })
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        self.has_profile = true;
                        psio::to_pssz(&Applied { id: "cd".repeat(32), block: Some(Stamp { number: 41, id: "ef".repeat(32) }) })
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call_from(&mut self, from: &str, origin: &str, method: &str, body: Vec<u8>) -> Envelope {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope { instance: rt::instance(), request, from: from.to_string(), origin: Some(origin.to_string()), method: method.to_string(), body, ..Envelope::default() };
        rt::deliver(envelope, plugin);
        self.serve(Some(request)).expect("an answer")
    }

    /// A request of Profiles' own view; its reply.
    fn view(&mut self, method: &str, body: Vec<u8>) -> Envelope {
        self.call_from(VIEW, "profiles", method, body)
    }

    fn set_picture(&mut self, image: &str) -> Envelope {
        self.view("set_picture", psio::to_pssz(&(image.to_string(),)))
    }

    fn mine(&mut self) -> Profile {
        let reply = self.view("my_profile", psio::to_pssz(&()));
        assert_eq!(reply.method, OK);
        psio::from_pssz(&reply.body).unwrap()
    }

    fn asked(&self) -> Vec<&str> {
        self.files.iter().map(|(method, _)| method.as_str()).collect()
    }
}

fn said(reply: &Envelope) -> String {
    String::from_utf8_lossy(&reply.body).to_string()
}

#[test]
fn a_picture_is_written_by_files_plugin_at_the_one_path_of_this_apps_folder() {
    let mut host = Host::start();
    let reply = host.set_picture(&base64(PNG));
    assert_eq!(reply.method, OK, "{}", said(&reply));
    // Files is asked for the grant first (one picture and its folder: 128 KiB, in the files tier), then to write.
    assert_eq!(host.asked(), vec!["app_request", "app_write"]);
    assert_eq!(host.files[0].1, psio::to_pssz(&(0u8, 131072u64)));
    assert_eq!(host.files[1].1, psio::to_pssz(&("avatar".to_string(), PNG.to_vec())));
    assert_eq!(host.file.as_deref(), Some(PNG));
    // NO TRANSACTION IS THIS PLUGIN'S: the write is the file store's own action, sent by Files' plugin.
    assert!(host.submitted.is_empty());
    // Unpadded base64; a JPEG and a WebP.
    for bytes in [JPEG, WEBP] {
        let reply = host.set_picture(base64(bytes).trim_end_matches('='));
        assert_eq!(reply.method, OK, "{}", said(&reply));
        assert_eq!(host.file.as_deref(), Some(bytes));
    }
}

#[test]
fn what_is_not_a_picture_or_is_too_large_is_refused_in_plain_words_and_nobody_is_asked() {
    let mut host = Host::start();
    let not_one = "That file is not a picture. A picture is a PNG, JPEG or WebP image.";
    for (what, bytes) in [
        ("a page", &b"<!doctype html><html><script>alert(1)</script></html>"[..]),
        ("an SVG", &b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>"[..]),
        ("a GIF", &b"GIF89a\x01\0\x01\0"[..]),
        ("text", &b"hello"[..]),
    ] {
        let reply = host.set_picture(&base64(bytes));
        assert_eq!((reply.method.as_str(), said(&reply).as_str()), (ERROR, not_one), "{what}");
    }
    let reply = host.set_picture("");
    assert_eq!((reply.method.as_str(), said(&reply).as_str()), (ERROR, "That file is empty."));
    let reply = host.set_picture("not base64!");
    assert_eq!((reply.method.as_str(), said(&reply).as_str()), (ERROR, "That file could not be read."));
    // One byte more than a picture may be (100 KiB).
    let mut large = PNG.to_vec();
    large.resize(100 * 1024 + 1, 0);
    let reply = host.set_picture(&base64(&large));
    assert_eq!((reply.method.as_str(), said(&reply).as_str()), (ERROR, "That picture is too large. A picture is at most 100 KiB."));
    large.truncate(100 * 1024);
    assert_eq!(host.set_picture(&base64(&large)).method, OK);
    assert_eq!(host.asked(), vec!["app_request", "app_write"]);
}

#[test]
fn where_the_user_has_not_let_this_app_keep_files_the_question_is_files_and_nothing_is_written() {
    let mut host = Host::start();
    host.granted = false;
    let reply = host.set_picture(&base64(PNG));
    // Files' refusal, word for word: the host reads which app's decision it is from it.
    assert_eq!((reply.method.as_str(), said(&reply).as_str()), (ERROR, NEEDS));
    assert_eq!(host.asked(), vec!["app_request"]);
    assert_eq!(host.file, None);
    // Decided: the same call writes.
    host.granted = true;
    assert_eq!(host.set_picture(&base64(PNG)).method, OK);
    assert_eq!(host.file.as_deref(), Some(PNG));
}

#[test]
fn the_picture_shows_on_the_profile_that_is_held_and_goes_when_it_is_removed() {
    let mut host = Host::start();
    host.has_profile = true;
    assert_eq!(host.mine().avatar, "");
    assert_eq!(host.set_picture(&base64(PNG)).method, OK);
    // Held from the write: the node is not asked again to learn of it.
    assert_eq!(host.mine().avatar, "/avatar/alice");
    let reply = host.view("remove_picture", psio::to_pssz(&()));
    assert_eq!(reply.method, OK, "{}", said(&reply));
    assert_eq!(host.asked(), vec!["app_request", "app_write", "app_remove"]);
    assert_eq!(host.file, None);
    assert_eq!(host.mine().avatar, "");
}

#[test]
fn an_account_with_no_profile_yet_is_not_given_one_by_a_picture_and_its_first_profile_has_the_picture() {
    let mut host = Host::start();
    assert_eq!(host.set_picture(&base64(PNG)).method, OK);
    let mine = host.mine();
    assert_eq!((mine.display_name.as_str(), mine.avatar.as_str()), ("", ""));
    assert!(host.submitted.is_empty());
    // Its first profile: one transaction of `setProfile`, and the picture it already has is on it.
    let reply = host.view("set_profile", psio::to_pssz(&("Alice".to_string(), String::new())));
    assert_eq!(reply.method, OK, "{}", said(&reply));
    assert_eq!((host.submitted.len(), host.submitted[0].len(), host.submitted[0][0].method.as_str()), (1, 1, "setProfile"));
    let mine = host.mine();
    assert_eq!((mine.display_name.as_str(), mine.avatar.as_str()), ("Alice", "/avatar/alice"));
}

#[test]
fn only_this_apps_own_view_sets_or_removes_the_picture() {
    let mut host = Host::start();
    for (from, origin) in [("contacts", "contacts"), ("contacts/view", "contacts"), ("contacts", "profiles")] {
        assert_eq!(host.call_from(from, origin, "set_picture", psio::to_pssz(&(base64(PNG),))).method, ERROR, "{from} from {origin}");
        assert_eq!(host.call_from(from, origin, "remove_picture", psio::to_pssz(&())).method, ERROR, "{from} from {origin}");
    }
    assert!(host.files.is_empty());
}
