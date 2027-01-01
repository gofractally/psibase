//! What MUST hold for a request to a plugin that is open after the view's
//! request it was made under is over, in a chain that only reads: the
//! plugin it reaches is held as before. Each case that the broker does
//! not hold yet is marked `ignore`; run them with `-- --ignored`.

use pcp::envelope::{Envelope, ERROR, OK};
use pcp::host::{Stored, SHOW_STORED};
use pcp::{account, method};
use psibase_broker::show::{OnlyReads, Show};
use psibase_broker::{Broker, HostCall, ModuleIo};
use psibase_client_plugin as pcp;
use std::cell::RefCell;
use std::rc::Rc;

/// In an envelope that is lined up: the request the module is delivered
/// when it sends it (a module built on the plugin library names the
/// request its task serves).
const SERVED: u64 = u64::MAX;

/// When a played module answers a request it is delivered.
#[derive(Clone, Copy, Default, PartialEq)]
enum Answers {
    #[default]
    Never,
    /// Before what is lined up.
    First,
    /// After what is lined up.
    Last,
}

#[derive(Default)]
struct Script {
    seen: Vec<Envelope>,
    /// Sent at the next delivery.
    to_send: Vec<Envelope>,
    answers: Answers,
    /// It has the method by which an app says what a stored action is.
    shows: bool,
}

/// A module that records what it is delivered and sends what the test has
/// lined up for it.
#[derive(Clone, Default)]
struct Played(Rc<RefCell<Script>>);

impl ModuleIo for Played {
    fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        let mut script = self.0.borrow_mut();
        script.seen.push(envelope.clone());
        let mut out: Vec<Envelope> = script.to_send.drain(..).collect();
        for sent in &mut out {
            if sent.on_behalf_of == Some(SERVED) {
                sent.on_behalf_of = Some(envelope.request);
            }
        }
        if envelope.request != 0 && envelope.in_reply_to.is_none() {
            let reply = Envelope {
                in_reply_to: Some(envelope.request),
                method: OK.to_string(),
                ..Envelope::default()
            };
            match script.answers {
                Answers::Never => {}
                Answers::First => out.insert(0, reply),
                Answers::Last => out.push(reply),
            }
        }
        for sent in &mut out {
            sent.instance = envelope.instance;
        }
        Ok(out)
    }
    fn has_method(&self, name: &str) -> bool {
        self.0.borrow().shows && name == SHOW_STORED
    }
}

impl Played {
    fn answering(answers: Answers) -> Played {
        let played = Played::default();
        played.0.borrow_mut().answers = answers;
        played
    }
    fn send_next(&self, envelope: Envelope) {
        self.0.borrow_mut().to_send.push(envelope);
    }
    /// What it was answered to its request `local`: the reply's method
    /// and, of a failure, its words.
    fn heard(&self, local: u64) -> Option<(String, String)> {
        let reply = self
            .0
            .borrow()
            .seen
            .iter()
            .rev()
            .find(|e| e.in_reply_to == Some(local))
            .cloned()?;
        let words = match reply.method.as_str() {
            ERROR => psio::from_pssz::<String>(&reply.body).unwrap_or_default(),
            _ => String::new(),
        };
        Some((reply.method, words))
    }
    /// How often it was asked `method`.
    fn asked(&self, method: &str) -> usize {
        let seen = &self.0.borrow().seen;
        seen.iter().filter(|e| e.method == method).count()
    }
}

/// A request to `to`, naming no request it is made for.
fn call(to: &str, method: &str, request: u64) -> Envelope {
    Envelope {
        to: to.into(),
        method: method.into(),
        request,
        ..Envelope::default()
    }
}

/// The same, naming the request the module is delivered when it sends it.
fn call_for_the_served(to: &str, method: &str, request: u64) -> Envelope {
    Envelope {
        on_behalf_of: Some(SERVED),
        ..call(to, method, request)
    }
}

fn methods(calls: &[HostCall]) -> Vec<&str> {
    calls.iter().map(|call| call.method.as_str()).collect()
}

/// What a chain is told for the call `name` under the dock's own read.
fn refused_for_the_dock(name: &str) -> Option<(String, String)> {
    Some((
        ERROR.to_string(),
        format!("host: {name}: this call may only read: the dock asked for itself, with no press of the person behind it"),
    ))
}

