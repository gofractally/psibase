//! The chain's time, with a host that is played here. The dock's plugin
//! follows the chain's head (`host::subscribe_head`) from its page's first
//! question on and asks the host for nothing else; it answers its OWN
//! page only; it says each later time to that page, once; and it keeps no
//! timer: a head stream that ends after it told of the head is asked for
//! again at once, one that ends having told nothing is asked for again
//! only when the page asks.
//!
//! The other callers here are made up: no app is named.

use home_client_plugin::__dispatcher as plugin;
use home_client_plugin::api::SERVICE;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::{self, api::args};
use psibase_client_plugin::rt::{self, testing as broker};

/// A block's time, in seconds since 1970.
const T: u32 = 1_766_000_000;

#[derive(Default)]
struct Played {
    /// The head streams the plugin asked the host for that are open: each
    /// request's number, the newest last.
    open: Vec<u64>,
    /// How many it ever asked for.
    subscribed: usize,
    /// What the plugin said to its page: each event's name and its time.
    said: Vec<(String, u32)>,
    next: u64,
}

fn view() -> String {
    format!("{SERVICE}/view")
}

impl Played {
    /// The plugin as new, with `user` signed in ("": nobody).
    fn start(user: &str) -> Played {
        broker::reset();
        let mut played = Played {
            next: 10,
            ..Played::default()
        };
        broker::login(plugin, user, SERVICE, "c0ffee");
        played.serve(None);
        played
    }

    /// Takes what the plugin sent until it rests. THE ONE THING IT MAY ASK
    /// is the chain's head, of the host: no pause, no query, no other
    /// plugin. A head stream is left open: the test says what comes of it.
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
                if envelope.to == VIEWS {
                    let (time,): (u32,) = psio::from_pssz(&envelope.body).unwrap();
                    self.said.push((envelope.method.clone(), time));
                    continue;
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                assert_eq!(
                    envelope.to, HOST,
                    "the dock's plugin asks nobody but the host here ({})",
                    envelope.method
                );
                assert_eq!(
                    envelope.method, "subscribe",
                    "the dock's plugin asks the host for the chain's head and nothing else"
                );
                let asked: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                assert_eq!(asked.request.content_type, host::HEAD);
                assert!(asked.request.body.is_empty());
                self.open.push(envelope.request);
                self.subscribed += 1;
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call_from(&mut self, from: &str, origin: &str) -> Result<Option<u32>, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: "chain_time".to_string(),
                body: psio::to_pssz(&()),
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        assert!(reply.method == OK || reply.method == ERROR);
        if reply.method == OK {
            Ok(psio::from_pssz(&reply.body).unwrap())
        } else {
            Err(String::from_utf8_lossy(&reply.body).to_string())
        }
    }

    /// `chain_time`, as the dock's own page asks it.
    fn time(&mut self) -> Option<u32> {
        self.call_from(&view(), SERVICE).unwrap()
    }

    /// The host tells of a block on the newest open head stream.
    fn block(&mut self, block: u32, time: Option<u32>) {
        let stream = *self.open.last().expect("an open head stream");
        broker::reply(
            plugin,
            stream,
            NEXT,
            psio::to_pssz(&host::Update {
                block,
                answer: None,
                events: Vec::new(),
                time,
            }),
        );
        self.serve(None);
    }

    /// The newest open head stream ends: with its reason, or with none.
    fn ends(&mut self, why: Option<&str>) {
        let stream = self.open.pop().expect("an open head stream");
        match why {
            Some(kind) => broker::reply(
                plugin,
                stream,
                ERROR,
                psio::to_pssz(&format!("{kind}: the stream ended")),
            ),
            None => broker::reply(plugin, stream, OK, Vec::new()),
        }
        self.serve(None);
    }
}

fn changed(time: u32) -> (String, u32) {
    ("chain_time_changed".to_string(), time)
}

#[test]
fn the_page_is_told_none_at_first_and_its_first_question_has_the_head_followed_once() {
    let mut played = Played::start("alice1");
    assert_eq!(
        played.subscribed, 0,
        "nothing is asked of the host before the page asks"
    );
    assert_eq!(played.time(), None);
    assert_eq!(played.subscribed, 1);
    assert_eq!(played.time(), None);
    assert_eq!(
        played.subscribed, 1,
        "asked again: the one stream is followed"
    );
    assert!(played.said.is_empty());
}

