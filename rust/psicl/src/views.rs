//! Views run by this process OUTSIDE the broker: a broker process has a
//! view instance per terminal, and the broker has room for one view per
//! app. So the process runs each terminal's views itself, the way a
//! browser host treats pages, and is to the broker an outside requester:
//!
//! ```text
//!   a view's request to its app's plugin   Broker::request_as_sent("<app>/view", its envelope) -> n
//!   the reply, each `next` of a stream     Broker::take_outside(), in_reply_to n
//!   the plugin's events for its views      Broker::listen(app): to every terminal's view of the app
//!   a view's calls to the host (its screen) answered by the process, per terminal: never in the broker
//!   `held` (the user decides elsewhere)    given by the process: the broker tells members only
//!   a request a view lets go of, and what  Broker::cancel_as("<app>/view", n): whoever serves it
//!   a view that ended had asked            is told
//! ```
//!
//! A plugin's further answers to one request (`next`) are handed to a view
//! only if the view is of the contract that carries streams (the library's
//! `CONTRACT_STREAMS`), as the broker hands them to a member only then: a
//! view of the contract below it is answered the refusal, and the request
//! is let go of.
//!
//! The broker stamps such a request exactly as a member view's: the sender
//! `<app>/view`, the origin the app, and "a view talks only to its own
//! app's plugin" is the same code. Two terminals' requests of one app are
//! told apart by the broker's number alone; this file keeps which
//! terminal's view asked, and as which number of its own.
//!
//! NEVER `Broker::add_view` beside this: a reply for a requester whose
//! address is a member goes to the member.

use psibase_broker::broker::{Broker, ModuleIo, Outside};
use psibase_client_plugin::envelope::{
    self, view_address, Envelope, CANCEL, ERROR, HELD, HOST, LOGIN, NEXT, OK,
};
use psibase_client_plugin::{failure, kind, CONTRACT_STREAMS};
use std::collections::{HashMap, VecDeque};

/// A terminal attached to this process (0: the one terminal of a psicl
/// that runs its own broker).
pub type SeatId = u64;

struct Instance {
    number: u64,
    module: Box<dyn ModuleIo>,
    /// The contract it declared.
    contract: u32,
    /// Stopped (it trapped): nothing more is delivered to this start of it.
    dead: bool,
}

/// A request a view made of its app's plugin, as the broker numbered it.
struct Asked {
    seat: SeatId,
    app: String,
    instance: u64,
    /// The number the view gave it.
    local: u64,
}

/// What a view asked of the host: its screen, for the terminal it is on.
pub struct ScreenCall {
    pub seat: SeatId,
    pub app: String,
    pub method: String,
    pub body: Vec<u8>,
}

#[derive(Default)]
pub struct Views {
    running: HashMap<(SeatId, String), Instance>,
    next_instance: u64,
    asked: HashMap<u64, Asked>,
    /// What a view told a plugin without wanting an answer (the broker's
    /// number of it), and whose view (the terminal, the app): until the
    /// broker's answer, which is nobody's, has come out. A transaction
    /// such a message leads to is still that terminal's.
    told: HashMap<u64, (SeatId, String)>,
    /// What views sent and nobody has routed yet.
    queue: VecDeque<(SeatId, String, Envelope)>,
    /// Requests of views (the app, the broker's number) that are nobody's
    /// any more and that the broker has not been told of yet
    /// ([`Views::route`] tells it).
    let_go: Vec<(String, u64)>,
    pub log: Vec<String>,
}

impl Views {
    /// Starts `app`'s view for the terminal `seat`: a new instance (one
    /// that ran there before is over: what it asked is never answered to
    /// this one), and its `login`.
    pub fn start(
        &mut self,
        seat: SeatId,
        app: &str,
        module: Box<dyn ModuleIo>,
        user: &str,
        chain: &str,
    ) {
        self.end(seat, app);
        self.next_instance += 1;
        let number = self.next_instance;
        let contract = module.contract();
        self.running.insert(
            (seat, app.to_string()),
            Instance {
                number,
                module,
                contract,
                dead: false,
            },
        );
        let login = Envelope {
            instance: number,
            from: HOST.to_string(),
            to: view_address(app),
            method: LOGIN.to_string(),
            body: psio::to_pssz(&(user.to_string(), app.to_string(), chain.to_string())),
            ..Envelope::default()
        };
        self.hand(seat, app, login);
    }

    pub fn has(&self, seat: SeatId, app: &str) -> bool {
        self.running
            .get(&(seat, app.to_string()))
            .map_or(false, |instance| !instance.dead)
    }

