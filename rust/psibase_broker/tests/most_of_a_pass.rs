//! THE MOST MESSAGES OF A KIND A MODULE IS HANDED IN ONE PASS
//! (`broker::MAX_IN_A_PASS`), on the real broker with played modules.
//!
//! A pass is one call of `Broker::pump`: the messages modules send each
//! other until every module waits for the client. The broker keeps two
//! counts an address, each with the one figure: what others BEGIN for it
//! (requests, notifications), and what ANSWERS its own calls (replies).
//! One more of what others begin is not delivered, and the module it was
//! for is not ended: a request is refused to its sender in words, a
//! notification is named in the log (only a module that sent it to itself
//! is ended). One more answer ends the module it was for. So a pass ends,
//! whatever modules send each other.
//!
//! WHAT FILLS THE COUNT OF ANSWERS is every answer the module is handed in
//! the pass, whatever its call was made for and however many answers one
//! call has. So other modules can fill it, and have the module ended, in
//! three ways:
//!   - by the requests they send it, where the module makes calls to serve
//!     a request (a call to another module, or a host call the broker
//!     answers itself inside the pass). A module that makes at most one
//!     such call for each request it serves, each answered once, and has
//!     no other call answered in that pass, is not ended by the requests it
//!     is sent. One that makes k such calls for each request can be ended
//!     by a sender of more than the figure / k requests in one pass, where
//!     the answers come in that pass (the case of the two calls,
//!     `served_with_two_calls`);
//!   - by the items of a stream: a module whose one call is answered with
//!     more than the figure of items in one pass is ended by the module it
//!     asked (the case of the items, `fed`);
//!   - by `held`, said once for each time a request comes to wait for a
//!     person's decision, to its requester and to the requester of each
//!     request above it that is not held already: a call can so have two
//!     answers in a pass, `held` and its answer (the cases of `held`:
//!     `refused_for_a_decision`, `held_anew`).

use psibase_broker::broker::MAX_IN_A_PASS;
use psibase_broker::{Broker, ModuleIo};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HELD, NEXT, OK, VIEWS};
use psibase_client_plugin::{CONTRACT, CONTRACT_STREAMS};
use std::cell::RefCell;
use std::rc::Rc;

const MOST: usize = MAX_IN_A_PASS as usize;

/// The log's line for a module that was ended.
fn stopped(address: &str) -> String {
    format!("{address} stopped: more than 4096 messages were for it in one pass")
}

/// What whoever waited for a module that was ended is told.
const ENDED: &str =
    "instance-ended: the module was stopped: more than 4096 messages were for it in one pass";

/// What the sender of a request for a module that had its most is told.
fn no_more(to: &str) -> String {
    format!("host: {to} takes no more requests in this pass: 4096 messages were for it")
}

/// The log's line for a notification that was not delivered.
fn not_delivered(from: &str, to: &str) -> String {
    format!("{from} to {to}: not delivered: 4096 messages were for {to} in this pass")
}

/// What a module was handed, for the test to read.
type Seen = Rc<RefCell<Vec<Envelope>>>;

/// A module played by a function: at each delivery the function is handed
/// the envelope and says what the module sends. What it is handed is kept.
struct Each {
    seen: Seen,
    play: Box<dyn FnMut(&Envelope) -> Vec<Envelope>>,
    /// The contract the module says it was built for.
    contract: u32,
}

impl ModuleIo for Each {
    fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        self.seen.borrow_mut().push(envelope.clone());
        let mut sent = (self.play)(envelope);
        for out in &mut sent {
            out.instance = envelope.instance;
        }
        Ok(sent)
    }

    fn contract(&self) -> u32 {
        self.contract
    }
}

fn each(play: impl FnMut(&Envelope) -> Vec<Envelope> + 'static) -> (Box<dyn ModuleIo>, Seen) {
    of_contract(CONTRACT, play)
}

/// The same, of the contract `contract`.
fn of_contract(
    contract: u32,
    play: impl FnMut(&Envelope) -> Vec<Envelope> + 'static,
) -> (Box<dyn ModuleIo>, Seen) {
    let seen = Seen::default();
    let module = Each {
        seen: seen.clone(),
        play: Box::new(play),
        contract,
    };
    (Box::new(module), seen)
}

/// A request (`number` is not 0) or a notification (0) for `to`.
fn message(to: &str, method: &str, number: u64) -> Envelope {
    Envelope {
        to: to.to_string(),
        method: method.to_string(),
        request: number,
        ..Envelope::default()
    }
}

/// A module that answers every request `ok` and sends nothing else; what
/// it is handed is kept in `seen`.
fn answering(seen: Seen) -> Box<dyn ModuleIo> {
    Box::new(Each {
        seen,
        play: Box::new(|e| match (e.request, e.in_reply_to) {
            (0, _) | (_, Some(_)) => vec![],
            (number, None) => vec![Envelope {
                in_reply_to: Some(number),
                method: OK.to_string(),
                ..Envelope::default()
            }],
        }),
        contract: CONTRACT,
    })
}

fn answers() -> (Box<dyn ModuleIo>, Seen) {
    let seen = Seen::default();
    (answering(seen.clone()), seen)
}

/// How many of what a module was handed carry `method`: a request or a
/// notification by that name, or an answer `ok` or `error`.
fn handed(seen: &Seen, method: &str) -> usize {
    seen.borrow().iter().filter(|e| e.method == method).count()
}

/// A failure's words.
fn words(body: &[u8]) -> String {
    psio::from_pssz::<String>(body).expect("a failure's words")
}

/// The words of each failure a module was handed, in the order they came.
fn failures(seen: &Seen) -> Vec<String> {
    seen.borrow()
        .iter()
        .filter(|e| e.in_reply_to.is_some() && e.method == ERROR)
        .map(|e| words(&e.body))
        .collect()
}