#[test]
fn a_blocks_time_is_said_to_the_page_once_and_answered_from_then_on_and_never_goes_back() {
    let mut played = Played::start("alice1");
    played.time();
    // The head as the host knows it at a connect: a block, and no time.
    played.block(40, None);
    assert!(played.said.is_empty());
    assert_eq!(played.time(), None);

    played.block(41, Some(T));
    assert_eq!(played.said, [changed(T)]);
    assert_eq!(played.time(), Some(T));

    // No time, the same time, an earlier one: nothing is said, and what
    // was known stands.
    played.block(42, None);
    assert_eq!(played.time(), Some(T));
    played.block(42, Some(T));
    played.block(39, Some(T - 3));
    assert_eq!(played.said, [changed(T)]);
    assert_eq!(played.time(), Some(T));

    played.block(43, Some(T + 1));
    assert_eq!(played.said, [changed(T), changed(T + 1)]);
    assert_eq!(played.time(), Some(T + 1));
    assert_eq!(played.subscribed, 1);
}

#[test]
fn no_other_caller_than_the_docks_own_page_and_none_has_the_head_followed() {
    let mut played = Played::start("alice1");
    for (from, origin) in [
        ("talk3", "talk3"),
        ("talk3/view", "talk3"),
        (view().as_str(), "talk3"),
        ("host", SERVICE),
    ] {
        let refused = played.call_from(from, origin).unwrap_err();
        assert!(refused.contains("own page"), "{from} {origin}: {refused}");
    }
    assert_eq!(played.subscribed, 0);
}

#[test]
fn another_caller_is_not_told_what_the_page_was_told() {
    let mut played = Played::start("alice1");
    played.time();
    played.block(41, Some(T));
    assert_eq!(played.time(), Some(T));
    for (from, origin) in [("talk3", "talk3"), ("talk3/view", "talk3")] {
        let refused = played.call_from(from, origin).unwrap_err();
        assert!(refused.contains("own page"), "{from} {origin}: {refused}");
    }
}

#[test]
fn nobody_signed_in_is_refused_and_the_head_is_not_followed() {
    let mut played = Played::start("");
    let refused = played.call_from(&view(), SERVICE).unwrap_err();
    assert!(refused.contains("not-signed-in"), "{refused}");
    assert_eq!(played.subscribed, 0);
}

/// A head stream ends after it told of the head: ONE new stream is asked
/// for at once (`serve` takes nothing else of the host: no pause), and the
/// page asked nothing for it.
fn ended_after_it_told(why: Option<&str>, first: Option<u32>) {
    let mut played = Played::start("alice1");
    played.time();
    played.block(41, first);
    played.ends(why);
    assert_eq!(played.subscribed, 2, "{why:?}");
    assert_eq!(played.open.len(), 1, "{why:?}");
    // What was known stands, and the new stream is the one heard.
    assert_eq!(played.time(), first, "{why:?}");
    assert_eq!(played.subscribed, 2, "{why:?}");
    played.block(44, Some(T + 3));
    assert_eq!(played.time(), Some(T + 3), "{why:?}");
    assert_eq!(played.said.last(), Some(&changed(T + 3)), "{why:?}");

    // The new stream told a block: when it ends, one more is asked for.
    // THAT ONE ENDS HAVING TOLD NOTHING: none is asked for, whatever the
    // streams before it told, until the page asks.
    played.ends(why);
    assert_eq!(played.subscribed, 3, "{why:?}");
    played.ends(why);
    assert_eq!(
        played.subscribed, 3,
        "{why:?}: a stream that told nothing is not asked for again, whatever one before it told"
    );
    assert!(played.open.is_empty());
    assert_eq!(played.time(), Some(T + 3), "{why:?}");
    assert_eq!(
        played.subscribed, 4,
        "{why:?}: the page's question follows the head anew"
    );
}

#[test]
fn a_head_stream_that_told_a_block_with_no_time_and_ended_is_asked_for_again_at_once() {
    // (Ended as a subscription of a node at its limit is: `no-place`.)
    ended_after_it_told(Some("no-place"), None);
}

#[test]
fn a_lost_head_stream_is_asked_for_again_at_once_and_the_time_known_stands() {
    ended_after_it_told(Some("lost"), Some(T));
}

#[test]
fn a_head_stream_that_ends_with_no_reason_is_asked_for_again_at_once() {
    ended_after_it_told(None, Some(T));
}

#[test]
fn a_head_stream_that_ends_having_told_nothing_is_not_asked_for_again_until_the_page_asks() {
    let mut played = Played::start("alice1");
    played.time();
    played.ends(Some("lost"));
    assert_eq!(
        played.subscribed, 1,
        "the plugin asks for no stream by itself"
    );
    assert!(played.open.is_empty());
    // THE PAGE'S NEXT QUESTION (it asks when its host says it is connected
    // again): the head is followed again, once.
    assert_eq!(played.time(), None);
    assert_eq!(played.subscribed, 2);
    assert_eq!(played.time(), None);
    assert_eq!(played.subscribed, 2);
    played.block(41, Some(T));
    assert_eq!(played.said, [changed(T)]);
    assert_eq!(played.time(), Some(T));
}