    /// Forgets the requests of views that `gone` says are over. The broker
    /// is told of each with the next [`Views::route`], and so is whoever
    /// serves it.
    fn let_go_of(&mut self, gone: impl Fn(&Asked) -> bool) {
        let mut numbers: Vec<u64> = self
            .asked
            .iter()
            .filter(|(_, asked)| gone(asked))
            .map(|(number, _)| *number)
            .collect();
        numbers.sort_unstable();
        for number in numbers {
            if let Some(asked) = self.asked.remove(&number) {
                self.let_go.push((asked.app, number));
            }
        }
    }

    /// The view is over: its instance is dropped, and what it asked is let go of.
    fn end(&mut self, seat: SeatId, app: &str) {
        if self.running.remove(&(seat, app.to_string())).is_some() {
            self.let_go_of(|asked| asked.seat == seat && asked.app == app);
            self.queue.retain(|(s, a, _)| !(*s == seat && a == app));
        }
    }

    /// The terminal has gone: its views are over, and what they asked of
    /// plugins is let go of (a reply that still comes is nobody's and is
    /// dropped).
    pub fn end_seat(&mut self, seat: SeatId) {
        self.running.retain(|(s, _), _| *s != seat);
        self.let_go_of(|asked| asked.seat == seat);
        self.told.retain(|_, (s, _)| *s != seat);
        self.queue.retain(|(s, _, _)| *s != seat);
    }

    /// The terminal whose view made the outside request `root` (a host
    /// call's `root`), if it is still there.
    pub fn seat_of(&self, root: u64) -> Option<SeatId> {
        self.asked_by(root).map(|(seat, _)| seat)
    }

    /// WHOSE VIEW made the outside request `root`, and of which app, by
    /// this file's own record of what each view sent: none once that
    /// request was answered or let go of, or its view or terminal ended.
    pub fn asked_by(&self, root: u64) -> Option<(SeatId, &str)> {
        self.asked
            .get(&root)
            .map(|asked| (asked.seat, asked.app.as_str()))
            .or_else(|| {
                self.told
                    .get(&root)
                    .map(|(seat, app)| (*seat, app.as_str()))
            })
    }

    /// Delivers to a view and queues what it sends in turn.
    fn hand(&mut self, seat: SeatId, app: &str, envelope: Envelope) {
        let Some(instance) = self.running.get_mut(&(seat, app.to_string())) else {
            return;
        };
        if instance.dead || instance.number != envelope.instance {
            return;
        }
        match instance.module.deliver(&envelope) {
            Ok(sent) => {
                for out in sent {
                    self.queue.push_back((seat, app.to_string(), out));
                }
            }
            Err(error) => {
                instance.dead = true;
                self.log
                    .push(format!("{} stopped: {error:#}", view_address(app)));
                self.let_go_of(|asked| asked.seat == seat && asked.app == app);
            }
        }
    }