/// Every answer a module was handed to its request `number`: `ok`, or
/// `error` and the words.
fn answered(seen: &Seen, number: u64) -> Vec<(String, String)> {
    seen.borrow()
        .iter()
        .filter(|e| e.in_reply_to == Some(number))
        .map(|e| match e.method == ERROR {
            true => (e.method.clone(), words(&e.body)),
            false => (e.method.clone(), String::new()),
        })
        .collect()
}

/// What came out for whoever asked from outside any module: whom it is
/// for, the request it answers, and a failure's words.
fn outside(broker: &mut Broker) -> Vec<(String, Option<u64>, String)> {
    broker
        .take_outside()
        .into_iter()
        .filter(|out| out.method == ERROR)
        .map(|out| (out.to, out.in_reply_to, words(&out.body)))
        .collect()
}

/// The log's lines about a pass.
fn of_a_pass(broker: &Broker) -> Vec<String> {
    broker
        .log
        .iter()
        .filter(|line| line.ends_with(" pass"))
        .cloned()
        .collect()
}

/// The host hands `address` a message, which is of no pass, and one pass
/// runs.
fn poke(broker: &mut Broker, address: &str) {
    broker.notify(address, "poke", vec![]);
    broker.pump();
}

/// A MODULE THAT NOTIFIES ITSELF AT EACH DELIVERY: the pass ends. The
/// module was handed its most of its own notifications, exactly; the one
/// more is not delivered and the module is ended, in the log's two lines;
/// and whoever waited for an answer of its is told so.
#[test]
fn a_module_that_notifies_itself_at_each_delivery_is_handed_its_most_and_is_ended() {
    let mut broker = Broker::new("alice", "c");
    let (module, seen) = each(|e| match e.method.as_str() {
        "poke" | "again" => vec![message("loop", "again", 0)],
        _ => vec![],
    });
    assert!(broker.add_plugin("loop", module));
    let waits = broker.request_as("loop/view", "loop", "wait", vec![]);
    poke(&mut broker, "loop");
    assert_eq!(
        (
            handed(&seen, "again"),
            broker.has("loop"),
            of_a_pass(&broker),
            outside(&mut broker),
        ),
        (
            MOST,
            false,
            vec![not_delivered("loop", "loop"), stopped("loop")],
            vec![("loop/view".to_string(), Some(waits), ENDED.to_string())],
        )
    );
}

/// A plugin that its own view starts (the view's notification is the
/// plugin's first message of the pass) sends another app's plugin `n`
/// requests in that one delivery. What became of the two: the requests the
/// callee was handed and whether it lives; the failures and the answers
/// the caller was handed and whether it lives; the log's lines.
fn asked_at_once(n: usize) -> (usize, bool, Vec<String>, usize, bool, Vec<String>) {
    let mut broker = Broker::new("alice", "c");
    let (callee, callee_seen) = answers();
    let (caller, caller_seen) = each(move |e| match e.method.as_str() {
        "go" => (1..=n as u64)
            .map(|number| message("tools", "work", number))
            .collect(),
        _ => vec![],
    });
    let (view, _) = each(|e| match e.method.as_str() {
        "poke" => vec![message("shop", "go", 0)],
        _ => vec![],
    });
    assert!(broker.add_plugin("tools", callee));
    assert!(broker.add_plugin("shop", caller));
    assert!(broker.add_view("shop", view));
    poke(&mut broker, "shop/view");
    (
        handed(&callee_seen, "work"),
        broker.has("tools"),
        failures(&caller_seen),
        handed(&caller_seen, OK),
        broker.has("shop"),
        of_a_pass(&broker),
    )
}

/// MORE REQUESTS THAN THE MOST, SENT A MODULE IN ONE DELIVERY: the module
/// is handed its most and lives, and each request over is refused to its
/// sender in words. THE SENDER'S OWN COUNT is the answers to its calls,
/// the refusals among them; the message that started it is another's and
/// is not of that count. With as many calls as the most it is handed every
/// answer and lives; with more, the answer that would be one more ends it.
#[test]
fn of_more_requests_than_the_most_in_one_delivery_those_over_are_refused_to_their_sender_and_the_callee_lives(
) {
    assert_eq!(
        [MOST - 1, MOST, MOST + 1, MOST + 3].map(asked_at_once),
        [
            // One call under the most, and the most: every one is handed
            // on and answered, and the caller is handed every answer.
            (MOST - 1, true, vec![], MOST - 1, true, vec![]),
            (MOST, true, vec![], MOST, true, vec![]),
            // One over the callee's most: one refusal, then answers up to
            // the caller's most, and the last answer is one more for it.
            (
                MOST,
                true,
                vec![no_more("tools")],
                MOST - 1,
                false,
                vec![stopped("shop")]
            ),
            // Three over: three refusals, then answers up to the caller's
            // most, and the next answer ends it.
            (
                MOST,
                true,
                vec![no_more("tools"); 3],
                MOST - 3,
                false,
                vec![stopped("shop")]
            ),
        ]
    );
}

/// A plugin the host starts asks another app's plugin one call at a time,
/// the next when the last is answered, `n` calls in all. What became of
/// the two: the requests the callee was handed and whether it lives; the
/// answers and the failures the caller was handed and whether it lives;
/// the log's lines.
fn asked_in_turn(n: u64) -> (usize, bool, usize, Vec<String>, bool, Vec<String>) {
    let mut broker = Broker::new("alice", "c");
    let (callee, callee_seen) = answers();
    let (caller, caller_seen) = each(move |e| {
        let next = match (e.method.as_str(), e.in_reply_to) {
            ("poke", None) => 1,
            (OK, Some(answered)) => answered + 1,
            _ => return vec![],
        };
        match next > n {
            true => vec![],
            false => vec![message("tools", "work", next)],
        }
    });
    assert!(broker.add_plugin("tools", callee));
    assert!(broker.add_plugin("shop", caller));
    poke(&mut broker, "shop");
    (
        handed(&callee_seen, "work"),
        broker.has("tools"),
        handed(&caller_seen, OK),
        failures(&caller_seen),
        broker.has("shop"),
        of_a_pass(&broker),
    )
}