/// And in a call that shows a stored action.
fn refused_for_a_show(name: &str) -> Option<(String, String)> {
    Some((
        ERROR.to_string(),
        format!("host: {name}: this call may only read: it shows a stored action, and nothing is done from it"),
    ))
}

/// A broker with `tokens`' plugin, which answers as `answers` says, and
/// `symbol`'s, which answers nothing.
fn two_plugins(answers: Answers) -> (Broker, Played, Played) {
    let mut broker = Broker::new("alice", "c");
    let (tokens, symbol) = (Played::answering(answers), Played::default());
    tokens.0.borrow_mut().shows = true;
    broker.add_plugin("tokens", Box::new(tokens.clone()));
    broker.add_plugin("symbol", Box::new(symbol.clone()));
    broker.pump();
    (broker, tokens, symbol)
}

/// (p) THE REQUEST FIRST, THE REPLY SECOND, ONE ENTRY. In the entry that
/// delivers a request that only reads, `tokens` asks `symbol`, naming the
/// request it serves, and then answers its page. `symbol`, entered for
/// that request, makes a call an only-reads chain is refused and names
/// the request it serves (its own, open). The page's request is over when
/// that call is routed. It must be refused, and no host handed it.
#[test]
#[ignore = "not held yet: the plugin a read reached is let through once the view's request is over"]
fn p_a_plugin_asked_before_the_reply_is_held_after_it() {
    let (mut broker, tokens, symbol) = two_plugins(Answers::Last);
    tokens.send_next(call_for_the_served("symbol", "price", 2));
    symbol.send_next(call_for_the_served("host", "outside", 5));
    broker.request_as_reads("tokens/view", "tokens", "open", vec![], OnlyReads::Dock);
    let handed = broker.pump();
    assert_eq!(
        (
            symbol.asked("price"),
            broker.open_requests(),
            methods(&handed),
            symbol.heard(5)
        ),
        (1, 1, Vec::<&str>::new(), refused_for_the_dock("outside"))
    );
}

/// (q) THE REPLY FIRST, THE REQUEST SECOND, ONE ENTRY. `tokens` answers
/// its page and then asks `symbol`, naming no request (as a task of the
/// module's own does, which the plugin library runs after the reply).
/// `symbol`'s call, naming the request it serves, must be refused.
#[test]
#[ignore = "not held yet: the plugin a read reached is let through once the view's request is over"]
fn q_a_plugin_asked_after_the_reply_in_the_same_entry_is_held() {
    let (mut broker, tokens, symbol) = two_plugins(Answers::First);
    tokens.send_next(call("symbol", "price", 2));
    symbol.send_next(call_for_the_served("host", "outside", 5));
    broker.request_as_reads("tokens/view", "tokens", "open", vec![], OnlyReads::Dock);
    let handed = broker.pump();
    assert_eq!(
        (
            symbol.asked("price"),
            broker.open_requests(),
            methods(&handed),
            symbol.heard(5)
        ),
        (1, 1, Vec::<&str>::new(), refused_for_the_dock("outside"))
    );
}

/// `tokens`' page asks its plugin with the word that the chain only
/// reads; in the entry that delivers it `tokens` asks `notes`, whose
/// plugin the host adds in its own time: `waiting` is that call. The
/// page lets go of its request while the call waits. Then the host adds
/// the plugin, which makes a call an only-reads chain is refused in the
/// entry that delivers the request, naming it. What the host is handed
/// when the plugin is there, and the plugin.
fn the_root_ends_while_a_call_waits_for_a_plugin(
    waiting: Envelope,
) -> (Vec<String>, Played, Played) {
    let mut broker = Broker::new("alice", "c");
    let tokens = Played::default();
    broker.add_plugin("tokens", Box::new(tokens.clone()));
    broker.set_host_loads_plugins(true);
    broker.pump();
    tokens.send_next(waiting);
    let root = broker.request_as_reads("tokens/view", "tokens", "open", vec![], OnlyReads::Dock);
    broker.pump();
    broker.cancel_as("tokens/view", root);
    broker.pump();
    let notes = Played::default();
    broker.add_plugin("notes", Box::new(notes.clone()));
    notes.send_next(call_for_the_served("host", "outside", 5));
    broker.plugin_loaded("notes", true);
    let handed = broker.pump();
    let handed = handed.into_iter().map(|call| call.method).collect();
    (handed, tokens, notes)
}

