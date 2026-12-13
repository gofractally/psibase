//! `made_by_invite(id)`: the welcome page's question "did this invite make
//! the account I am", which this plugin passes to the invite app's plugin
//! (`made_me`) and answers with its word. A host is played here: no node,
//! no broker, and the invite app's plugin is the few lines below.
#![cfg(not(target_arch = "wasm32"))]

use contacts_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::rt::{self, testing as broker};

const VIEW: &str = "contacts/view";

struct Host {
    /// What the invite app's plugin answers, by the id it is asked about.
    made: Vec<u32>,
    /// What it was asked: each call's arguments, as they came.
    asked: Vec<Vec<u8>>,
    next: u64,
}

impl Host {
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            made: vec![7],
            asked: Vec::new(),
            next: 10,
        };
        broker::login(plugin, user, "contacts", "c0ffee");
        host.serve(None);
        host
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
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
                // The question is the invite app's to answer: the node is asked nothing from here.
                assert_ne!(
                    envelope.to, HOST,
                    "the plugin asked the host for {}",
                    envelope.method
                );
                assert_eq!(
                    (envelope.to.as_str(), envelope.method.as_str()),
                    ("invite", "made_me")
                );
                let (id,) = psio::from_pssz::<(u32,)>(&envelope.body).unwrap();
                self.asked.push(envelope.body.clone());
                let made = self.made.contains(&id);
                broker::reply(plugin, envelope.request, OK, psio::to_pssz(&made));
            }
        }
        panic!("the plugin never came to rest");
    }

    fn made_by_invite(&mut self, origin: &str, from: &str, body: Vec<u8>) -> Result<bool, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: "made_by_invite".to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(psio::from_pssz(&reply.body).unwrap())
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }
}

/// Fault caught: the page's question is answered here (a constant, or a
/// read of this plugin's own) and not by the invite app's plugin; or
/// another id than the one asked about is passed on.
#[test]
fn the_invite_apps_word_is_the_answer_for_the_id_asked_about() {
    let mut host = Host::start("newcomer");
    assert_eq!(
        host.made_by_invite("contacts", VIEW, psio::to_pssz(&(7u32,))),
        Ok(true)
    );
    assert_eq!(
        host.made_by_invite("contacts", VIEW, psio::to_pssz(&(8u32,))),
        Ok(false)
    );
    assert_eq!(
        host.asked,
        [psio::to_pssz(&(7u32,)), psio::to_pssz(&(8u32,))]
    );
}

/// Fault caught: an account the page names is passed on as who to ask
/// about. The invite app's plugin is given an id and nothing else: who is
/// asked about is who is signed in, which it reads for itself.
#[test]
fn no_account_is_passed_on() {
    let mut host = Host::start("somebody");
    let _ = host.made_by_invite(
        "contacts",
        VIEW,
        psio::to_pssz(&(7u32, "newcomer".to_string())),
    );
    for asked in &host.asked {
        assert_eq!(asked, &psio::to_pssz(&(7u32,)));
    }
}

/// Fault caught: the method is open to other apps' pages and plugins, which
/// have the invite app's plugin to ask for themselves.
#[test]
fn it_is_for_this_apps_own_view() {
    let mut host = Host::start("newcomer");
    for (origin, from) in [
        ("shop", "shop/view"),
        ("shop", "shop"),
        ("contacts", "shop"),
    ] {
        assert!(
            host.made_by_invite(origin, from, psio::to_pssz(&(7u32,)))
                .is_err(),
            "{origin} {from}"
        );
    }
    assert!(host.asked.is_empty());
}
