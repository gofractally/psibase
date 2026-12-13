//! The plugin's actions and its gate: the arguments it packs are the ones
//! the service unpacks, only this app's own page is answered, reads
//! included, and nothing that is not a name, a content id, a number or a
//! one-line title goes in.

use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psitube_client_plugin::__dispatcher as plugin;
use psitube_client_plugin::api::NewVideo;
use psitube_client_plugin::{edit_action, may_call, publish_action, remove_action};

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

fn block(n: u8) -> Vec<u8> {
    let mut id = vec![n; 36];
    id[..4].copy_from_slice(&[1, 0x55, 0x12, 0x20]);
    id
}

fn new_video() -> NewVideo {
    NewVideo {
        title: "First light".into(),
        manifest: block(1),
        thumbnail: block(2),
        description: Vec::new(),
        hosts: vec!["hosta".into(), "hostb".into()],
        duration_ms: 60_000,
        width: 640,
        height: 360,
        bytes: 7_521_747,
        read: 2,
    }
}

#[test]
fn the_plugin_packs_what_the_service_unpacks() {
    let video = new_video();
    let packed = publish_action(&video).unwrap();
    let publish: psitube::action_structs::publish = psio::from_pssz(&packed).unwrap();
    let expected = psitube::Publish {
        title: "First light".into(),
        manifest: block(1).try_into().unwrap(),
        thumbnail: block(2),
        description: Vec::new(),
        hosts: vec![account("hosta"), account("hostb")],
        duration_ms: 60_000,
        width: 640,
        height: 360,
        bytes: 7_521_747,
        read: 2,
    };
    assert_eq!(publish.video, expected);
    assert_eq!(packed, psio::to_pssz(&psitube::action_structs::publish { video: expected }));

    let edit: psitube::action_structs::edit = psio::from_pssz(&edit_action(7, "Renamed", &[], &block(5), 3).unwrap()).unwrap();
    assert_eq!((edit.id, edit.title.as_str(), edit.thumbnail.len(), edit.description, edit.read), (7, "Renamed", 0, block(5), 3));
    assert_eq!(remove_action(9), psio::to_pssz(&psitube::action_structs::remove { id: 9 }));
}

#[test]
fn what_is_not_a_record_never_leaves_the_plugin() {
    let refused = |change: &dyn Fn(&mut NewVideo)| {
        let mut bad = new_video();
        change(&mut bad);
        publish_action(&bad).is_err()
    };
    let mut file = block(1);
    file[1] = 0x70;
    assert!(refused(&|v| v.title = " ".into()));
    assert!(refused(&|v| v.title = "x".repeat(201)));
    assert!(refused(&|v| v.title = "two\nlines".into()));
    assert!(refused(&|v| v.manifest = file.clone()));
    assert!(refused(&|v| v.manifest = vec![1; 35]));
    assert!(refused(&|v| v.manifest.clear()));
    assert!(refused(&|v| v.thumbnail = file.clone()));
    assert!(refused(&|v| v.description = vec![1, 2]));
    assert!(refused(&|v| v.hosts.clear()));
    assert!(refused(&|v| v.hosts = vec!["hosta".into(); 2]));
    assert!(refused(&|v| v.hosts = (0..5).map(|n| format!("host{n}")).collect()));
    assert!(refused(&|v| v.hosts = vec!["Not A Name".into()]));
    assert!(refused(&|v| v.duration_ms = 0));
    assert!(refused(&|v| v.width = 0));
    assert!(refused(&|v| v.bytes = 0));
    assert!(refused(&|v| v.read = 0));
    assert!(refused(&|v| v.read = 4));
    assert!(!refused(&|v| v.thumbnail.clear()));
    assert!(edit_action(1, "", &[], &[], 1).is_err());
    assert!(edit_action(1, "x", &[1], &[], 1).is_err());
    assert!(edit_action(1, "x", &[], &[], 0).is_err());
}

#[test]
fn who_may_call() {
    // This app's own page (a terminal's call and the terminal view come as that).
    assert!(may_call("psitube", "psitube/view", "psitube"));
    // Not its own PLUGIN, not Home's page, not any other app's page or plugin.
    for (origin, sender) in [
        ("psitube", "psitube"),
        ("home", "home/view"),
        ("chat", "chat/view"),
        ("chat", "psitube/view"),
        ("psitube", "chat/view"),
        ("", ""),
        ("psitube", "psitubex/view"),
    ] {
        assert!(!may_call(origin, sender, "psitube"), "{origin} {sender}");
    }
}