/// A CALLER THAT AWAITS EACH CALL makes the most of them in one pass,
/// exactly: each is answered. One more call is refused, and that refusal
/// is one more answer to a call of the caller's own: THE CALLER is ended,
/// and the callee lives.
#[test]
fn a_caller_that_awaits_each_call_makes_its_most_in_one_pass_and_one_more_ends_the_caller_not_the_callee(
) {
    assert_eq!(
        [MOST as u64, MOST as u64 + 1].map(asked_in_turn),
        [
            (MOST, true, MOST, vec![], true, vec![]),
            (MOST, true, MOST, vec![], false, vec![stopped("shop")]),
        ]
    );
}

/// What became of two plugins that ask each other, `ping` and `pong`, each
/// in that order of the two: the requests it was handed, the failures it
/// was handed, whether it lives; then the log's lines, what came out for
/// the views that waited for them (whose, whether it answers what that
/// view asked, the words), and the requests left open.
type AskedEachOther = (
    (usize, usize),
    (Vec<String>, Vec<String>),
    (bool, bool),
    Vec<String>,
    Vec<(String, bool, String)>,
    usize,
);

/// Two plugins, each with a view outside the broker that waits for an
/// answer of its. Each asks the other when the host hands it a message
/// and at each request of the other's; where `at_each_failure` holds, at
/// each failure it is handed too. The host starts `ping`, and one pass
/// runs.
fn asked_each_other(at_each_failure: bool) -> AskedEachOther {
    let mut broker = Broker::new("alice", "c");
    let asks = |other: &'static str| {
        let mut number = 0;
        each(move |e| match (e.method.as_str(), e.in_reply_to) {
            ("poke", None) | ("ask", None) => {
                number += 1;
                vec![message(other, "ask", number)]
            }
            (ERROR, Some(_)) if at_each_failure => {
                number += 1;
                vec![message(other, "ask", number)]
            }
            _ => vec![],
        })
    };
    let ((ping, ping_seen), (pong, pong_seen)) = (asks("pong"), asks("ping"));
    assert!(broker.add_plugin("ping", ping));
    assert!(broker.add_plugin("pong", pong));
    let waits = [
        (
            "ping/view",
            broker.request_as("ping/view", "ping", "wait", vec![]),
        ),
        (
            "pong/view",
            broker.request_as("pong/view", "pong", "wait", vec![]),
        ),
    ];
    poke(&mut broker, "ping");
    (
        (handed(&ping_seen, "ask"), handed(&pong_seen, "ask")),
        (failures(&ping_seen), failures(&pong_seen)),
        (broker.has("ping"), broker.has("pong")),
        of_a_pass(&broker),
        outside(&mut broker)
            .into_iter()
            .map(|(to, answers, words)| {
                let its_own = waits
                    .iter()
                    .any(|(view, asked)| *view == to && answers == Some(*asked));
                (to, its_own, words)
            })
            .collect(),
        broker.open_requests(),
    )
}

/// TWO MODULES THAT ASK EACH OTHER AT EACH REQUEST: the pass ends, and
/// NOBODY IS ENDED. Each is handed its most of the other's requests; the
/// next request is refused to its sender in words, which asks no more.
/// What each asked the other stays open, and so does what their views
/// asked them.
///
/// WHERE EACH ASKS AGAIN AT EVERY FAILURE TOO, both are ended, each by the
/// answers to its own calls. The one whose request was refused first is
/// handed its most of refusals, and the next ends it. The failure of each
/// thing the other had asked it is an answer for the other, which asks
/// again at each: the first of those is refused (a module ended for the
/// pass is not started again in it), and that refusal is one more for the
/// other, which is ended too. Whoever waited for either is told, in that
/// order, and nothing is left open.
#[test]
fn two_modules_that_ask_each_other_are_cut_at_the_most_and_live_and_asking_again_at_each_refusal_ends_both(
) {
    assert_eq!(
        [false, true].map(asked_each_other),
        [
            (
                (MOST, MOST),
                (vec![no_more("pong")], vec![]),
                (true, true),
                vec![],
                vec![],
                2 * MOST + 2,
            ),
            (
                (MOST, MOST),
                (vec![no_more("pong"); MOST], vec![ENDED.to_string(); MOST]),
                (false, false),
                vec![stopped("ping"), stopped("pong")],
                vec![
                    ("ping/view".to_string(), true, ENDED.to_string()),
                    ("pong/view".to_string(), true, ENDED.to_string()),
                ],
                0,
            ),
        ]
    );
}

/// A THIRD MODULE'S REQUEST FOR A MODULE THAT HAD ITS MOST IN THIS PASS is
/// refused in words, once, and nobody is ended. In the next pass the third
/// module asks again and is answered.
#[test]
fn a_third_modules_request_for_a_module_that_had_its_most_is_refused_once_and_is_answered_in_the_next_pass(
) {
    let mut broker = Broker::new("alice", "c");
    let (callee, callee_seen) = answers();
    let (caller, caller_seen) = each(|e| match e.method.as_str() {
        "poke" => (1..=MOST as u64)
            .map(|number| message("tools", "work", number))
            .collect(),
        _ => vec![],
    });
    let mut number = 0;
    let (third, third_seen) = each(move |e| match e.method.as_str() {
        "poke" => {
            number += 1;
            vec![message("tools", "work", number)]
        }
        _ => vec![],
    });
    assert!(broker.add_plugin("tools", callee));
    assert!(broker.add_plugin("shop", caller));
    assert!(broker.add_plugin("bank", third));
    // One pass: the caller's requests, and after them the third module's.
    broker.notify("shop", "poke", vec![]);
    broker.notify("bank", "poke", vec![]);
    broker.pump();
    let in_the_pass = (
        answered(&third_seen, 1),
        handed(&callee_seen, "work"),
        handed(&caller_seen, OK),
    );
    poke(&mut broker, "bank");
    assert_eq!(
        (
            in_the_pass,
            answered(&third_seen, 2),
            handed(&callee_seen, "work"),
            (broker.has("tools"), broker.has("shop"), broker.has("bank")),
            of_a_pass(&broker),
        ),
        (
            (vec![(ERROR.to_string(), no_more("tools"))], MOST, MOST),
            vec![(OK.to_string(), String::new())],
            MOST + 1,
            (true, true, true),
            vec![],
        )
    );
}

