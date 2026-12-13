//! The dock's settings file, with a host and a Files plugin that are
//! played here: the dock's plugin asks FILES (never the node), only for
//! the dock's own page, asks nobody anything, and where the dock has no
//! folder it says so in a way the page can tell from a failure.

use home_client_plugin::__dispatcher as plugin;
use ipfs_client_api::apps::Usage;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::{self, testing as broker};

#[derive(Default)]
struct Played {
    granted: bool,
    file: Option<Vec<u8>>,
    /// What Files was asked, in order.
    asked: Vec<String>,
    next: u64,
}

impl Played {
    fn start() -> Played {
        broker::reset();
        let mut played = Played {
            next: 10,
            granted: true,
            ..Played::default()
        };
        broker::login(plugin, "alice", "home", "c0ffee");
        played.serve(None);
        played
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
                assert_ne!(
                    envelope.to, HOST,
                    "the dock's plugin asks the host for nothing ({})",
                    envelope.method
                );
                assert_eq!(
                    envelope.to, "ipfs",
                    "the dock's plugin asks the Files app's plugin and no other"
                );
                self.asked.push(envelope.method.clone());
                let body = match envelope.method.as_str() {
                    "app_usage" => psio::to_pssz(&Usage {
                        granted: self.granted,
                        quota: if self.granted { 65536 } else { 0 },
                        used: 0,
                    }),
                    "app_read" => {
                        let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(path, "preferences");
                        psio::to_pssz(&self.file)
                    }
                    "app_write" => {
                        let (path, bytes): (String, Vec<u8>) =
                            psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(path, "preferences");
                        assert!(self.granted, "Files is not asked to write where it would put its question to the user");
                        self.file = Some(bytes);
                        Vec::new()
                    }
                    other => panic!("the dock's plugin asked Files for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call_from(
        &mut self,
        from: &str,
        origin: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        assert!(reply.method == OK || reply.method == ERROR);
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(String::from_utf8_lossy(&reply.body).to_string())
        }
    }
    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_from("home/view", "home", method, body)
    }
}

#[test]
fn the_docks_page_reads_and_writes_its_one_file_through_files() {
    let mut played = Played::start();
    let none: Option<Vec<u8>> =
        psio::from_pssz(&played.view("settings_read", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(none, None);
    played
        .view("settings_write", psio::to_pssz(&(b"sealed".to_vec(),)))
        .unwrap();
    let read: Option<Vec<u8>> =
        psio::from_pssz(&played.view("settings_read", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(read.as_deref(), Some(&b"sealed"[..]));
    assert_eq!(
        played.asked,
        vec!["app_read", "app_usage", "app_write", "app_read"]
    );
    // More than the dock's settings are.
    assert!(played
        .view(
            "settings_write",
            psio::to_pssz(&(vec![0u8; 32 * 1024 + 1],))
        )
        .unwrap_err()
        .contains("at most"));
}

#[test]
fn where_the_dock_has_no_folder_nobody_is_asked_and_the_page_is_told_which_refusal_it_is() {
    let mut played = Played::start();
    played.granted = false;
    let refusal = played
        .view("settings_write", psio::to_pssz(&(b"sealed".to_vec(),)))
        .unwrap_err();
    assert!(refusal.contains("no-folder"), "{refusal}");
    assert_eq!(played.asked, vec!["app_usage"]);
    assert_eq!(played.file, None);
}

#[test]
fn no_other_caller_than_the_docks_own_page() {
    let mut played = Played::start();
    for (from, origin) in [
        ("forum", "forum"),
        ("forum/view", "forum"),
        ("home/view", "forum"),
        ("host", "home"),
    ] {
        assert!(
            played
                .call_from(from, origin, "settings_read", psio::to_pssz(&()))
                .unwrap_err()
                .contains("own page"),
            "{from} {origin}"
        );
        assert!(
            played
                .call_from(
                    from,
                    origin,
                    "settings_write",
                    psio::to_pssz(&(b"x".to_vec(),))
                )
                .unwrap_err()
                .contains("own page"),
            "{from} {origin}"
        );
    }
    assert!(played.asked.is_empty());
}