/// Delivers a call and serves the host's part: a submitted transaction is
/// recorded and answered; a query would be a panic (none is to be made
/// for a caller that is refused).
fn call(from: &str, origin: &str, request: u64, method: &str, body: Vec<u8>, submitted: &mut Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, String> {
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
    for _ in 0..100 {
        for envelope in broker::sent() {
            if envelope.in_reply_to == Some(request) {
                return if envelope.method == OK {
                    Ok(envelope.body)
                } else {
                    Err(String::from_utf8_lossy(&envelope.body).to_string())
                };
            }
            if envelope.in_reply_to.is_some() || envelope.request == 0 {
                continue;
            }
            match (envelope.to.as_str(), envelope.method.as_str()) {
                (HOST, "submit") => {
                    let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                    submitted.extend(a.actions.iter().map(|action| (action.method.clone(), action.data.clone())));
                    broker::reply(plugin, envelope.request, OK, psio::to_pssz(&psibase_client_plugin::host::Applied { id: "tx1".into(), ..Default::default() }));
                }
                (HOST, "subscribe") => {}
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer");
}

#[test]
fn only_its_own_page_reads_or_publishes() {
    broker::reset();
    broker::login(plugin, "alice", "psitube", "0707070707070707070707070707070707070707070707070707070707070707");
    let mut submitted = Vec::new();
    let calls = || {
        vec![
            ("video", psio::to_pssz(&(1u64,))),
            ("channel", psio::to_pssz(&("bob".to_string(), 0u64))),
            ("latest", psio::to_pssz(&(0u64,))),
            ("publish", psio::to_pssz(&(new_video(),))),
            ("edit", psio::to_pssz(&(1u64, "x".to_string(), Vec::<u8>::new(), Vec::<u8>::new(), 1u8))),
            ("remove", psio::to_pssz(&(1u64,))),
        ]
    };
    // Another app's page or plugin, Home's page, this app's own plugin: every call is refused, THE READS
    // TOO (no query leaves: `call` panics on one), and nothing is submitted.
    for (from, origin) in [("chat/view", "chat"), ("chat", "chat"), ("home/view", "home"), ("psitube", "psitube"), ("chat/view", "psitube")] {
        for (method, body) in calls() {
            assert!(
                call(from, origin, 5, method, body, &mut submitted).unwrap_err().contains("PsiTube's own page only"),
                "{method} by {from} from {origin}"
            );
        }
    }
    assert!(submitted.is_empty(), "nothing was submitted for anybody else");

    // Its own page: one action each, as the service names them, with the service's own bytes.
    let id: String = psio::from_pssz(&call("psitube/view", "psitube", 6, "publish", psio::to_pssz(&(new_video(),)), &mut submitted).unwrap()).unwrap();
    assert_eq!(id, "tx1");
    call("psitube/view", "psitube", 7, "edit", psio::to_pssz(&(3u64, "Renamed".to_string(), Vec::<u8>::new(), Vec::<u8>::new(), 3u8)), &mut submitted).unwrap();
    call("psitube/view", "psitube", 8, "remove", psio::to_pssz(&(3u64,)), &mut submitted).unwrap();
    // What the plugin itself refuses, for its own page too.
    let mut bad = new_video();
    bad.manifest[1] = 0x70;
    assert!(call("psitube/view", "psitube", 9, "publish", psio::to_pssz(&(bad,)), &mut submitted).unwrap_err().contains("raw block"));
    assert_eq!(submitted.iter().map(|(method, _)| method.as_str()).collect::<Vec<_>>(), ["publish", "edit", "remove"]);
    assert_eq!(submitted[0].1, publish_action(&new_video()).unwrap());
    assert_eq!(submitted[2].1, remove_action(3));
}

/// THE FAULT THIS CATCHES: an interface added to the plugin that brings a
/// type with a name another of its interfaces already uses. The host asks
/// a plugin for its schema when it starts it; one that cannot state it
/// never starts and every call of the page is answered "unreachable"
/// (seen so in a browser with the Files plugin; nothing native asked).
#[test]
fn the_plugin_states_its_schema() {
    assert!(!psitube_client_plugin::__schema().is_empty());
}