/// THE COUNT BEGINS AGAIN WITH EACH PASS: a module that is sent its most of
/// requests in one pass, and its most again in the next, is handed and
/// answers them all, and so is their sender handed every answer.
#[test]
fn the_count_begins_again_with_each_pass() {
    let mut broker = Broker::new("alice", "c");
    let (callee, callee_seen) = answers();
    let mut number = 0;
    let (caller, caller_seen) = each(move |e| match e.method.as_str() {
        "poke" => (0..MOST)
            .map(|_| {
                number += 1;
                message("tools", "work", number)
            })
            .collect(),
        _ => vec![],
    });
    assert!(broker.add_plugin("tools", callee));
    assert!(broker.add_plugin("shop", caller));
    poke(&mut broker, "shop");
    poke(&mut broker, "shop");
    assert_eq!(
        (
            handed(&callee_seen, "work"),
            handed(&caller_seen, OK),
            failures(&caller_seen),
            (broker.has("tools"), broker.has("shop")),
            of_a_pass(&broker),
        ),
        (2 * MOST, 2 * MOST, vec![], (true, true), vec![])
    );
}

/// A VIEW AND ITS PLUGIN THAT NOTIFY EACH OTHER AT EACH DELIVERY are cut at
/// the most: each is handed its own most (the count is by address, and an
/// app's plugin and its view are two), the view's one more for the plugin
/// is not delivered and the log says so with both addresses, and both
/// live.
#[test]
fn a_view_and_its_plugin_that_notify_each_other_are_cut_at_the_most_and_both_live() {
    let mut broker = Broker::new("alice", "c");
    let (plugin, plugin_seen) = each(|e| match e.method.as_str() {
        "ping" => vec![message(VIEWS, "pong", 0)],
        _ => vec![],
    });
    let (view, view_seen) = each(|e| match e.method.as_str() {
        "poke" | "pong" => vec![message("shop", "ping", 0)],
        _ => vec![],
    });
    assert!(broker.add_plugin("shop", plugin));
    assert!(broker.add_view("shop", view));
    poke(&mut broker, "shop/view");
    assert_eq!(
        (
            handed(&plugin_seen, "ping"),
            handed(&view_seen, "pong"),
            of_a_pass(&broker),
            (broker.has("shop"), broker.has("shop/view")),
        ),
        (
            MOST,
            MOST,
            vec![not_delivered("shop/view", "shop")],
            (true, true),
        )
    );
}

/// A plugin of the contract that carries streams answers the one request
/// `feed` with `n` items and no end. Who asked it: a member of the broker
/// (another app's plugin, or the app's own view), started by the host; or,
/// with no asker named, the app's view run outside the broker. What became
/// of it: the items the asker was handed, or that came out for it; whether
/// it lives, where it is a member; for each request the plugin was told is
/// nobody's any more, whether that is the request it was handed; and the
/// log's lines.
fn fed(asker: Option<&'static str>, n: usize) -> (usize, Option<bool>, Vec<bool>, Vec<String>) {
    let mut broker = Broker::new("alice", "c");
    let (feeder, feeder_seen) = of_contract(CONTRACT_STREAMS, move |e| {
        match (e.method.as_str(), e.request) {
            ("feed", number) if number != 0 => (0..n)
                .map(|_| Envelope {
                    in_reply_to: Some(number),
                    method: NEXT.to_string(),
                    ..Envelope::default()
                })
                .collect(),
            _ => vec![],
        }
    });
    assert!(broker.add_plugin("tools", feeder));
    let (items, lives) = match asker {
        Some(address) => {
            let (module, seen) = of_contract(CONTRACT_STREAMS, |e| match e.method.as_str() {
                "poke" => vec![message("tools", "feed", 1)],
                _ => vec![],
            });
            assert!(match address.strip_suffix("/view") {
                Some(app) => broker.add_view(app, module),
                None => broker.add_plugin(address, module),
            });
            poke(&mut broker, address);
            (handed(&seen, NEXT), Some(broker.has(address)))
        }
        None => {
            broker.request_as("tools/view", "tools", "feed", vec![]);
            broker.pump();
            let out = broker.take_outside();
            (out.iter().filter(|o| o.method == NEXT).count(), None)
        }
    };
    let seen = feeder_seen.borrow();
    let fed_as = seen
        .iter()
        .find(|e| e.method == "feed")
        .map(|e| e.request)
        .expect("the plugin was handed the request");
    let told = seen
        .iter()
        .filter(|e| e.method == CANCEL)
        .map(|e| psio::from_pssz::<u64>(&e.body).ok() == Some(fed_as))
        .collect();
    (items, lives, told, of_a_pass(&broker))
}