/// (r) A CALL THAT WAITED FOR A PLUGIN THE HOST ADDS, WHOSE ROOT ENDED
/// WHILE IT WAITED, sent with no word of the request it was made for.
/// The plugin it reaches makes a call an only-reads chain is refused,
/// naming the request it serves: it must be refused.
#[test]
#[ignore = "not held yet: the plugin a read reached is let through once the view's request is over"]
fn r_a_call_that_waited_for_a_plugin_while_its_root_ended_is_held() {
    let (handed, _tokens, notes) =
        the_root_ends_while_a_call_waits_for_a_plugin(call("notes", "open", 2));
    assert_eq!(
        (notes.asked("open"), handed, notes.heard(5)),
        (1, Vec::<String>::new(), refused_for_the_dock("outside"))
    );
}

/// (r, the other form) THE SAME CALL, NAMING THE REQUEST IT WAS MADE FOR:
/// it is refused when the plugin is there, for that request ended while
/// it waited. The plugin is not asked, and no host is handed anything.
#[test]
fn r_named_a_call_that_waited_for_a_plugin_while_its_root_ended_is_refused_itself() {
    let (handed, tokens, notes) =
        the_root_ends_while_a_call_waits_for_a_plugin(call_for_the_served("notes", "open", 2));
    assert_eq!(
        (notes.asked("open"), handed, tokens.heard(2)),
        (
            0,
            Vec::<String>::new(),
            Some((
                ERROR.to_string(),
                "the request this call was made for ended while notes's client plugin was loaded"
                    .to_string()
            ))
        )
    );
}

/// (s) THE TICKET'S TWIN OF (p). `tokens` showed a stored action of its
/// own and the host took the show; the call that shows it is entered
/// under its ticket. In the entry that delivers it `tokens` asks
/// `symbol`, naming the request it serves, and then answers its page.
/// `symbol`'s calls, naming the request it serves, must be held to the
/// rule of a call that shows: an outside host, and a wake, which only a
/// call that shows is refused.
#[test]
#[ignore = "not held yet: the plugin a show reached is let through once the view's request is over"]
fn s_a_plugin_asked_before_the_reply_of_a_call_that_shows_is_held_to_the_shows_rule() {
    let (mut broker, tokens, symbol) = two_plugins(Answers::Never);
    // `tokens`' page asks its plugin, which shows one stored action of its
    // own app for that request; the host takes the show at place 7.
    let stored = Stored {
        service: account!("tokens"),
        method: method!("transfer"),
        data: vec![1],
        sender: account!("alice"),
    };
    tokens.send_next(Envelope {
        body: psio::to_pssz(&(vec![stored],)),
        ..call_for_the_served("host", "show", 9)
    });
    broker.request_as("tokens/view", "tokens", "list", vec![]);
    let calls = broker.pump();
    let show = calls.iter().find(|call| call.method == "show");
    let ticket = show
        .and_then(|call| psio::from_pssz::<Show>(&call.body).ok())
        .and_then(|record| record.items.first().map(|item| item.ticket))
        .unwrap_or(0);
    if let Some(show) = show {
        broker.show_taken(show.id, 7);
    }
    broker.pump();
    // The call that shows it.
    tokens.0.borrow_mut().answers = Answers::Last;
    tokens.send_next(call_for_the_served("symbol", "price", 2));
    symbol.send_next(call_for_the_served("host", "outside", 5));
    symbol.send_next(call_for_the_served("host", "wake_at", 6));
    broker.request_as_for_ticket("tokens/view", "tokens", SHOW_STORED, vec![], ticket);
    let handed = broker.pump();
    assert_eq!(
        (
            ticket != 0,
            symbol.asked("price"),
            methods(&handed),
            symbol.heard(5),
            symbol.heard(6)
        ),
        (
            true,
            1,
            Vec::<&str>::new(),
            refused_for_a_show("outside"),
            refused_for_a_show("wake_at")
        )
    );
}
