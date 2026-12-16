//! `link_card(id)`: how an invite's link looks where it is pasted, against
//! the plugin itself with the host played here. No browser, no node, no chain.
//!
//! The words are the invite service's (query-service `linkCard`, which says
//! what the link's own document says in its head): the plugin hands them on
//! as they are, to the invite app's own view only.
#![cfg(not(target_arch = "wasm32"))]

use invite_client_plugin::__dispatcher as plugin;
use invite_client_plugin::api::LinkCard;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};

const TITLE: &str = "@sam42 invited you to psibase.io";
const DESCRIPTION: &str = "Your account on psibase.io comes with 100 PSI fuel to get started and 100 PSI as a welcome gift. Choose a name and make a passkey.";
const PICTURE: &str = "/i/7.png?v=0123456789abcdef";

struct Host {
    queries: Vec<String>,
    next: u64,
}

impl Host {
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            queries: Vec::new(),
            next: 10,
        };
        broker::login(plugin, user, "invite", "c0ffee");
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
                assert_eq!(envelope.to, HOST, "a request to {}", envelope.to);
                assert_eq!(envelope.method, "query", "asked: {}", envelope.method);
                let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                self.queries
                    .push(String::from_utf8(a.request.body).unwrap());
                let answer = serde_json::json!({ "data": { "linkCard": {
                    "title": TITLE, "description": DESCRIPTION, "picture": PICTURE, "width": 1200, "height": 630
                } } })
                .to_string()
                .into_bytes();
                broker::reply(plugin, envelope.request, OK, psio::to_pssz(&answer));
            }
        }
        panic!("the plugin never came to rest");
    }

    fn link_card(&mut self, origin: &str, from: &str, id: u32) -> Result<LinkCard, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: "link_card".to_string(),
                body: psio::to_pssz(&(id,)),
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

/// Fault caught: the plugin writes words of its own, or mixes up which is
/// which, so the card the inviter sees is not what the link's page serves.
#[test]
fn the_card_is_the_services_answer_as_it_is() {
    let mut host = Host::start("sam42");
    assert_eq!(
        host.link_card("invite", "invite/view", 7),
        Ok(LinkCard {
            title: TITLE.into(),
            description: DESCRIPTION.into(),
            picture: PICTURE.into(),
            width: 1200,
            height: 630,
        })
    );
    // One query, of the invite asked about.
    assert_eq!(
        host.queries,
        ["query { linkCard(id: 7) { title description picture width height } }"]
    );
}

/// Fault caught: the method answers another app's plugin.
#[test]
fn the_card_is_for_the_invite_apps_own_view() {
    let mut host = Host::start("sam42");
    assert!(host.link_card("profiles", "profiles", 7).is_err());
    assert!(host.queries.is_empty(), "{:?}", host.queries);
}