/// AN ITEM OF A STREAM IS AN ANSWER TO THE ASKER'S OWN CALL: one more for
/// a module that had its most of answers ends that module, be it another
/// app's plugin or the app's own view. The plugin that served the stream
/// is told that the request is nobody's any more, and the log has the
/// line. At its most the module lives and was handed every item. AN ASKER
/// OUTSIDE THE BROKER IS NO MEMBER and is counted nowhere: every item
/// comes out for it, and nobody is ended.
#[test]
fn an_item_of_a_stream_that_is_one_more_ends_the_member_it_is_for_and_an_asker_outside_is_handed_every_item(
) {
    assert_eq!(
        [
            fed(Some("shop"), MOST),
            fed(Some("shop"), MOST + 1),
            fed(Some("tools/view"), MOST + 1),
            fed(None, MOST + 1),
        ],
        [
            (MOST, Some(true), vec![], vec![]),
            (MOST, Some(false), vec![true], vec![stopped("shop")]),
            (MOST, Some(false), vec![true], vec![stopped("tools/view")]),
            (MOST + 1, None, vec![], vec![]),
        ]
    );
}

/// A MODULE THAT WAS STOPPED FOR A PASS IS NOT STARTED AGAIN IN THAT PASS,
/// where the host starts a plugin when it is addressed and none runs. It
/// is ended by the answers to its own calls, while others began one thing
/// for it. In that pass a request for it is refused in the words of one
/// more, a notification for it is not delivered and the log says so, and
/// nothing is loaded. Its own view, which waited for an answer of its, is
/// told that it was stopped. In the next pass a request for it starts it:
/// it is handed its login and the request, and answers.
#[test]
fn a_module_that_was_stopped_for_a_pass_is_not_started_again_in_that_pass() {
    let mut broker = Broker::new("alice", "c");
    let (callee, _) = answers();
    // One request more than the callee's most: a refusal, then answers up
    // to its own most, and the next answer ends it.
    let (caller, _) = each(|e| match e.method.as_str() {
        "poke" => (1..=MOST as u64 + 1)
            .map(|number| message("tools", "work", number))
            .collect(),
        _ => vec![],
    });
    // The caller's own view asks it something it does not answer, and at
    // the failure of that (the caller is ended) sends it a notification.
    let (view, view_seen) = each(|e| match (e.method.as_str(), e.in_reply_to) {
        ("poke", None) => vec![message("shop", "ask", 1)],
        (ERROR, Some(1)) => vec![message("shop", "note", 0)],
        _ => vec![],
    });
    // The third module asks the callee, which has had its most by then;
    // at that refusal (the caller is ended by the time its message is
    // carried) it asks the caller; and it asks the caller again when the
    // host next hands it a message.
    let mut pokes = 0;
    let (third, third_seen) = each(move |e| match (e.method.as_str(), e.in_reply_to) {
        ("poke", None) => {
            pokes += 1;
            match pokes {
                1 => vec![message("tools", "work", 1)],
                _ => vec![message("shop", "hello", 3)],
            }
        }
        (ERROR, Some(1)) => vec![message("shop", "hello", 2)],
        _ => vec![],
    });
    assert!(broker.add_plugin("tools", callee));
    assert!(broker.add_plugin("shop", caller));
    assert!(broker.add_view("shop", view));
    assert!(broker.add_plugin("bank", third));
    // The host starts the caller's plugin anew when it is addressed and
    // none runs: the new start answers what it is asked.
    let (loads, started_seen) = (Rc::new(RefCell::new(0)), Seen::default());
    let (count, seen) = (loads.clone(), started_seen.clone());
    broker.set_loader(Box::new(move |app| {
        anyhow::ensure!(app == "shop", "{app} has no client plugin");
        *count.borrow_mut() += 1;
        Ok(answering(seen.clone()))
    }));
    broker.notify("shop", "poke", vec![]);
    broker.notify("bank", "poke", vec![]);
    broker.notify("shop/view", "poke", vec![]);
    broker.pump();
    let in_the_pass = (
        *loads.borrow(),
        broker.has("shop"),
        answered(&third_seen, 2),
        answered(&view_seen, 1),
        of_a_pass(&broker),
    );
    poke(&mut broker, "bank");
    assert_eq!(
        (
            in_the_pass,
            *loads.borrow(),
            broker.has("shop"),
            answered(&third_seen, 3),
            started_seen
                .borrow()
                .iter()
                .map(|e| e.method.clone())
                .collect::<Vec<_>>(),
        ),
        (
            (
                0,
                false,
                vec![(ERROR.to_string(), no_more("shop"))],
                vec![(ERROR.to_string(), ENDED.to_string())],
                vec![stopped("shop"), not_delivered("shop/view", "shop")],
            ),
            1,
            true,
            vec![(OK.to_string(), String::new())],
            vec!["login".to_string(), "hello".to_string()],
        )
    );
}

/// A plugin (`shop`) asks a third plugin (`bank`) one call. Before the
/// answer comes, in the same pass, it is sent `n` messages: requests by
/// another app's plugin (`tools`), each of which it answers; or
/// notifications by its own app's view (a plugin's notification for
/// another app's plugin is never delivered). What became of the plugin:
/// how many of them it was handed, every answer it was handed to its own
/// call, whether it lives. Of the sender: the failures it was handed, the
/// answers `ok` it was handed, whether it lives. And the log's lines.
fn sent_while_it_waits(
    requests: bool,
    n: usize,
) -> (
    usize,
    Vec<(String, String)>,
    bool,
    Vec<String>,
    usize,
    bool,
    Vec<String>,
) {
    let mut broker = Broker::new("alice", "c");
    let (bank, _) = answers();
    let (plugin, plugin_seen) = each(|e| match (e.method.as_str(), e.request, e.in_reply_to) {
        ("poke", _, None) => vec![message("bank", "ask", 1)],
        ("work", number, None) if number != 0 => vec![Envelope {
            in_reply_to: Some(number),
            method: OK.to_string(),
            ..Envelope::default()
        }],
        _ => vec![],
    });
    let (sent, sender_address) = match requests {
        true => ("work", "tools"),
        false => ("note", "shop/view"),
    };
    let (sender, sender_seen) = each(move |e| match e.method.as_str() {
        "poke" => (1..=n as u64)
            .map(|number| message("shop", sent, if requests { number } else { 0 }))
            .collect(),
        _ => vec![],
    });
    assert!(broker.add_plugin("bank", bank));
    assert!(broker.add_plugin("shop", plugin));
    assert!(match requests {
        true => broker.add_plugin("tools", sender),
        false => broker.add_view("shop", sender),
    });
    // One pass: the plugin's own call first, then what it is sent.
    broker.notify("shop", "poke", vec![]);
    broker.notify(sender_address, "poke", vec![]);
    broker.pump();
    (
        handed(&plugin_seen, sent),
        answered(&plugin_seen, 1),
        broker.has("shop"),
        failures(&sender_seen),
        handed(&sender_seen, OK),
        broker.has(sender_address),
        of_a_pass(&broker),
    )
}

