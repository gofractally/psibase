//! The dock's settings file, with a host and a Files plugin that are
//! played here: the dock's plugin asks FILES (never the node), only for
//! the dock's own page, asks nobody anything, and where the dock has no
//! folder it says so in a way the page can tell from a failure. The file
//! has more than one writer: it is read with the id it was read at and
//! written by naming that id, and the played Files decides as the chain
//! does (written only while the file is what the writer named).

use home_client_plugin::__dispatcher as plugin;
use home_client_plugin::api::{SettingsFile, SettingsWrite};
use ipfs_client_api::apps::{id_of, File, Usage, WriteIf};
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
                    "app_file" => {
                        let (path,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(path, "preferences");
                        psio::to_pssz(&self.file.as_ref().map(|bytes| File {
                            id: id_of(bytes),
                            bytes: bytes.clone(),
                        }))
                    }
                    "app_write_if" => {
                        let (path, bytes, was): (String, Vec<u8>, Option<[u8; 36]>) =
                            psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(path, "preferences");
                        assert!(self.granted, "Files is not asked to write where it would put its question to the user");
                        let now = self.file.as_deref().map(id_of);
                        psio::to_pssz(&if now == was {
                            let id = id_of(&bytes);
                            self.file = Some(bytes);
                            WriteIf::Written(id)
                        } else {
                            WriteIf::Changed(now)
                        })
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
    /// `settings_file`, as the dock's page asks it.
    fn file(&mut self) -> Option<SettingsFile> {
        psio::from_pssz(&self.view("settings_file", psio::to_pssz(&())).unwrap()).unwrap()
    }
    /// `settings_write_if`, as the dock's page asks it.
    fn write_if(&mut self, bytes: &[u8], was: Option<[u8; 36]>) -> Result<SettingsWrite, String> {
        self.view("settings_write_if", psio::to_pssz(&(bytes.to_vec(), was)))
            .map(|answer| psio::from_pssz(&answer).unwrap())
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
fn a_write_names_what_was_read_and_is_not_done_over_another_writers_change() {
    let mut played = Played::start();
    // No file yet: a write that names none makes it.
    assert_eq!(played.file(), None);
    assert_eq!(
        played.write_if(b"one", None),
        Ok(SettingsWrite::Written(id_of(b"one")))
    );
    assert_eq!(
        played.file(),
        Some(SettingsFile {
            id: id_of(b"one"),
            bytes: b"one".to_vec()
        })
    );
    // Another writer in between: this one is told, and theirs stays.
    played.file = Some(b"theirs".to_vec());
    assert_eq!(
        played.write_if(b"mine", Some(id_of(b"one"))),
        Ok(SettingsWrite::Changed(Some(id_of(b"theirs"))))
    );
    assert_eq!(played.file.as_deref(), Some(&b"theirs"[..]));
    // Over what is there now.
    assert_eq!(
        played.write_if(b"mine", Some(id_of(b"theirs"))),
        Ok(SettingsWrite::Written(id_of(b"mine")))
    );
    // A write that names none is not done where a file is there.
    assert_eq!(
        played.write_if(b"new", None),
        Ok(SettingsWrite::Changed(Some(id_of(b"mine"))))
    );
    // One read for a read; for a write the folder, then the one write.
    assert_eq!(
        played.asked,
        vec![
            "app_file",
            "app_usage",
            "app_write_if",
            "app_file",
            "app_usage",
            "app_write_if",
            "app_usage",
            "app_write_if",
            "app_usage",
            "app_write_if"
        ]
    );
    // More than the dock's settings are.
    assert!(played
        .write_if(&vec![0u8; 32 * 1024 + 1], Some(id_of(b"mine")))
        .unwrap_err()
        .contains("at most"));
}

#[test]
fn where_the_dock_has_no_folder_the_conditional_write_asks_nobody_and_says_which_refusal_it_is() {
    let mut played = Played::start();
    played.granted = false;
    let refusal = played.write_if(b"sealed", None).unwrap_err();
    assert!(refusal.contains("no-folder"), "{refusal}");
    assert_eq!(played.asked, vec!["app_usage"]);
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
        assert!(
            played
                .call_from(from, origin, "settings_file", psio::to_pssz(&()))
                .unwrap_err()
                .contains("own page"),
            "{from} {origin}"
        );
        assert!(
            played
                .call_from(
                    from,
                    origin,
                    "settings_write_if",
                    psio::to_pssz(&(b"x".to_vec(), None::<[u8; 36]>))
                )
                .unwrap_err()
                .contains("own page"),
            "{from} {origin}"
        );
    }
    assert!(played.asked.is_empty());
}
