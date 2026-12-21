//! A tie's side as the plugin sends it, and the lists of what was extended
//! as it asks for them.
//!
//! Good will is an offer and an acceptance: `extend` sets the account's
//! whole side, WHAT IT ACCEPTS INCLUDED, as it was given (nothing is put
//! in its place), `set_aside` puts good will somebody extended aside, and
//! the three lists of what was extended are each asked by its own field
//! and read as the people are.
//!
//! A host is played here: what the node answers a query, and what becomes
//! of a submitted transaction, are the test's.
#![cfg(not(target_arch = "wasm32"))]

use favor_client_api::{self as api, api::args};
use favor_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::{self, api::args as asked};
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psibase_client_plugin::{kind, Connection, Error, Page};

const VIEW: &str = "favor/view";
const USD: u16 = 840;

#[derive(Default)]
struct Host {
    /// What becomes of the next transaction: applied, or this failure.
    refusal: Option<String>,
    /// Every action that was submitted.
    submitted: Vec<host::Action>,
    /// Every query the node was asked, as its text.
    queries: Vec<String>,
    next: u64,
}

/// A tie's row as the node answers it: what `peer` extends, and what the
/// account accepts of it.
fn row(peer: &str, they_extend: u64, you_accept: u64) -> String {
    format!(
        r#"{{"cursor":"c-{peer}","node":{{"peer":"{peer}","unit":{USD},"shownToYou":0,"shownByYou":0,"youExtend":0,"theyExtend":{they_extend},"youAccept":{you_accept},"theyAccept":9000000000000000,"canFlowToYou":0,"canFlowToThem":0,"yourFeePpm":0,"theirFeePpm":0,"yourForwarding":false,"theirForwarding":true}}}}"#
    )
}

impl Host {
    fn start() -> Host {
        broker::reset();
        let mut host = Host {
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, "alice", "favor", "c0ffee");
        host.serve(None);
        host
    }

    /// The node's answer: each list has one row, of a peer of its own.
    fn answer(&mut self, query: &str) -> Vec<u8> {
        self.queries.push(query.to_string());
        let rows = [
            ("offers", row("erin", 5000, 0)),
            ("offersFromOthers", row("frank", 900, 0)),
            ("putAside", row("gina", 100, 0)),
            ("people", row("bob", 10000, 2500)),
        ];
        let (field, row) = rows
            .iter()
            .find(|(field, _)| query.contains(&format!("{field}(")))
            .unwrap_or_else(|| panic!("the test's node has no answer to {query}"));
        format!(
            r#"{{"data":{{"{field}":{{"edges":[{row}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false,"startCursor":"","endCursor":""}}}}}}}}"#
        )
        .into_bytes()
    }

    /// Answers what the plugin asks of its host until it asks nothing
    /// more; gives the plugin's reply to `request`, if it came.
    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..5000 {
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
                assert_eq!(envelope.to, HOST, "asked of {}", envelope.to);
                let body = &envelope.body;
                let said = match envelope.method.as_str() {
                    "read" => {
                        let read = psio::from_pssz::<asked::read>(body).unwrap();
                        let query = String::from_utf8(read.request.body).unwrap();
                        Ok(psio::to_pssz(&Stamped {
                            body: self.answer(&query),
                            block: Some(Stamp {
                                number: 7,
                                id: String::new(),
                            }),
                        }))
                    }
                    "submit" => {
                        let submit = psio::from_pssz::<asked::submit>(body).unwrap();
                        self.submitted.extend(submit.actions);
                        match &self.refusal {
                            None => Ok(psio::to_pssz(&host::Applied {
                                id: "a3f1".into(),
                                block: None,
                            })),
                            Some(why) => Err(why.clone()),
                        }
                    }
                    other => panic!("the plugin asked its host for {other}"),
                };
                match said {
                    Ok(body) => broker::reply(plugin, envelope.request, OK, body),
                    Err(why) => broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&why)),
                }
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A call of the app's own view.
    fn call<R: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz>>(
        &mut self,
        method: &str,
        body: Vec<u8>,
    ) -> Result<R, Error> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: VIEW.to_string(),
                origin: Some("favor".to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(psio::from_pssz(&reply.body).unwrap())
        } else {
            Err(Error::new(psio::from_pssz::<String>(&reply.body).unwrap()))
        }
    }

    fn extend(&mut self, amount: u64, accept: u64) -> Result<api::Done, Error> {
        self.call(
            "extend",
            psio::to_pssz(&args::extend {
                peer: "bob".into(),
                unit: USD,
                amount,
                accept,
                fee_ppm: 100,
                forwarding: true,
            }),
        )
    }

    /// The last `set_line` that was submitted: what it extends and accepts.
    fn side_sent(&self) -> (String, u16, u64, u64, u32, bool) {
        let action = self.submitted.last().expect("an action");
        assert_eq!(action.method, "set_line");
        let sent = psio::from_pssz::<favor::action_structs::set_line>(&action.data).unwrap();
        (
            sent.peer.to_string(),
            sent.unit.0,
            sent.limit,
            sent.accept,
            sent.fee_ppm,
            sent.forwarding,
        )
    }
}