/// PAST ITS MOST OF WHAT OTHERS BEGIN FOR IT A PLUGIN IS NOT ENDED (it
/// makes no call for what it is sent here; where it does, the answers are
/// of its other count: the case of the two calls, `served_with_two_calls`).
/// Its own app's view sends it its most of notifications in one pass while
/// it waits for the answer to a call of its own: it is handed them all, it
/// is handed the answer in the same pass, and it lives. One notification
/// more is not delivered and the log says so; the plugin is handed its
/// answer and lives all the same.
#[test]
fn a_plugin_sent_its_most_of_notifications_while_it_waits_is_handed_the_answer_it_is_owed_and_lives(
) {
    let answer = vec![(OK.to_string(), String::new())];
    assert_eq!(
        [MOST, MOST + 1].map(|n| sent_while_it_waits(false, n)),
        [
            (MOST, answer.clone(), true, vec![], 0, true, vec![]),
            (
                MOST,
                answer,
                true,
                vec![],
                0,
                true,
                vec![not_delivered("shop/view", "shop")]
            ),
        ]
    );
}

/// THE SAME FOR REQUESTS BY ANOTHER APP'S PLUGIN: the plugin is handed its
/// most of them and answers each, it is handed the answer it is owed in
/// the same pass, and it lives. The sender's one request more is refused
/// to the sender in words, and the plugin lives. THE SENDER'S OWN COUNT is
/// the answers to its calls: at its most of answers it lives; the refusal
/// and an answer to each of the others are one more than its most, and the
/// last of them ends it.
#[test]
fn a_plugin_sent_its_most_of_requests_while_it_waits_is_handed_the_answer_it_is_owed_and_lives_and_one_more_is_refused_to_its_sender(
) {
    let answer = vec![(OK.to_string(), String::new())];
    assert_eq!(
        [MOST, MOST + 1].map(|n| sent_while_it_waits(true, n)),
        [
            (MOST, answer.clone(), true, vec![], MOST, true, vec![]),
            (
                MOST,
                answer,
                true,
                vec![no_more("shop")],
                MOST - 1,
                false,
                vec![stopped("tools")]
            ),
        ]
    );
}

/// A plugin (`shop`) makes TWO calls for each request it serves, one to
/// each of two other plugins (`bank`, `mint`), and answers the request
/// when both have answered. Another app's plugin (`tools`) sends it `n`
/// requests in one pass: all in one delivery, or (`in_turn`) the next when
/// the last is answered. What became of the plugin: the requests it was
/// handed, the answers it was handed to its own calls, whether it lives.
/// Of the sender: the answers `ok` and the failures it was handed. And the
/// log's lines.
fn served_with_two_calls(
    in_turn: bool,
    n: u64,
) -> (usize, usize, bool, usize, Vec<String>, Vec<String>) {
    let mut broker = Broker::new("alice", "c");
    let ((bank, _), (mint, _)) = (answers(), answers());
    // The plugin numbers its own calls from 1: the two for the request it
    // is handed `i`th are 2i - 1 and 2i. For each request it serves it
    // keeps the number the request came under and how many of its two
    // calls were answered.
    let mut serving: Vec<(u64, u8)> = Vec::new();
    let (plugin, plugin_seen) =
        each(
            move |e| match (e.method.as_str(), e.request, e.in_reply_to) {
                ("work", number, None) if number != 0 => {
                    serving.push((number, 0));
                    let call = 2 * serving.len() as u64;
                    vec![
                        message("bank", "ask", call - 1),
                        message("mint", "ask", call),
                    ]
                }
                (OK, _, Some(call)) => {
                    let served = &mut serving[(call as usize - 1) / 2];
                    served.1 += 1;
                    match served.1 {
                        2 => vec![Envelope {
                            in_reply_to: Some(served.0),
                            method: OK.to_string(),
                            ..Envelope::default()
                        }],
                        _ => vec![],
                    }
                }
                _ => vec![],
            },
        );
    let (sender, sender_seen) = each(move |e| {
        let (first, last) = match (e.method.as_str(), e.in_reply_to, in_turn) {
            ("poke", None, false) => (1, n),
            ("poke", None, true) => (1, 1),
            (OK, Some(answered), true) => (answered + 1, answered + 1),
            _ => return vec![],
        };
        (first..=last.min(n))
            .map(|number| message("shop", "work", number))
            .collect()
    });
    assert!(broker.add_plugin("bank", bank));
    assert!(broker.add_plugin("mint", mint));
    assert!(broker.add_plugin("shop", plugin));
    assert!(broker.add_plugin("tools", sender));
    poke(&mut broker, "tools");
    let answers_handed = plugin_seen
        .borrow()
        .iter()
        .filter(|e| e.in_reply_to.is_some())
        .count();
    (
        handed(&plugin_seen, "work"),
        answers_handed,
        broker.has("shop"),
        handed(&sender_seen, OK),
        failures(&sender_seen),
        of_a_pass(&broker),
    )
}

