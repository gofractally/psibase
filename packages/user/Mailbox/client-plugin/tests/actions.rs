//! The plugin's actions and its gate: the arguments it packs are the ones
//! the service unpacks, only the coordinator's page (and this app's own)
//! is answered, reads included, and nothing that is not a name, a content
//! id or a number goes in.

use mailbox_client_plugin::__dispatcher as plugin;
use mailbox_client_plugin::api::Handled;
use mailbox_client_plugin::{clear_action, link_action, may_call, notify_action, sweep_action};
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};

fn account(name: &str) -> AccountNumber {
    name.parse().unwrap()
}

#[test]
fn the_plugin_packs_what_the_service_unpacks() {
    let root = [9u8; 36];
    let link: mailbox::action_structs::link =
        psio::from_pssz(&link_action(&root, "hostb").unwrap()).unwrap();
    assert_eq!((link.root, link.at), (root, account("hostb")));
    let link: mailbox::action_structs::link =
        psio::from_pssz(&link_action(&[0; 36], "").unwrap()).unwrap();
    assert_eq!(
        (link.root, link.at.value),
        ([0; 36], 0),
        "no host: the zero account, the chain's own Files"
    );
    assert_eq!(
        link_action(&root, "hostb").unwrap(),
        psio::to_pssz(&mailbox::action_structs::link {
            root,
            at: account("hostb")
        })
    );
    for bad in [&root[..35], &[9u8; 37][..], &[][..]] {
        assert!(link_action(bad, "hostb").is_err());
    }
    assert!(link_action(&root, "Not A Name").is_err());

    let notify: mailbox::action_structs::notify =
        psio::from_pssz(&notify_action("bob", 77).unwrap()).unwrap();
    assert_eq!((notify.to, notify.expires), (account("bob"), 77));
    assert!(
        notify_action("", 77).is_err()
            && notify_action("Bob", 77).is_err()
            && notify_action("bob", 0).is_err()
    );

    let entries = vec![
        Handled {
            from: "alice".into(),
            version: 5,
        },
        Handled {
            from: "carol".into(),
            version: 9,
        },
    ];
    let clear: mailbox::action_structs::clear =
        psio::from_pssz(&clear_action(&entries).unwrap()).unwrap();
    assert_eq!(
        clear.entries,
        vec![
            mailbox::Handled {
                from: account("alice"),
                version: 5
            },
            mailbox::Handled {
                from: account("carol"),
                version: 9
            }
        ]
    );
    assert!(clear_action(&vec![
        Handled {
            from: "alice".into(),
            version: 1
        };
        201
    ])
    .is_err());
    assert!(clear_action(&[Handled {
        from: "a b".into(),
        version: 1
    }])
    .is_err());
    assert_eq!(
        clear_action(&[]).unwrap(),
        psio::to_pssz(&mailbox::action_structs::clear { entries: vec![] })
    );

    assert_eq!(
        sweep_action(64).unwrap(),
        psio::to_pssz(&mailbox::action_structs::sweep { n: 64 })
    );
    assert!(sweep_action(65).is_err());
}

#[test]
fn who_may_call() {
    // Home's own page, and this app's own page (a terminal's call and the terminal view come as that).
    assert!(may_call("home", "home/view", "mailbox"));
    assert!(may_call("mailbox", "mailbox/view", "mailbox"));
    // Not Home's PLUGIN, not any other app's page or plugin, not a page under another origin.
    for (origin, sender) in [
        ("home", "home"),
        ("chat", "chat/view"),
        ("chat", "chat"),
        ("chat", "home/view"),
        ("home", "chat/view"),
        ("mailbox", "mailbox"),
        ("mail", "mailbox/view"),
        ("", ""),
        ("home", "homex/view"),
    ] {
        assert!(!may_call(origin, sender, "mailbox"), "{origin} {sender}");
    }
}