    /// A message to a view from the host itself (a key, a resize).
    pub fn notify(&mut self, seat: SeatId, app: &str, method: &str, body: Vec<u8>) {
        let Some(number) = self
            .running
            .get(&(seat, app.to_string()))
            .map(|instance| instance.number)
        else {
            return;
        };
        let envelope = Envelope {
            instance: number,
            from: HOST.to_string(),
            to: view_address(app),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        self.hand(seat, app, envelope);
    }

    /// Answers a view's request to the host (`local`: the view's number).
    pub fn answer(&mut self, seat: SeatId, app: &str, local: u64, result: Result<Vec<u8>, String>) {
        let Some(number) = self
            .running
            .get(&(seat, app.to_string()))
            .map(|instance| instance.number)
        else {
            return;
        };
        let (method, body) = match result {
            Ok(body) => (OK, body),
            Err(why) => (ERROR, psio::to_pssz(&why)),
        };
        let envelope = Envelope {
            instance: number,
            in_reply_to: Some(local),
            from: HOST.to_string(),
            to: view_address(app),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        self.hand(seat, app, envelope);
    }

    /// The outside request `root` (or a request made for it) waits for the
    /// user's decision in another app's view: the view that made it is
    /// told (`held`), so that its own clock for that request stops. The
    /// broker tells its members this and nobody outside; the broker's own
    /// clock for the request is the broker's to stop and to start again.
    pub fn held(&mut self, root: u64) {
        let Some(asked) = self.asked.get(&root) else {
            return;
        };
        let (seat, app) = (asked.seat, asked.app.clone());
        let envelope = Envelope {
            instance: asked.instance,
            in_reply_to: Some(asked.local),
            from: HOST.to_string(),
            to: view_address(&app),
            method: HELD.to_string(),
            ..Envelope::default()
        };
        self.hand(seat, &app, envelope);
    }

    /// What came out of the broker for somebody outside it: a reply to a
    /// view's request goes to that view, under the view's own number; a
    /// plugin's event goes to every terminal's view of its app. Returned:
    /// the events (they are also the terminals' to hear: a notice), and
    /// the replies nobody here asked for. Whether anything was delivered.
    pub fn take(&mut self, outside: Vec<Outside>) -> (Vec<Outside>, bool) {
        let mut rest = Vec::new();
        let mut delivered = false;
        for message in outside {
            match message.in_reply_to {
                Some(number) => {
                    let Some(asked) = self.asked.get(&number) else {
                        if message.method != NEXT {
                            self.told.remove(&number);
                        }
                        rest.push(message);
                        continue;
                    };
                    let (seat, app, instance, local) =
                        (asked.seat, asked.app.clone(), asked.instance, asked.local);
                    let mut message = message;
                    if message.method == NEXT {
                        // More than one answer: only to a view of the
                        // contract that carries streams.
                        let contract = self
                            .running
                            .get(&(seat, app.clone()))
                            .map_or(CONTRACT_STREAMS, |instance| instance.contract);
                        if contract < CONTRACT_STREAMS {
                            let why = failure(
                                kind::HOST,
                                format!(
                                    "{} answers this more than once, which only a module of contract {CONTRACT_STREAMS} is answered: {} is of contract {contract}",
                                    message.from, message.to
                                ),
                            );
                            self.let_go_of(|asked| {
                                asked.seat == seat
                                    && asked.app == app
                                    && asked.instance == instance
                                    && asked.local == local
                            });
                            message.from = HOST.to_string();
                            message.method = ERROR.to_string();
                            message.body = psio::to_pssz(&why);
                        }
                    } else {
                        self.asked.remove(&number);
                    }
                    let envelope = Envelope {
                        instance,
                        in_reply_to: Some(local),
                        from: message.from,
                        to: message.to,
                        method: message.method,
                        body: message.body,
                        ..Envelope::default()
                    };
                    self.hand(seat, &app, envelope);
                    delivered = true;
                }
                None => {
                    let app = envelope::app_of(&message.to).to_string();
                    let mut seats: Vec<(SeatId, u64)> = self
                        .running
                        .iter()
                        .filter(|((_, a), _)| *a == app)
                        .map(|((seat, _), instance)| (*seat, instance.number))
                        .collect();
                    seats.sort_unstable();
                    for (seat, number) in seats {
                        let envelope = Envelope {
                            instance: number,
                            from: message.from.clone(),
                            to: message.to.clone(),
                            method: message.method.clone(),
                            body: message.body.clone(),
                            ..Envelope::default()
                        };
                        self.hand(seat, &app, envelope);
                        delivered = true;
                    }
                    rest.push(message);
                }
            }
        }
        (rest, delivered)
    }

    /// Routes what the views sent: a request to a plugin goes into the
    /// broker as the app's view's (the broker refuses what is not a
    /// view's to ask, in its own words); a call to the host is returned,
    /// with the view's number for its answer (0: a notification), for
    /// whoever keeps that terminal's screen. Whether anything was routed.
    pub fn route(&mut self, broker: &mut Broker) -> (Vec<(ScreenCall, u64)>, bool) {
        let mut calls = Vec::new();
        let mut routed = false;
        // What views no longer want, or views that are over had asked.
        for (app, number) in std::mem::take(&mut self.let_go) {
            broker.cancel_as(&view_address(&app), number);
            routed = true;
        }
        while let Some((seat, app, envelope)) = self.queue.pop_front() {
            // Only what the current start of the view says counts.
            let Some(number) = self
                .running
                .get(&(seat, app.clone()))
                .filter(|instance| !instance.dead)
                .map(|instance| instance.number)
            else {
                continue;
            };
            if envelope.instance != number {
                continue;
            }
            routed = true;
            // A view is asked nothing: it has nothing to reply to.
            if envelope.in_reply_to.is_some() {
                continue;
            }
            if envelope.to == HOST {
                if envelope.request == 0 && envelope.method == CANCEL {
                    // A request of its own the view no longer wants (a
                    // stream it let go of): what still comes for it is
                    // dropped, and whoever serves it is told.
                    if let Ok(local) = psio::from_pssz::<u64>(&envelope.body) {
                        self.let_go_of(|asked| {
                            asked.seat == seat
                                && asked.app == app
                                && asked.instance == number
                                && asked.local == local
                        });
                        for (app, number) in std::mem::take(&mut self.let_go) {
                            broker.cancel_as(&view_address(&app), number);
                        }
                    }
                    continue;
                }
                calls.push((
                    ScreenCall {
                        seat,
                        app,
                        method: envelope.method,
                        body: envelope.body,
                    },
                    envelope.request,
                ));
                continue;
            }
            // THE VIEW'S ENVELOPE GOES IN AS THE VIEW SENT IT: what it
            // carries beside whom it is for, its method and its body (the
            // accounts it lends) is the broker's to look at, as a member's
            // is. Nothing of it is judged here.
            let local = envelope.request;
            let id = broker.request_as_sent(&view_address(&app), envelope);
            // (A notification is delivered as a request whose answer is nobody's.)
            match local {
                0 => {
                    self.told.insert(id, (seat, app));
                }
                local => {
                    self.asked.insert(
                        id,
                        Asked {
                            seat,
                            app,
                            instance: number,
                            local,
                        },
                    );
                }
            }
        }
        (calls, routed)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use anyhow::Result;
    use psibase_client_plugin::envelope::VIEWS;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A module that keeps what it is delivered and sends, with the next
    /// delivery, what it was told to.
    #[derive(Clone, Default)]
    pub(crate) struct Fake {
        got: Rc<RefCell<Vec<Envelope>>>,
        next: Rc<RefCell<Vec<Envelope>>>,
        trap: Rc<RefCell<bool>>,
        /// The contract it declares (0: it names none).
        contract: Rc<RefCell<u32>>,
    }

    impl Fake {
        /// A module that declares the contract that carries streams.
        pub(crate) fn streams() -> Fake {
            let fake = Fake::default();
            *fake.contract.borrow_mut() = CONTRACT_STREAMS;
            fake
        }
        /// The requests the host told it were withdrawn.
        fn withdrawn(&self) -> Vec<u64> {
            self.got()
                .into_iter()
                .filter(|e| e.in_reply_to.is_none() && e.method == CANCEL && e.from == HOST)
                .map(|e| psio::from_pssz::<u64>(&e.body).unwrap())
                .collect()
        }
        /// Sent with the next delivery, as written.
        pub(crate) fn will_say(&self, envelope: Envelope) {
            self.next.borrow_mut().push(envelope);
        }
        pub(crate) fn got(&self) -> Vec<Envelope> {
            self.got.borrow().clone()
        }
        pub(crate) fn instance(&self) -> u64 {
            self.got()
                .iter()
                .find(|e| e.method == LOGIN)
                .map(|e| e.instance)
                .expect("it was started")
        }
        /// Sent with the next delivery.
        pub(crate) fn will_send(&self, to: &str, request: u64, method: &str, body: &[u8]) {
            let envelope = Envelope {
                instance: self.instance(),
                request,
                to: to.to_string(),
                method: method.to_string(),
                body: body.to_vec(),
                ..Envelope::default()
            };
            self.next.borrow_mut().push(envelope);
        }
        fn will_reply(&self, to_request: u64, method: &str, body: &[u8]) {
            let envelope = Envelope {
                instance: self.instance(),
                in_reply_to: Some(to_request),
                method: method.to_string(),
                body: body.to_vec(),
                ..Envelope::default()
            };
            self.next.borrow_mut().push(envelope);
        }
        /// The replies it got to its request `local`: (method, body).
        pub(crate) fn replies(&self, local: u64) -> Vec<(String, Vec<u8>)> {
            self.got()
                .into_iter()
                .filter(|e| e.in_reply_to == Some(local))
                .map(|e| (e.method, e.body))
                .collect()
        }
        fn heard(&self, method: &str) -> usize {
            self.got()
                .iter()
                .filter(|e| e.in_reply_to.is_none() && e.method == method)
                .count()
        }
    }

    impl ModuleIo for Fake {
        fn deliver(&mut self, envelope: &Envelope) -> Result<Vec<Envelope>> {
            if *self.trap.borrow() {
                anyhow::bail!("trapped");
            }
            self.got.borrow_mut().push(envelope.clone());
            Ok(self.next.borrow_mut().drain(..).collect())
        }
        fn contract(&self) -> u32 {
            match *self.contract.borrow() {
                0 => psibase_client_plugin::CONTRACT,
                contract => contract,
            }
        }
    }

    /// A broker of alice's with the plugin of `shop`, and the views of
    /// `shop` of two terminals (1 and 2), run outside it. All carry streams.
    fn two_terminals() -> (Broker, Fake, Views, Fake, Fake) {
        let mut broker = Broker::new("alice", "c0ffee");
        let plugin = Fake::streams();
        assert!(broker.add_plugin("shop", Box::new(plugin.clone())));
        broker.listen("shop");
        let mut views = Views::default();
        let (one, two) = (Fake::streams(), Fake::streams());
        views.start(1, "shop", Box::new(one.clone()), "alice", "c0ffee");
        views.start(2, "shop", Box::new(two.clone()), "alice", "c0ffee");
        assert!(broker.pump().is_empty());
        (broker, plugin, views, one, two)
    }

    /// Lets a module send what it was told to: a message from the host.
    fn poke(broker: &mut Broker, views: &mut Views, seat: SeatId) {
        match seat {
            0 => broker.notify("shop", "poke", vec![]),
            seat => views.notify(seat, "shop", "poke", vec![]),
        }
    }

    /// Carries everything, as the driver does. The screen calls that came up.
    fn carry(broker: &mut Broker, views: &mut Views) -> (Vec<(ScreenCall, u64)>, Vec<Outside>) {
        let (mut calls, mut rest) = (Vec::new(), Vec::new());
        loop {
            let host = broker.pump();
            assert!(host.is_empty(), "no host call of a plugin's is made here");
            let (more, delivered) = views.take(broker.take_outside());
            rest.extend(more);
            let (screen, routed) = views.route(broker);
            calls.extend(screen);
            if !delivered && !routed {
                return (calls, rest);
            }
        }
    }

    /// The number the broker gave the one open request of a terminal's
    /// view (what `request_as_sent` returned: a reply's `in_reply_to`, a host
    /// call's `root`). The plugin sees another: the broker's own for it.
    fn number_of(views: &Views, seat: SeatId) -> u64 {
        let numbers: Vec<u64> = views
            .asked
            .iter()
            .filter(|(_, asked)| asked.seat == seat)
            .map(|(number, _)| *number)
            .collect();
        assert_eq!(numbers.len(), 1, "terminal {seat} has one open request");
        numbers[0]
    }

    /// The plugin's requests from views, in the order they came: (the number to answer it by, method).
    fn asked_of(plugin: &Fake) -> Vec<(u64, String)> {
        plugin
            .got()
            .into_iter()
            .filter(|e| e.request != 0)
            .map(|e| (e.request, e.method))
            .collect()
    }

    #[test]
    fn a_view_is_started_with_its_login_and_is_no_member_of_the_broker() {
        let (broker, _plugin, views, one, two) = two_terminals();
        let login = &one.got()[0];
        assert_eq!(
            (
                login.method.as_str(),
                login.from.as_str(),
                login.to.as_str()
            ),
            (LOGIN, HOST, "shop/view")
        );
        assert_eq!(
            psio::from_pssz::<(String, String, String)>(&login.body).unwrap(),
            (
                "alice".to_string(),
                "shop".to_string(),
                "c0ffee".to_string()
            )
        );
        assert_ne!(
            one.instance(),
            two.instance(),
            "each terminal's view is an instance of its own"
        );
        assert!(
            views.has(1, "shop")
                && views.has(2, "shop")
                && !views.has(3, "shop")
                && !views.has(1, "tokens")
        );
        assert!(
            !broker.has("shop/view"),
            "the broker has no view: a reply for a member's address would go to the member"
        );
    }

    #[test]
    fn two_terminals_requests_of_one_app_are_stamped_as_the_apps_view_and_answered_each_under_its_own_number(
    ) {
        let (mut broker, plugin, mut views, one, two) = two_terminals();
        // Both views number their request 7.
        one.will_send("shop", 7, "list", b"one");
        two.will_send("shop", 7, "list", b"two");
        poke(&mut broker, &mut views, 1);
        poke(&mut broker, &mut views, 2);
        carry(&mut broker, &mut views);
        let requests: Vec<Envelope> = plugin
            .got()
            .into_iter()
            .filter(|e| e.request != 0)
            .collect();
        assert_eq!(requests.len(), 2);
        for request in &requests {
            // The sender and the origin are the broker's words, as for a view it runs itself.
            assert_eq!(
                (
                    request.from.as_str(),
                    request.origin.as_deref(),
                    request.method.as_str()
                ),
                ("shop/view", Some("shop"), "list")
            );
        }
        let (first, second) = (requests[0].request, requests[1].request);
        assert_eq!(
            (requests[0].body.as_slice(), requests[1].body.as_slice()),
            (&b"one"[..], &b"two"[..])
        );
        let (root_one, root_two) = (number_of(&views, 1), number_of(&views, 2));
        assert_eq!(
            (
                views.seat_of(root_one),
                views.seat_of(root_two),
                views.seat_of(999)
            ),
            (Some(1), Some(2), None)
        );
        // The second is answered first.
        plugin.will_reply(second, OK, b"for two");
        poke(&mut broker, &mut views, 0);
        carry(&mut broker, &mut views);
        assert_eq!(two.replies(7), [(OK.to_string(), b"for two".to_vec())]);
        assert!(
            one.replies(7).is_empty(),
            "the other terminal's view heard nothing"
        );
        assert_eq!(views.seat_of(root_two), None, "answered: forgotten");
        // A stream: each `next` under the view's number, until it ends.
        plugin.will_reply(first, NEXT, b"a");
        plugin.will_reply(first, NEXT, b"b");
        poke(&mut broker, &mut views, 0);
        carry(&mut broker, &mut views);
        assert_eq!(
            one.replies(7),
            [
                (NEXT.to_string(), b"a".to_vec()),
                (NEXT.to_string(), b"b".to_vec())
            ]
        );
        assert_eq!(views.seat_of(root_one), Some(1));
        assert_eq!(two.replies(7).len(), 1);
    }

    #[test]
    fn a_plugins_event_goes_to_every_terminals_view_of_its_app_and_is_also_the_terminals_to_hear() {
        let (mut broker, plugin, mut views, one, two) = two_terminals();
        let other = Fake::default();
        views.start(1, "tokens", Box::new(other.clone()), "alice", "c0ffee");
        plugin.will_send(VIEWS, 0, "changed", b"x");
        poke(&mut broker, &mut views, 0);
        let (_, rest) = carry(&mut broker, &mut views);
        assert_eq!(
            (
                one.heard("changed"),
                two.heard("changed"),
                other.heard("changed")
            ),
            (1, 1, 0)
        );
        let event = one
            .got()
            .into_iter()
            .find(|e| e.method == "changed")
            .unwrap();
        assert_eq!(
            (
                event.from.as_str(),
                event.to.as_str(),
                event.body.as_slice()
            ),
            ("shop", "shop/view", &b"x"[..])
        );
        assert_eq!(
            rest.len(),
            1,
            "and it is handed on: a terminal shows a notice of an app in the background"
        );
        assert_eq!(
            (
                rest[0].from.as_str(),
                rest[0].method.as_str(),
                rest[0].in_reply_to
            ),
            ("shop", "changed", None)
        );
    }

    #[test]
    fn held_is_given_to_the_view_whose_request_waits_and_to_no_other() {
        let (mut broker, plugin, mut views, one, two) = two_terminals();
        one.will_send("shop", 3, "buy", b"");
        two.will_send("shop", 3, "buy", b"");
        poke(&mut broker, &mut views, 1);
        poke(&mut broker, &mut views, 2);
        carry(&mut broker, &mut views);
        assert_eq!(asked_of(&plugin).len(), 2);
        let first = number_of(&views, 1);
        views.held(first);
        assert_eq!(one.replies(3), [(HELD.to_string(), Vec::new())]);
        assert_eq!(one.got().last().unwrap().from, HOST);
        assert!(two.replies(3).is_empty());
        // Not an answer: the request is still the view's.
        assert_eq!(views.seat_of(first), Some(1));
        views.held(999);
    }

    #[test]
    fn a_views_call_to_the_host_never_enters_the_broker_and_is_answered_to_that_view() {
        let (mut broker, plugin, mut views, one, two) = two_terminals();
        one.will_send(HOST, 4, "identity", b"");
        one.will_send(HOST, 0, "frame", b"cells");
        poke(&mut broker, &mut views, 1);
        let (calls, _) = carry(&mut broker, &mut views);
        let said: Vec<(SeatId, &str, &str, u64)> = calls
            .iter()
            .map(|(call, local)| (call.seat, call.app.as_str(), call.method.as_str(), *local))
            .collect();
        assert_eq!(said, [(1, "shop", "identity", 4), (1, "shop", "frame", 0)]);
        assert_eq!(
            plugin.got().len(),
            1,
            "the plugin got its login and nothing else"
        );
        views.answer(1, "shop", 4, Ok(b"alice".to_vec()));
        views.answer(1, "shop", 5, Err("no".to_string()));
        assert_eq!(one.replies(4), [(OK.to_string(), b"alice".to_vec())]);
        assert_eq!(
            one.replies(5),
            [(ERROR.to_string(), psio::to_pssz(&"no".to_string()))]
        );
        assert_eq!(two.got().len(), 1);
    }

    #[test]
    fn what_is_not_a_views_to_ask_is_refused_by_the_broker_in_its_own_words() {
        let (mut broker, _plugin, mut views, one, _two) = two_terminals();
        one.will_send("tokens", 5, "balances", b"");
        one.will_send("vault", 6, "sign", b"");
        poke(&mut broker, &mut views, 1);
        carry(&mut broker, &mut views);
        let words = |local: u64| {
            let replies = one.replies(local);
            assert_eq!((replies.len(), replies[0].0.as_str()), (1, ERROR));
            psio::from_pssz::<String>(&replies[0].1).unwrap()
        };
        assert!(
            words(5).contains("a view talks only to its own app's plugin"),
            "{}",
            words(5)
        );
        assert!(
            words(6).contains("the vault is not a module's to reach"),
            "{}",
            words(6)
        );
    }

    #[test]
    fn what_a_view_asked_is_never_answered_to_its_successor_nor_after_its_terminal_left() {
        let (mut broker, plugin, mut views, one, two) = two_terminals();
        one.will_send("shop", 7, "list", b"");
        two.will_send("shop", 7, "list", b"");
        poke(&mut broker, &mut views, 1);
        poke(&mut broker, &mut views, 2);
        carry(&mut broker, &mut views);
        let (first, second) = (asked_of(&plugin)[0].0, asked_of(&plugin)[1].0);
        // Terminal 1's view is started again; terminal 2 leaves.
        let again = Fake::default();
        views.start(1, "shop", Box::new(again.clone()), "alice", "c0ffee");
        views.end_seat(2);
        assert!(views.has(1, "shop") && !views.has(2, "shop"));
        plugin.will_reply(first, OK, b"late");
        plugin.will_reply(second, OK, b"late");
        plugin.will_send(VIEWS, 0, "changed", b"");
        poke(&mut broker, &mut views, 0);
        let (_, rest) = carry(&mut broker, &mut views);
        assert!(
            again.replies(7).is_empty() && one.replies(7).is_empty() && two.replies(7).is_empty()
        );
        assert_eq!(
            rest.iter().filter(|m| m.in_reply_to.is_some()).count(),
            2,
            "both replies are nobody's"
        );
        assert_eq!(
            (
                again.heard("changed"),
                one.heard("changed"),
                two.heard("changed")
            ),
            (1, 0, 0)
        );
    }

    #[test]
    fn a_stream_a_view_let_go_of_is_no_longer_delivered_and_is_withdrawn_at_the_plugin() {
        let (mut broker, plugin, mut views, one, two) = two_terminals();
        // Both terminals' views number theirs 9.
        one.will_send("shop", 9, "watch", b"");
        two.will_send("shop", 9, "watch", b"");
        poke(&mut broker, &mut views, 1);
        poke(&mut broker, &mut views, 2);
        carry(&mut broker, &mut views);
        let (number, other) = (asked_of(&plugin)[0].0, asked_of(&plugin)[1].0);
        one.will_send(HOST, 0, CANCEL, &psio::to_pssz(&9u64));
        poke(&mut broker, &mut views, 1);
        let (calls, _) = carry(&mut broker, &mut views);
        assert!(
            calls.is_empty(),
            "letting go is not a call about the screen"
        );
        assert_eq!(
            plugin.withdrawn(),
            [number],
            "the plugin is told, of that terminal's request only"
        );
        assert_eq!(broker.open_requests(), 1);
        plugin.will_reply(number, NEXT, b"more");
        plugin.will_reply(other, NEXT, b"more");
        poke(&mut broker, &mut views, 0);
        carry(&mut broker, &mut views);
        assert!(one.replies(9).is_empty());
        assert_eq!(two.replies(9).len(), 1);
    }

    #[test]
    fn what_a_view_that_ended_had_asked_is_withdrawn_at_the_plugin() {
        // Started again; its terminal left; it trapped.
        for how in 0..3 {
            let (mut broker, plugin, mut views, one, two) = two_terminals();
            one.will_send("shop", 9, "watch", b"");
            two.will_send("shop", 9, "watch", b"");
            poke(&mut broker, &mut views, 1);
            poke(&mut broker, &mut views, 2);
            carry(&mut broker, &mut views);
            let (number, other) = (asked_of(&plugin)[0].0, asked_of(&plugin)[1].0);
            match how {
                0 => views.start(1, "shop", Box::new(Fake::streams()), "alice", "c0ffee"),
                1 => views.end_seat(1),
                _ => {
                    *one.trap.borrow_mut() = true;
                    poke(&mut broker, &mut views, 1);
                }
            }
            carry(&mut broker, &mut views);
            assert_eq!(plugin.withdrawn(), [number], "case {how}");
            assert_eq!(broker.open_requests(), 1, "case {how}");
            plugin.will_reply(other, NEXT, b"more");
            poke(&mut broker, &mut views, 0);
            carry(&mut broker, &mut views);
            assert_eq!(
                two.replies(9).len(),
                1,
                "case {how}: the other terminal's goes on"
            );
        }
    }

    /// (The contracts are the library's two: the one a module is of that
    /// names none, and the one that carries streams. The refusal says both
    /// numbers, whatever they are.)
    #[test]
    fn a_view_of_the_contract_without_streams_is_not_handed_more_than_one_answer() {
        let (mut broker, plugin, mut views, _one, two) = two_terminals();
        let old = Fake::default();
        views.start(1, "shop", Box::new(old.clone()), "alice", "c0ffee");
        old.will_send("shop", 9, "watch", b"");
        two.will_send("shop", 9, "watch", b"");
        poke(&mut broker, &mut views, 1);
        poke(&mut broker, &mut views, 2);
        carry(&mut broker, &mut views);
        let (number, other) = (asked_of(&plugin)[0].0, asked_of(&plugin)[1].0);
        plugin.will_reply(number, NEXT, b"a");
        plugin.will_reply(number, NEXT, b"b");
        plugin.will_reply(other, NEXT, b"a");
        poke(&mut broker, &mut views, 0);
        carry(&mut broker, &mut views);
        let replies = old.replies(9);
        assert_eq!(replies.len(), 1, "{replies:?}");
        assert_eq!(replies[0].0, ERROR);
        let why = psio::from_pssz::<String>(&replies[0].1).unwrap();
        assert_eq!(
            why,
            format!(
                "host: shop answers this more than once, which only a module of contract {CONTRACT_STREAMS} is answered: shop/view is of contract {}",
                psibase_client_plugin::CONTRACT
            )
        );
        assert_eq!(plugin.withdrawn(), [number]);
        // The view that carries streams, on the other terminal, is handed its item.
        assert_eq!(two.replies(9), [(NEXT.to_string(), b"a".to_vec())]);
        // One answer is handed to it as it always was.
        old.will_send("shop", 10, "list", b"");
        poke(&mut broker, &mut views, 1);
        carry(&mut broker, &mut views);
        let number = asked_of(&plugin).last().unwrap().0;
        plugin.will_reply(number, OK, b"all");
        poke(&mut broker, &mut views, 0);
        carry(&mut broker, &mut views);
        assert_eq!(old.replies(10), [(OK.to_string(), b"all".to_vec())]);
    }

    #[test]
    fn a_view_that_traps_is_stopped_and_the_other_terminals_view_goes_on() {
        let (mut broker, plugin, mut views, one, two) = two_terminals();
        *one.trap.borrow_mut() = true;
        poke(&mut broker, &mut views, 1);
        assert!(!views.has(1, "shop") && views.has(2, "shop"));
        assert!(
            views
                .log
                .iter()
                .any(|line| line.contains("shop/view stopped")),
            "{:?}",
            views.log
        );
        plugin.will_send(VIEWS, 0, "changed", b"");
        poke(&mut broker, &mut views, 0);
        carry(&mut broker, &mut views);
        assert_eq!((one.heard("changed"), two.heard("changed")), (0, 1));
    }

    /// WHAT A VIEW RUN OUTSIDE THE BROKER LENDS IS THE BROKER'S TO REFUSE,
    /// as a member's is: the view's envelope goes in as the view sent it.
    /// Of four messages a terminal's view sends its plugin in one go, two
    /// requests and two that want no answer, alike in pairs but for the
    /// list: the request that lends is answered the broker's words, the
    /// message that lends is answered nothing, and the plugin is handed
    /// neither; the two that lend nothing are delivered, and what is
    /// delivered lends nothing.
    #[test]
    fn what_a_view_run_outside_the_broker_lends_is_refused_by_the_broker_and_its_plugin_is_handed_none_of_it(
    ) {
        let (mut broker, plugin, mut views, one, _two) = two_terminals();
        let lends = Some(vec![psibase_client_plugin::AccountNumber::from_text(
            "alice",
        )
        .unwrap()]);
        let sends = |request: u64, method: &str, lends: &Option<Vec<_>>| Envelope {
            instance: one.instance(),
            request,
            to: "shop".to_string(),
            method: method.to_string(),
            body: vec![request as u8],
            lends: lends.clone(),
            ..Envelope::default()
        };
        let before = (plugin.got().len(), broker.counters.refused);
        one.will_say(sends(7, "buy", &lends));
        one.will_say(sends(8, "look", &None));
        one.will_say(sends(0, "note", &lends));
        one.will_say(sends(0, "heard", &None));
        poke(&mut broker, &mut views, 1);
        carry(&mut broker, &mut views);
        let handed: Vec<(String, Vec<u8>, bool)> = plugin.got()[before.0..]
            .iter()
            .map(|e| (e.method.clone(), e.body.clone(), e.lends.is_none()))
            .collect();
        let answered: Vec<(String, String)> = one
            .replies(7)
            .into_iter()
            .map(|(how, said)| (how, psio::from_pssz::<String>(&said).unwrap_or_default()))
            .collect();
        assert_eq!(
            (
                answered,
                one.replies(8),
                handed,
                broker.counters.refused - before.1
            ),
            (
                vec![(
                    ERROR.to_string(),
                    psibase_broker::broker::LENDS_NOT_BUILT.to_string()
                )],
                vec![],
                vec![
                    ("look".to_string(), vec![8], true),
                    ("heard".to_string(), vec![0], true)
                ],
                2
            )
        );
    }
}