/// THE ANSWERS TO THE CALLS A PLUGIN MAKES TO SERVE A REQUEST ARE OF ITS
/// OWN COUNT, so the requests another sends it can have it ended. A plugin
/// that makes two calls for each request it serves is sent HALF the most
/// of requests in one pass: it is handed every answer, its most exactly,
/// serves them all and lives. With ONE REQUEST MORE the first answer for
/// it is one more answer than the most: the plugin is ended. Where the
/// requests came in one delivery, every one of them fails (the answers to
/// those it had finished were not carried yet); where each came when the
/// last was answered, half the most were served and the one more fails.
#[test]
fn a_plugin_that_makes_two_calls_for_each_request_it_serves_is_ended_by_their_answers_past_half_the_most_of_requests(
) {
    let half = MOST / 2;
    assert_eq!(
        [
            (false, half),
            (false, half + 1),
            (true, half),
            (true, half + 1)
        ]
        .map(|(in_turn, n)| served_with_two_calls(in_turn, n as u64)),
        [
            (half, MOST, true, half, vec![], vec![]),
            (
                half + 1,
                MOST,
                false,
                0,
                vec![ENDED.to_string(); half + 1],
                vec![stopped("shop")]
            ),
            (half, MOST, true, half, vec![], vec![]),
            (
                half + 1,
                MOST,
                false,
                half,
                vec![ENDED.to_string()],
                vec![stopped("shop")]
            ),
        ]
    );
}

/// What a plugin sends the host to have its own app's view presented for
/// the decision `decision`, while it serves the request `serving`.
fn present(decision: &str, serving: u64) -> Envelope {
    Envelope {
        body: psio::to_pssz(&("request".to_string(), decision.to_string())),
        on_behalf_of: Some(serving),
        ..message("host", "present", serving)
    }
}

/// A plugin's refusal of the request `number`: the person has to decide
/// first, in `app`'s view, under `decision`.
fn needs_user(app: &str, decision: &str, number: u64) -> Envelope {
    Envelope {
        in_reply_to: Some(number),
        method: ERROR.to_string(),
        body: psio::to_pssz(&format!("needs-user: {app} {decision}: decide in its view")),
        ..Envelope::default()
    }
}

/// What a plugin sends the host when the decision `decision` is made.
fn dismiss(decision: &str) -> Envelope {
    Envelope {
        body: psio::to_pssz(&(decision.to_string(),)),
        ..message("host", "dismiss", 0)
    }
}

/// An app's view asks its plugin (`shop`), which asks another app's plugin
/// (`bank`) for it. `bank` has its own view presented for the decision and
/// refuses the one request `n` times, in one delivery. What became of the
/// two requesters above it, the plugin and the view: how often each was
/// told `held`, whether each lives; and the log's lines.
fn refused_for_a_decision(n: usize) -> ((usize, usize), (bool, bool), Vec<String>) {
    let mut broker = Broker::new("alice", "c");
    let (view, view_seen) = each(|e| match e.method.as_str() {
        "poke" => vec![message("shop", "buy", 1)],
        _ => vec![],
    });
    let (shop, shop_seen) = each(|e| match (e.method.as_str(), e.request) {
        ("buy", number) if number != 0 => vec![Envelope {
            on_behalf_of: Some(number),
            ..message("bank", "pay", 1)
        }],
        _ => vec![],
    });
    let (bank, _) = each(move |e| match (e.method.as_str(), e.request) {
        ("pay", number) if number != 0 => std::iter::once(present("r1", number))
            .chain((0..n).map(|_| needs_user("bank", "r1", number)))
            .collect(),
        _ => vec![],
    });
    assert!(broker.add_plugin("bank", bank));
    assert!(broker.add_plugin("shop", shop));
    assert!(broker.add_view("shop", view));
    poke(&mut broker, "shop/view");
    (
        (handed(&shop_seen, HELD), handed(&view_seen, HELD)),
        (broker.has("shop"), broker.has("shop/view")),
        of_a_pass(&broker),
    )
}

/// `held` IS SAID ONCE WHILE A REQUEST WAITS, however often its callee
/// refuses it for the decision: refused once, and refused one more time
/// than the most in one pass, each requester above is told `held` once,
/// and nobody is ended.
#[test]
fn a_request_refused_for_a_decision_more_often_than_the_most_has_each_requester_told_held_once() {
    assert_eq!(
        [1, MOST + 1].map(refused_for_a_decision),
        [
            ((1, 1), (true, true), vec![]),
            ((1, 1), (true, true), vec![])
        ]
    );
}

/// An app's view asks its plugin (`shop`), which makes two calls for that
/// one request, the second when the first is answered, to two other apps'
/// plugins (`bank`, then `mint`). Each has its own view presented for a
/// decision and refuses. When the host pokes it, `bank` says its decision
/// is made and answers the request it is handed once more. How often the
/// plugin and the view were told `held`: after the first pass, and after
/// the pass in which `bank` answers and `mint` refuses.
fn held_anew() -> ((usize, usize), (usize, usize)) {
    let mut broker = Broker::new("alice", "c");
    let (view, view_seen) = each(|e| match e.method.as_str() {
        "poke" => vec![message("shop", "buy", 1)],
        _ => vec![],
    });
    let mut serving = 0;
    let (shop, shop_seen) = each(
        move |e| match (e.method.as_str(), e.request, e.in_reply_to) {
            ("buy", number, None) if number != 0 => {
                serving = number;
                vec![Envelope {
                    on_behalf_of: Some(serving),
                    ..message("bank", "pay", 1)
                }]
            }
            (OK, _, Some(1)) => vec![Envelope {
                on_behalf_of: Some(serving),
                ..message("mint", "coin", 2)
            }],
            _ => vec![],
        },
    );
    let mut asked = false;
    let (bank, _) = each(move |e| match (e.method.as_str(), e.request) {
        ("poke", _) => vec![dismiss("r1")],
        ("pay", number) if number != 0 && !asked => {
            asked = true;
            vec![present("r1", number), needs_user("bank", "r1", number)]
        }
        ("pay", number) if number != 0 => vec![Envelope {
            in_reply_to: Some(number),
            method: OK.to_string(),
            ..Envelope::default()
        }],
        _ => vec![],
    });
    let (mint, _) = each(|e| match (e.method.as_str(), e.request) {
        ("coin", number) if number != 0 => {
            vec![present("r2", number), needs_user("mint", "r2", number)]
        }
        _ => vec![],
    });
    assert!(broker.add_plugin("bank", bank));
    assert!(broker.add_plugin("mint", mint));
    assert!(broker.add_plugin("shop", shop));
    assert!(broker.add_view("shop", view));
    let told = || (handed(&shop_seen, HELD), handed(&view_seen, HELD));
    poke(&mut broker, "shop/view");
    let at_the_first = told();
    poke(&mut broker, "bank");
    (at_the_first, told())
}