/// Fault caught: the plugin sends something of its own as what is
/// accepted (whatever is extended, or what the account extends) where the
/// person said an amount, or none.
#[test]
fn extend_sends_the_whole_side_with_what_is_accepted_as_it_was_given() {
    let mut host = Host::start();
    let done = host.extend(10_000, 2_500).unwrap();
    assert_eq!(
        host.side_sent(),
        ("bob".to_string(), USD, 10_000, 2_500, 100, true)
    );
    assert_eq!(
        done.text,
        "You extend @bob good will of 100.00 USD. You accept up to 25.00 USD of the good will @bob extends you."
    );
    // Whatever they extend, and none of it: each as it was said.
    let done = host.extend(10_000, api::ACCEPT_ALL).unwrap();
    assert_eq!(host.side_sent().3, favor::routing::MAX_AMOUNT);
    assert!(done
        .text
        .ends_with("You accept whatever good will @bob extends you."));
    let done = host.extend(0, 0).unwrap();
    assert_eq!((host.side_sent().2, host.side_sent().3), (0, 0));
    assert_eq!(
        done.text,
        "You extend @bob no good will in USD; what is on record between you stays. You accept none of the good will @bob extends you."
    );
    // More than an amount may be is refused here, and nothing is sent.
    let sent = host.submitted.len();
    let refused = host.extend(10_000, api::MAX_AMOUNT + 1).unwrap_err();
    assert_eq!(
        refused.text(),
        "That is more than Favor records as one amount."
    );
    assert_eq!(host.submitted.len(), sent);
}

#[test]
fn set_aside_sends_the_tie_and_says_what_was_done() {
    let mut host = Host::start();
    let aside = |host: &mut Host, peer: &str| -> Result<api::Done, Error> {
        host.call(
            "set_aside",
            psio::to_pssz(&args::set_aside {
                peer: peer.into(),
                unit: USD,
            }),
        )
    };
    let done = aside(&mut host, "bob").unwrap();
    let action = host.submitted.last().unwrap();
    assert_eq!(action.method, "set_aside");
    let sent = psio::from_pssz::<favor::action_structs::set_aside>(&action.data).unwrap();
    assert_eq!(
        (sent.peer.to_string(), sent.unit.0),
        ("bob".to_string(), USD)
    );
    assert_eq!(
        done.text,
        "Put aside: the good will @bob extends you in USD. Nothing of it is in effect, and @bob is told nothing."
    );
    // The chain's refusal is said as a person reads it.
    host.refusal = Some(format!("{}: {}", kind::CHAIN, favor::NOT_ASIDE));
    let refused = aside(&mut host, "bob").unwrap_err();
    assert!(
        refused.text().contains(
            "This is put aside only where you extend no good will on it and nothing stands between you."
        ),
        "{}",
        refused.text()
    );
    // Oneself: refused here, and nothing is sent.
    let sent = host.submitted.len();
    assert!(aside(&mut host, "alice").is_err());
    assert_eq!(host.submitted.len(), sent);
}

#[test]
fn each_list_of_what_was_extended_is_asked_by_its_own_field_and_read_as_the_people_are() {
    let mut host = Host::start();
    for (method, field, peer, extends) in [
        ("offers", "offers", "erin", 5000),
        ("offers_from_others", "offersFromOthers", "frank", 900),
        ("put_aside", "putAside", "gina", 100),
    ] {
        let page: Connection<api::Tie> = host
            .call(
                method,
                psio::to_pssz(&args::people {
                    page: Page::first(25),
                }),
            )
            .unwrap();
        let asked = host.queries.last().unwrap();
        assert!(
            asked.contains(&format!("{field}(first: 25)"))
                && asked.contains("youAccept theyAccept"),
            "{asked}"
        );
        assert_eq!(page.block, 7);
        let ties: Vec<_> = page
            .edges
            .iter()
            .map(|edge| {
                (
                    edge.node.peer.as_str(),
                    edge.node.they_extend,
                    edge.node.you_accept,
                    edge.node.they_accept,
                    edge.cursor.as_str(),
                )
            })
            .collect();
        assert_eq!(
            ties,
            [(
                peer,
                extends,
                0,
                api::ACCEPT_ALL,
                format!("c-{peer}").as_str()
            )]
        );
    }
    // The people, by theirs: what is accepted is read with the rest.
    let people: Connection<api::Tie> = host
        .call(
            "people",
            psio::to_pssz(&args::people {
                page: Page::first(25),
            }),
        )
        .unwrap();
    assert_eq!(
        (
            people.edges[0].node.peer.as_str(),
            people.edges[0].node.you_accept
        ),
        ("bob", 2_500)
    );
}