/// Delivers a call and serves the host's part: a submitted transaction is
/// recorded and answered; a query would be a panic (none is to be made
/// for a caller that is refused).
fn call(
    from: &str,
    origin: &str,
    request: u64,
    method: &str,
    body: Vec<u8>,
    submitted: &mut Vec<(String, Vec<u8>)>,
) -> Result<Vec<u8>, String> {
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
                    submitted.extend(
                        a.actions
                            .iter()
                            .map(|action| (action.method.clone(), action.data.clone())),
                    );
                    broker::reply(
                        plugin,
                        envelope.request,
                        OK,
                        psio::to_pssz(&psibase_client_plugin::host::Applied {
                            id: "tx1".into(),
                            ..Default::default()
                        }),
                    );
                }
                (HOST, "subscribe") => {}
                (to, method) => panic!("the plugin asked {to} for {method}"),
            }
        }
    }
    panic!("no answer");
}

#[test]
fn only_the_coordinator_reads_or_sends() {
    broker::reset();
    broker::login(
        plugin,
        "alice",
        "mailbox",
        "0707070707070707070707070707070707070707070707070707070707070707",
    );
    let mut submitted = Vec::new();
    let root = vec![9u8; 36];
    let entries = vec![Handled {
        from: "bob".into(),
        version: 5,
    }];
    // Another app's page, another app's plugin, Home's plugin, this app's own plugin: every call is refused,
    // THE READS TOO (no query leaves: `call` panics on one), and nothing is submitted.
    for (from, origin) in [
        ("chat/view", "chat"),
        ("chat", "chat"),
        ("home", "home"),
        ("mailbox", "mailbox"),
        ("chat/view", "home"),
    ] {
        for (method, body) in [
            ("my_slots", psio::to_pssz(&())),
            ("sent_slot", psio::to_pssz(&("bob".to_string(),))),
            ("link", psio::to_pssz(&("bob".to_string(),))),
            ("links", psio::to_pssz(&(vec!["bob".to_string()],))),
            (
                "set_link",
                psio::to_pssz(&(root.clone(), "hostb".to_string())),
            ),
            ("notify", psio::to_pssz(&("bob".to_string(), 77u32))),
            ("clear", psio::to_pssz(&(entries.clone(),))),
            ("sweep", psio::to_pssz(&(8u32,))),
        ] {
            assert!(
                call(from, origin, 5, method, body, &mut submitted)
                    .unwrap_err()
                    .contains("the coordinator only"),
                "{method} by {from} from {origin}"
            );
        }
    }
    assert!(
        submitted.is_empty(),
        "nothing was submitted for anybody else"
    );

    // Home's page: one action each, as the service names them, with the service's own bytes.
    let id: String = psio::from_pssz(
        &call(
            "home/view",
            "home",
            6,
            "set_link",
            psio::to_pssz(&(root.clone(), "hostb".to_string())),
            &mut submitted,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(id, "tx1");
    call(
        "home/view",
        "home",
        7,
        "notify",
        psio::to_pssz(&("bob".to_string(), 77u32)),
        &mut submitted,
    )
    .unwrap();
    call(
        "home/view",
        "home",
        8,
        "clear",
        psio::to_pssz(&(entries.clone(),)),
        &mut submitted,
    )
    .unwrap();
    call(
        "home/view",
        "home",
        9,
        "sweep",
        psio::to_pssz(&(8u32,)),
        &mut submitted,
    )
    .unwrap();
    // What the plugin itself refuses, for the coordinator too: a slot at oneself, a bad id, too many.
    assert!(call(
        "home/view",
        "home",
        10,
        "notify",
        psio::to_pssz(&("alice".to_string(), 77u32)),
        &mut submitted
    )
    .unwrap_err()
    .contains("another account"));
    assert!(call(
        "home/view",
        "home",
        11,
        "set_link",
        psio::to_pssz(&(vec![9u8; 35], String::new())),
        &mut submitted
    )
    .is_err());
    assert!(call(
        "home/view",
        "home",
        12,
        "sweep",
        psio::to_pssz(&(65u32,)),
        &mut submitted
    )
    .is_err());
    // This app's own page (the terminal): the same.
    call(
        "mailbox/view",
        "mailbox",
        13,
        "sweep",
        psio::to_pssz(&(1u32,)),
        &mut submitted,
    )
    .unwrap();
    assert_eq!(
        submitted
            .iter()
            .map(|(method, _)| method.as_str())
            .collect::<Vec<_>>(),
        ["link", "notify", "clear", "sweep", "sweep"]
    );
    assert_eq!(submitted[0].1, link_action(&root, "hostb").unwrap());
    assert_eq!(submitted[2].1, clear_action(&entries).unwrap());
}