/// A REQUEST THAT WENT ON AND COMES TO WAIT ANEW IS SAID `held` ANEW. The
/// view's one request waits for a first decision: the view and the plugin
/// are told once each. That decision made, the plugin's second call for
/// the same request waits for another: the plugin is told for that call,
/// and the view is told again for its request.
#[test]
fn a_request_that_went_on_and_comes_to_wait_for_another_decision_is_said_held_again() {
    assert_eq!(held_anew(), ((1, 1), (2, 2)));
}

/// A module that says nothing and fails the delivery of the `at`th
/// notification `note` it is handed.
struct FailsAt {
    at: usize,
    notes: usize,
}

impl ModuleIo for FailsAt {
    fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        if envelope.method == "note" {
            self.notes += 1;
            anyhow::ensure!(self.notes < self.at, "the module fails");
        }
        Ok(vec![])
    }

    fn contract(&self) -> u32 {
        CONTRACT
    }
}

/// How often a plugin was loaded, whether one runs at the address, every
/// answer to the request made in the pass, what the new start was handed,
/// and the log's lines.
type InThePass = (usize, bool, Vec<(String, String)>, Vec<String>, Vec<String>);

/// A plugin (`shop`) fails the delivery of the `n`th notification of its
/// own app's view, all sent in one delivery: it stops with `n` things
/// begun for it in the pass. In the same pass another app's plugin
/// (`bank`) asks it, where the host starts a plugin when it is addressed
/// and none runs; and `bank` asks it again in the next pass. What became
/// of it in the first pass; and after the next, how often a plugin was
/// loaded, every answer to the second request, and what the new start was
/// handed.
fn addressed_after_it_failed(n: usize) -> (InThePass, (usize, Vec<(String, String)>, Vec<String>)) {
    let mut broker = Broker::new("alice", "c");
    let (view, _) = each(move |e| match e.method.as_str() {
        "poke" => (0..n).map(|_| message("shop", "note", 0)).collect(),
        _ => vec![],
    });
    let mut number = 0;
    let (bank, bank_seen) = each(move |e| match e.method.as_str() {
        "poke" => {
            number += 1;
            vec![message("shop", "hello", number)]
        }
        _ => vec![],
    });
    assert!(broker.add_plugin("shop", Box::new(FailsAt { at: n, notes: 0 })));
    assert!(broker.add_view("shop", view));
    assert!(broker.add_plugin("bank", bank));
    let (loads, started_seen) = (Rc::new(RefCell::new(0)), Seen::default());
    let (count, seen) = (loads.clone(), started_seen.clone());
    broker.set_loader(Box::new(move |app| {
        anyhow::ensure!(app == "shop", "{app} has no client plugin");
        *count.borrow_mut() += 1;
        Ok(answering(seen.clone()))
    }));
    let started = || {
        started_seen
            .borrow()
            .iter()
            .map(|e| e.method.clone())
            .collect::<Vec<_>>()
    };
    // One pass: the view's notifications, then the other plugin's request.
    broker.notify("shop/view", "poke", vec![]);
    broker.notify("bank", "poke", vec![]);
    broker.pump();
    let in_the_pass = (
        *loads.borrow(),
        broker.has("shop"),
        answered(&bank_seen, 1),
        started(),
        of_a_pass(&broker),
    );
    poke(&mut broker, "bank");
    let after_the_next = (*loads.borrow(), answered(&bank_seen, 2), started());
    (in_the_pass, after_the_next)
}

/// NO MODULE IS STARTED IN A PASS AT AN ADDRESS THAT HAD ITS MOST OF WHAT
/// OTHERS BEGIN FOR IT: its login could not be handed. A plugin that
/// failed a delivery with two under its most begun for it is started
/// again when it is addressed in that pass, and is handed its login and
/// the request. With one under, it is started and handed its login, which
/// is its most, and the request is refused in words. AT ITS MOST nothing
/// is loaded, and the request is refused in words. In the next pass the
/// request is answered in each case, by a start that was handed its
/// login.
#[test]
fn no_module_is_started_in_a_pass_at_an_address_that_had_its_most_of_what_others_begin_for_it() {
    let ok = vec![(OK.to_string(), String::new())];
    let refused = vec![(ERROR.to_string(), no_more("shop"))];
    let methods = |names: &[&str]| {
        names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        [MOST - 2, MOST - 1, MOST].map(addressed_after_it_failed),
        [
            (
                (1, true, ok.clone(), methods(&["login", "hello"]), vec![]),
                (1, ok.clone(), methods(&["login", "hello", "hello"])),
            ),
            (
                (1, true, refused.clone(), methods(&["login"]), vec![]),
                (1, ok.clone(), methods(&["login", "hello"])),
            ),
            (
                (0, false, refused, vec![], vec![]),
                (1, ok, methods(&["login", "hello"])),
            ),
        ]
    );
}
