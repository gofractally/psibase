//! SHOWING STORED ACTIONS, as the broker takes a show from a plugin and
//! hands it to its host.
//!
//! The shows and their refusals are THE PLUGIN LIBRARY'S OWN CASES
//! (`rust/psibase_client_plugin/tests/data/packed-show.json`): the bytes a
//! module built on the library sends, and the words the library refuses a
//! list in. The broker is held to the same bytes and says the same words.
//!
//! What the broker hands its host is one packed record
//! (`psibase_broker::show::Show`); its cases are written to
//! `tests/data/packed-show-record.json` for every host's test.

use pcp::envelope::{Envelope, ERROR, OK};
use pcp::host::{Stored, MAX_SHOWN_BYTES, SHOW_STORED};
use pcp::{account, method, AccountNumber};
use psibase_broker::broker::{LOAD_PLUGIN, MAX_LOAD_WAITS, REQUEST_TIMEOUT_MS};
use psibase_broker::live::{LiveCalls, LiveOut};
use psibase_broker::show::{Show, ShowItem, MAX_OPEN_TICKETS, MAX_OPEN_TICKETS_OF_ONE_APP};
use psibase_broker::{Broker, HostCall, ModuleIo};
use psibase_client_plugin as pcp;
use psio::JsonText;
use std::cell::RefCell;
use std::rc::Rc;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

fn number(digits: &str) -> u64 {
    digits.parse().expect("decimal digits")
}

// ---- a played module ----

#[derive(Default)]
struct Script {
    seen: Vec<Envelope>,
    /// Sent after the next delivery.
    to_send: Vec<Envelope>,
    /// It has the method by which an app says what a stored action is.
    shows: bool,
    /// It says it answers a request more than once (contract 6).
    streams: bool,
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
            sent.instance = envelope.instance;
        }
        Ok(out)
    }
    fn has_method(&self, name: &str) -> bool {
        self.0.borrow().shows && name == SHOW_STORED
    }
    fn contract(&self) -> u32 {
        match self.0.borrow().streams {
            true => pcp::CONTRACT_STREAMS,
            false => pcp::CONTRACT,
        }
    }
}

impl Played {
    /// A plugin that says what a stored action of its app is.
    fn that_shows() -> Played {
        let played = Played::default();
        played.0.borrow_mut().shows = true;
        played
    }
    /// The same, of the contract that answers a live query.
    fn that_shows_and_streams() -> Played {
        let played = Played::that_shows();
        played.0.borrow_mut().streams = true;
        played
    }
    fn send_next(&self, envelope: Envelope) {
        self.0.borrow_mut().to_send.push(envelope);
    }
    fn last(&self) -> Envelope {
        self.0.borrow().seen.last().cloned().expect("a delivery")
    }
    /// What it was answered to its request `local`, where it was: the
    /// reply's method and, of a failure, its words.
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
    /// The answer to its request `local`, where it was answered: the
    /// reply's method and its body as it came.
    fn answered(&self, local: u64) -> Option<(String, Vec<u8>)> {
        self.0
            .borrow()
            .seen
            .iter()
            .rev()
            .find(|e| e.in_reply_to == Some(local))
            .map(|reply| (reply.method.clone(), reply.body.clone()))
    }
}

/// A module that says nothing of its methods: what the broker is told of
/// it is what every module is told of by default.
struct Unasked;

impl ModuleIo for Unasked {
    fn deliver(&mut self, _envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        Ok(Vec::new())
    }
}

fn call(to: &str, method: &str, request: u64) -> Envelope {
    Envelope {
        to: to.into(),
        method: method.into(),
        request,
        ..Envelope::default()
    }
}

/// A host call made while serving the request `serving` (0: none).
fn host_call(method: &str, request: u64, body: Vec<u8>, serving: u64) -> Envelope {
    Envelope {
        body,
        on_behalf_of: Some(serving),
        ..call("host", method, request)
    }
}

/// Delivers something to `address` so that what the test lined up is sent.
fn poke(broker: &mut Broker, address: &str) -> Vec<HostCall> {
    broker.notify(address, "poke", vec![]);
    broker.pump()
}

/// A failure in these words.
fn failed(words: &str) -> Option<(String, String)> {
    Some((ERROR.to_string(), words.to_string()))
}

/// The answer that a show was taken.
fn taken() -> Option<(String, String)> {
    Some((OK.to_string(), String::new()))
}

/// The shows a host was handed in one pass: each call's number and its
/// record, where the body reads as one and packs again to the same bytes.
fn shows_in(calls: &[HostCall]) -> Vec<(u64, Show)> {
    calls
        .iter()
        .filter(|call| call.method == "show")
        .filter_map(|call| {
            let record: Show = psio::from_pssz(&call.body).ok()?;
            (psio::to_pssz(&record) == call.body).then_some((call.id, record))
        })
        .collect()
}

/// The tickets of a record, in its order.
fn tickets(show: &Show) -> Vec<u64> {
    show.items.iter().map(|item| item.ticket).collect()
}

/// The apps `load_plugin` was asked for in one pass, in the order asked.
fn asked_to_load(calls: &[HostCall]) -> Vec<String> {
    calls
        .iter()
        .filter(|call| call.method == LOAD_PLUGIN)
        .map(|call| call.app.clone())
        .collect()
}

/// `board`'s own page asked its plugin something, and the plugin serves
/// that request.
struct Asked {
    broker: Broker,
    board: Played,
    /// The page's request, as the host numbers it,
    root: u64,
    /// and as the plugin is serving it.
    serving: u64,
}

fn a_page_asked() -> Asked {
    let mut broker = Broker::new("alice", "c");
    let board = Played::default();
    broker.add_plugin("board", Box::new(board.clone()));
    broker.pump();
    let root = broker.request_as("board/view", "board", "open", vec![]);
    broker.pump();
    let serving = board.last().request;
    Asked {
        broker,
        board,
        root,
        serving,
    }
}

impl Asked {
    /// The plugin asks the host, under its number `local`, to show what
    /// `body` holds, for the request it serves. What the host is handed.
    fn shows(&mut self, local: u64, body: Vec<u8>) -> Vec<HostCall> {
        self.board
            .send_next(host_call("show", local, body, self.serving));
        poke(&mut self.broker, "board")
    }
    /// The same for a list, packed as the library packs the call's body;
    /// the one show the host is handed for it (its number, its record).
    fn shows_list(&mut self, local: u64, list: &[Stored]) -> Option<(u64, Show)> {
        let calls = self.shows(local, body_of(list));
        shows_in(&calls).pop()
    }
    fn add(&mut self, app: &str, plugin: Played) {
        self.broker.add_plugin(app, Box::new(plugin));
        self.broker.pump();
    }
    /// `app`'s own page asks that app's plugin something at the same
    /// broker, and the plugin serves that request.
    fn page_of(&mut self, app: &'static str) -> Other {
        let plugin = Played::default();
        self.add(app, plugin.clone());
        let view = format!("{app}/view");
        self.broker.request_as(&view, app, "open", vec![]);
        self.broker.pump();
        let serving = plugin.last().request;
        Other {
            app,
            plugin,
            serving,
        }
    }
    /// That app's plugin asks the host, under its number `local`, to show
    /// a list for the request it serves; the one show the host is handed
    /// for it.
    fn shows_of(&mut self, other: &Other, local: u64, list: &[Stored]) -> Option<(u64, Show)> {
        other
            .plugin
            .send_next(host_call("show", local, body_of(list), other.serving));
        let calls = poke(&mut self.broker, other.app);
        shows_in(&calls).pop()
    }
    /// The host says that a show it was handed was taken at `place`.
    /// Whether it was handed one.
    fn takes(&mut self, handed: Option<(u64, Show)>, place: u64) -> bool {
        if let Some((id, _)) = &handed {
            self.broker.show_taken(*id, place);
        }
        handed.is_some()
    }
}

/// Another app whose own page asked ([`Asked::page_of`]).
struct Other {
    app: &'static str,
    plugin: Played,
    /// The page's request as the plugin is serving it.
    serving: u64,
}

/// What a plugin is told for a show over the most shown at once,
const THE_MOST: &str = "host: show: at most 64 stored actions are shown at once";
/// and for one over its own app's share of them.
const ONE_APPS_SHARE: &str =
    "host: show: at most 32 stored actions of one app's shows are shown at once";

/// An account whose name is too long to be coded exactly: its number
/// spells no name.
const SPELLS_NO_NAME: AccountNumber = account!("abcdefghijklmnopqrstuvwx");

/// A stored action of `service`.
fn of(service: AccountNumber) -> Stored {
    Stored {
        service,
        method: method!("transfer"),
        data: vec![0, 7, 0],
        sender: account!("alice"),
    }
}

/// The body of the call `show` for a list.
fn body_of(list: &[Stored]) -> Vec<u8> {
    psio::to_pssz(&(list.to_vec(),))
}

// ---- the library's cases ----

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct StoredRow {
    name: String,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct ShowRow {
    name: String,
    stored: Vec<String>,
    body: String,
    refused: Option<String>,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct LengthRow {
    name: String,
    like: String,
    data_lengths: Vec<String>,
    body_length: String,
    refused: Option<String>,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct Library {
    stored: Vec<StoredRow>,
    shows: Vec<ShowRow>,
    by_length: Vec<LengthRow>,
}

fn library() -> Library {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../psibase_client_plugin/tests/data/packed-show.json"
    );
    psio::from_json(&std::fs::read_to_string(path).expect("the library's cases")).unwrap()
}

/// What a module is told for a list the library refuses in `words`.
fn in_the_librarys(words: &Option<String>) -> Option<(String, String)> {
    words
        .as_ref()
        .and_then(|words| failed(&format!("host: show: {words}")))
}

/// EVERY SHOW OF THE LIBRARY'S FILE, sent as the bytes the file states: a
/// list within a show's bounds is handed to the host as one record with an
/// item for each stored action, and the plugin is not answered before the
/// host says; a list outside them is refused to the plugin in the
/// library's own words, and no host is handed it.
#[test]
fn each_show_of_the_librarys_file_is_taken_or_refused_in_the_librarys_words() {
    let library = library();
    let mut seen = Vec::new();
    let mut expected = Vec::new();
    for case in &library.shows {
        let mut at = a_page_asked();
        let calls = at.shows(5, unhex(&case.body));
        let handed: Vec<usize> = shows_in(&calls)
            .iter()
            .map(|(_, show)| show.items.len())
            .collect();
        seen.push((case.name.clone(), handed, at.board.heard(5)));
        expected.push((
            case.name.clone(),
            match case.refused {
                None => vec![case.stored.len()],
                Some(_) => Vec::new(),
            },
            in_the_librarys(&case.refused),
        ));
    }
    assert_eq!(
        (
            seen.len(),
            seen.iter().filter(|(_, _, said)| said.is_some()).count(),
            seen
        ),
        (8, 4, expected)
    );
}

/// THE MOST BYTES OF A SHOW, by the library's cases that are too long to
/// write out: a body of exactly the most is handed to the host, and one of
/// a byte more is refused in the library's words.
#[test]
fn a_show_of_exactly_the_most_bytes_is_taken_and_one_of_a_byte_more_is_refused() {
    let library = library();
    let mut seen = Vec::new();
    let mut expected = Vec::new();
    for case in &library.by_length {
        let like: Stored = library
            .stored
            .iter()
            .find(|row| row.name == case.like)
            .map(|row| psio::from_pssz(&unhex(&row.packed)).expect("a stored action"))
            .expect("the stored action a case is like");
        let list: Vec<Stored> = case
            .data_lengths
            .iter()
            .map(|length| Stored {
                data: vec![0; number(length) as usize],
                ..like.clone()
            })
            .collect();
        let body = body_of(&list);
        let length = body.len();
        let mut at = a_page_asked();
        let calls = at.shows(5, body);
        let handed: Vec<usize> = shows_in(&calls)
            .iter()
            .map(|(_, show)| show.items.len())
            .collect();
        seen.push((case.name.clone(), length, handed, at.board.heard(5)));
        expected.push((
            case.name.clone(),
            number(&case.body_length) as usize,
            match case.refused {
                None => vec![list.len()],
                Some(_) => Vec::new(),
            },
            in_the_librarys(&case.refused),
        ));
    }
    assert_eq!(
        (
            seen.iter()
                .map(|(_, length, _, _)| *length)
                .collect::<Vec<_>>(),
            seen
        ),
        (
            vec![
                MAX_SHOWN_BYTES,
                MAX_SHOWN_BYTES + 1,
                MAX_SHOWN_BYTES,
                MAX_SHOWN_BYTES + 1
            ],
            expected
        )
    );
}

/// THE LENGTH IS ASKED OF THE BYTES THAT CAME, BEFORE ANYTHING IS
/// UNPACKED: a body of one byte more than the most that is no list at all
/// is refused for its length, and the same bytes less one, which are
/// within the most, are refused as a call that does not read.
#[test]
fn a_body_over_the_most_is_refused_for_its_length_before_it_is_unpacked() {
    let mut at = a_page_asked();
    let over = at.shows(5, vec![0xff; MAX_SHOWN_BYTES + 1]);
    let within = at.shows(6, vec![0xff; MAX_SHOWN_BYTES]);
    assert_eq!(
        (
            shows_in(&over).len(),
            at.board.heard(5),
            shows_in(&within).len(),
            at.board.heard(6)
        ),
        (
            0,
            failed("host: show: the stored actions of one show are at most 8 MiB packed"),
            0,
            failed("host: show: unreadable arguments")
        )
    );
}

// ---- who may show ----

/// A SHOW IS TAKEN ONLY FROM A PLUGIN THAT SERVES A CALL ITS OWN APP'S
/// PAGE MADE. A plugin that shows of its own accord, and a plugin that
/// serves another app's plugin (the page asked `board`, and `board` asked
/// `lists`), are refused in words and no host is handed the show; `board`
/// itself, serving its page, is taken. A show sent as a notification is
/// answered nothing, handed to no host, and counted.
#[test]
fn a_show_is_taken_only_from_a_plugin_that_serves_a_call_its_own_page_made() {
    const WORDS: &str = "host: show: stored actions are shown for a call the app's own page made";
    let list = [of(account!("tokens"))];
    let mut at = a_page_asked();
    at.board.send_next(host_call("show", 5, body_of(&list), 0));
    let of_its_own_accord = poke(&mut at.broker, "board");
    let lists = Played::default();
    at.add("lists", lists.clone());
    at.board.send_next(Envelope {
        on_behalf_of: Some(at.serving),
        ..call("lists", "rows", 9)
    });
    poke(&mut at.broker, "board");
    let asked = lists.last();
    lists.send_next(host_call("show", 6, body_of(&list), asked.request));
    let for_another = poke(&mut at.broker, "lists");
    let before = at.broker.counters.refused;
    at.board
        .send_next(host_call("show", 0, body_of(&list), at.serving));
    let as_a_notification = poke(&mut at.broker, "board");
    let counted = at.broker.counters.refused - before;
    let for_its_page = at.shows(7, body_of(&list));
    assert_eq!(
        (
            (shows_in(&of_its_own_accord).len(), at.board.heard(5)),
            (
                asked.method.as_str(),
                shows_in(&for_another).len(),
                lists.heard(6)
            ),
            (shows_in(&as_a_notification).len(), counted),
            (shows_in(&for_its_page).len(), at.board.heard(7)),
        ),
        (
            (0, failed(WORDS)),
            ("rows", 0, failed(WORDS)),
            (0, 1),
            (1, None),
        )
    );
}

/// AND FOR A CALL, NOT FOR A LIVE QUERY. `board`'s own page opens a live
/// query on its plugin, and the plugin, serving the query, makes a show:
/// it is refused in the same words and no host is handed it. The same
/// plugin, serving a call of the same page, makes the same show: the
/// host is handed it.
#[test]
fn a_show_made_while_a_live_query_of_the_apps_own_page_is_served_is_refused() {
    const WORDS: &str = "host: show: stored actions are shown for a call the app's own page made";
    let list = [of(account!("tokens"))];
    let mut broker = Broker::new("alice", "c");
    let board = Played::that_shows_and_streams();
    broker.add_plugin("board", Box::new(board.clone()));
    broker.pump();
    let opened = LiveCalls::default().open(&mut broker, "board", b"q:");
    broker.pump();
    let query = board.last();
    board.send_next(host_call("show", 5, body_of(&list), query.request));
    let in_the_query = poke(&mut broker, "board");
    broker.request_as("board/view", "board", "open", vec![]);
    broker.pump();
    let call = board.last();
    board.send_next(host_call("show", 6, body_of(&list), call.request));
    let in_a_call = poke(&mut broker, "board");
    assert_eq!(
        (
            opened.is_ok(),
            (
                query.method.as_str(),
                shows_in(&in_the_query).len(),
                board.heard(5)
            ),
            (
                call.method.as_str(),
                shows_in(&in_a_call).len(),
                board.heard(6)
            ),
        ),
        (
            true,
            (pcp::live::METHOD, 0, failed(WORDS)),
            ("open", 1, None),
        )
    );
}

// ---- whose each item is, and whether its app says what it is ----

/// EACH ITEM NAMES THE APP IT BELONGS TO AND WHETHER THAT APP'S PLUGIN
/// SAYS WHAT IT IS, with a ticket of its own, under the page's request.
/// An action of the code-setting service is `accounts`'s. The app's plugin
/// says what a stored action is where it has the method for it; it does
/// not where the plugin has no such method, where the module says nothing
/// of its methods, where the app has no plugin here, and where the
/// service's number spells no name.
#[test]
fn each_item_names_the_app_it_belongs_to_and_whether_that_apps_plugin_says_what_it_is() {
    let mut at = a_page_asked();
    at.add("tokens", Played::that_shows());
    at.add("accounts", Played::that_shows());
    at.add("symbol", Played::default());
    at.broker.add_plugin("lists", Box::new(Unasked));
    at.broker.pump();
    let handed = at.shows_list(
        5,
        &[
            of(account!("tokens")),
            of(account!("setcode")),
            of(account!("symbol")),
            of(account!("lists")),
            of(account!("nobody-here")),
            of(SPELLS_NO_NAME),
            of(account!("tokens")),
        ],
    );
    assert_eq!(
        handed.map(|(_, show)| show),
        Some(Show {
            root: at.root,
            items: vec![
                ShowItem {
                    ticket: 1,
                    app: account!("tokens"),
                    says: true
                },
                ShowItem {
                    ticket: 2,
                    app: account!("accounts"),
                    says: true
                },
                ShowItem {
                    ticket: 3,
                    app: account!("symbol"),
                    says: false
                },
                ShowItem {
                    ticket: 4,
                    app: account!("lists"),
                    says: false
                },
                ShowItem {
                    ticket: 5,
                    app: account!("nobody-here"),
                    says: false
                },
                ShowItem {
                    ticket: 6,
                    app: SPELLS_NO_NAME,
                    says: false
                },
                ShowItem {
                    ticket: 7,
                    app: account!("tokens"),
                    says: true
                },
            ],
        })
    );
}

// ---- a host that loads plugins in its own time ----

/// WHERE THE HOST LOADS PLUGINS, A SHOW WAITS FOR EACH OWNING APP'S
/// PLUGIN. The host is asked once for each app that is not started (none
/// for a number that spells no name), the show is handed out only when
/// the host has said of every one, and each item says then what is so: an
/// app the host added says by its plugin's method, an app the host has no
/// plugin for does not say. A show that was handed out is the host's to
/// answer in its own time: no request's time ends it.
#[test]
fn where_the_host_loads_plugins_a_show_waits_for_each_owning_apps_plugin() {
    let mut at = a_page_asked();
    at.broker.set_host_loads_plugins(true);
    let first = at.shows(
        5,
        body_of(&[
            of(account!("tokens")),
            of(account!("setcode")),
            of(account!("symbol")),
            of(SPELLS_NO_NAME),
            of(account!("tokens")),
        ]),
    );
    at.broker
        .add_plugin("tokens", Box::new(Played::that_shows()));
    at.broker.plugin_loaded("tokens", true);
    at.broker.plugin_loaded("symbol", false);
    let still_waits = at.broker.pump();
    at.broker
        .add_plugin("accounts", Box::new(Played::that_shows()));
    at.broker.plugin_loaded("accounts", true);
    let then = shows_in(&at.broker.pump());
    at.broker.expire(REQUEST_TIMEOUT_MS * 2, 0);
    let after_a_requests_time = at.board.heard(5);
    for (id, _) in &then {
        at.broker.show_taken(*id, 1);
    }
    assert_eq!(
        (
            (asked_to_load(&first), shows_in(&first).len()),
            (asked_to_load(&still_waits), shows_in(&still_waits).len()),
            then.iter()
                .map(|(_, show)| show.items.iter().map(|item| item.says).collect())
                .collect::<Vec<Vec<bool>>>(),
            after_a_requests_time,
            at.board.heard(5),
        ),
        (
            (
                vec![
                    "tokens".to_string(),
                    "accounts".to_string(),
                    "symbol".to_string()
                ],
                0
            ),
            (Vec::<String>::new(), 0),
            vec![vec![true, true, false, false, true]],
            None,
            taken(),
        )
    );
}

/// A SHOW THAT WAITS FOR A PLUGIN HAS A REQUEST'S TIME: the host says
/// nothing of the app, and when the time is up the plugin is told so in
/// the words of any request whose time is up. What the host says later,
/// also before another pass, finds nothing waiting: no host is handed a
/// show nobody waits for.
#[test]
fn a_show_that_waits_for_a_plugin_has_a_requests_time() {
    let mut at = a_page_asked();
    at.broker.set_host_loads_plugins(true);
    let first = at.shows(5, body_of(&[of(account!("tokens"))]));
    at.broker.expire(REQUEST_TIMEOUT_MS - 1, 0);
    let before_the_time = at.board.heard(5);
    at.broker.expire(REQUEST_TIMEOUT_MS, 0);
    let at_the_time = at.board.heard(5);
    at.broker
        .add_plugin("tokens", Box::new(Played::that_shows()));
    at.broker.plugin_loaded("tokens", true);
    let late = at.broker.pump();
    assert_eq!(
        (
            asked_to_load(&first),
            before_the_time,
            at_the_time,
            shows_in(&late).len()
        ),
        (vec!["tokens".to_string()], None, failed("timed out"), 0)
    );
}

/// A SHOW WHOSE TIME IS UP WAITS NO MORE, from that moment and not from
/// the next pass. The page asks again later, so the plugin serves a
/// request whose time is not up. Then the next show of an action of the
/// same app has the host asked for that app again, and so has the next
/// call to the app: neither takes the host as asked by a show that is
/// over. And a pass keeps nothing of it.
#[test]
fn a_show_whose_time_is_up_waits_no_more_and_the_host_is_asked_for_its_app_again() {
    let after = |then: &dyn Fn(&mut Asked) -> Vec<HostCall>| {
        let mut at = a_page_asked();
        at.broker.set_host_loads_plugins(true);
        let first = at.shows(5, body_of(&[of(account!("tokens"))]));
        at.broker.expire(REQUEST_TIMEOUT_MS / 2, 0);
        at.root = at.broker.request_as("board/view", "board", "open", vec![]);
        at.broker.pump();
        at.serving = at.board.last().request;
        at.broker.expire(REQUEST_TIMEOUT_MS, 0);
        let next = then(&mut at);
        (
            asked_to_load(&first),
            at.board.heard(5),
            asked_to_load(&next),
            at.broker.shows_kept(),
        )
    };
    let a_show = after(&|at| at.shows(6, body_of(&[of(account!("tokens"))])));
    let a_call = after(&|at| {
        at.board.send_next(Envelope {
            on_behalf_of: Some(at.serving),
            ..call("tokens", "rows", 9)
        });
        poke(&mut at.broker, "board")
    });
    let a_pass = after(&|at| at.broker.pump());
    let tokens = vec!["tokens".to_string()];
    assert_eq!(
        (a_show, a_call, a_pass),
        (
            (tokens.clone(), failed("timed out"), tokens.clone(), 1),
            (tokens.clone(), failed("timed out"), tokens.clone(), 0),
            (tokens, failed("timed out"), Vec::new(), 0),
        )
    );
}

/// A SHOW THAT WAITS IS ONE OF THE CALLS THAT WAIT FOR A PLUGIN, and
/// there are only so many in all. With the most of calls waiting, a show
/// that would wait is refused in that bound's words and the host is not
/// asked for its app; with a show waiting, the most less one of calls
/// wait beside it and one more is refused.
#[test]
fn a_show_that_waits_is_one_of_the_calls_that_wait_for_a_plugin() {
    const WORDS: &str = "too many calls wait for a client plugin to be loaded";
    let most = MAX_LOAD_WAITS as u64;
    let calls_wait = |at: &mut Asked| {
        for n in 0..most {
            at.board.send_next(Envelope {
                on_behalf_of: Some(at.serving),
                ..call("tokens", "rows", 100 + n)
            });
        }
        poke(&mut at.broker, "board")
    };
    // The calls first, then the show.
    let mut at = a_page_asked();
    at.broker.set_host_loads_plugins(true);
    calls_wait(&mut at);
    let the_show = at.shows(5, body_of(&[of(account!("symbol"))]));
    let show_over = (
        at.board.heard(100 + most - 1),
        asked_to_load(&the_show),
        at.board.heard(5),
    );
    // The show first, then the calls.
    let mut at = a_page_asked();
    at.broker.set_host_loads_plugins(true);
    let the_show = at.shows(5, body_of(&[of(account!("symbol"))]));
    calls_wait(&mut at);
    let call_over = (
        asked_to_load(&the_show),
        at.board.heard(5),
        at.board.heard(100 + most - 2),
        at.board.heard(100 + most - 1),
    );
    assert_eq!(
        (show_over, call_over),
        (
            (None, Vec::<String>::new(), failed(WORDS)),
            (vec!["symbol".to_string()], None, None, failed(WORDS)),
        )
    );
}

// ---- tickets and where a show was taken ----

/// A SHOW IS KEPT WHEN THE HOST SAYS WHERE IT WAS TAKEN, and only then is
/// the plugin answered. A ticket's number is used once. A second show
/// taken at the same place ends the first's tickets; another place's are
/// its own; a place that is gone ends its tickets; and a show of nothing
/// ends what its place held and opens none.
#[test]
fn a_show_is_kept_where_the_host_says_it_was_taken_and_a_second_there_ends_the_first() {
    let tokens = of(account!("tokens"));
    let mut at = a_page_asked();
    let mut handed = Vec::new();
    let mut open = Vec::new();
    let (first, show) = at
        .shows_list(5, &[tokens.clone(), tokens.clone(), tokens.clone()])
        .expect("a show");
    handed.push(tickets(&show));
    let before_the_host_says = (at.board.heard(5), at.broker.open_tickets());
    at.broker.show_taken(first, 7);
    let once_it_said = (at.board.heard(5), at.broker.open_tickets());
    let (second, show) = at
        .shows_list(6, &[tokens.clone(), tokens.clone()])
        .expect("a show");
    handed.push(tickets(&show));
    at.broker.show_taken(second, 7);
    open.push(at.broker.open_tickets());
    let (third, show) = at.shows_list(7, &[tokens.clone()]).expect("a show");
    handed.push(tickets(&show));
    at.broker.show_taken(third, 8);
    open.push(at.broker.open_tickets());
    at.broker.place_gone(7);
    open.push(at.broker.open_tickets());
    let (fourth, show) = at.shows_list(8, &[]).expect("a show");
    handed.push(tickets(&show));
    at.broker.show_taken(fourth, 8);
    open.push(at.broker.open_tickets());
    assert_eq!(
        (before_the_host_says, once_it_said, handed, open),
        (
            (None, 0),
            (taken(), 3),
            vec![vec![1, 2, 3], vec![4, 5], vec![6], vec![]],
            vec![2, 3, 1, 0],
        )
    );
}

/// A SHOW THAT WAS TAKEN IS ANSWERED WITH NO BYTES. The library's `show`
/// is a call with no result: it takes an answer of no bytes and no other,
/// and a plugin is told a failure for any byte more.
#[test]
fn a_show_that_was_taken_is_answered_with_no_bytes() {
    let mut at = a_page_asked();
    let (call, _) = at.shows_list(5, &[of(account!("tokens"))]).expect("a show");
    at.broker.show_taken(call, 7);
    assert_eq!(at.board.answered(5), Some((OK.to_string(), Vec::new())));
}

/// THE BROKER SAYS WHETHER A TAKING STOOD. It stood where the show was
/// handed out and is not answered: its one ticket is open then. It did
/// not, and as many tickets are open as before, for a show that was taken
/// before (said now of another place), for a host call that is no show
/// (which stays open for its own answer), for a number that is no open
/// host call, and for a show whose call is over because its plugin let go
/// of it. (What is looked at here is how many tickets are open, not the
/// place each is open at.) A host that tells somebody of a show has this
/// to go by.
#[test]
fn the_broker_says_whether_the_taking_of_a_show_stood() {
    let list = [of(account!("tokens"))];
    let mut at = a_page_asked();
    let (first, _) = at.shows_list(5, &list).expect("a show");
    let stood = (at.broker.show_taken(first, 7), at.broker.open_tickets());
    let taken_before = (at.broker.show_taken(first, 8), at.broker.open_tickets());
    // A host call of the board's that is no show.
    at.board
        .send_next(host_call("background", 6, vec![], at.serving));
    let other = poke(&mut at.broker, "board")
        .iter()
        .find(|call| call.method == "background")
        .map(|call| call.id)
        .expect("a host call that is no show");
    let no_show = (
        at.broker.show_taken(other, 7),
        at.broker.open_tickets(),
        at.board.heard(6),
    );
    at.broker.host_reply(other, OK, psio::to_pssz(&true));
    let open_for_its_own_answer = at.board.answered(6).map(|(method, _)| method);
    let no_call = (at.broker.show_taken(9_999, 7), at.broker.open_tickets());
    // A show is handed out, and its plugin lets go of the call (as the
    // library does for a task that is dropped) before the host says where
    // it was taken.
    let (third, _) = at.shows_list(7, &list).expect("a show");
    at.board.send_next(Envelope {
        body: psio::to_pssz(&7u64),
        ..call("host", pcp::envelope::CANCEL, 0)
    });
    poke(&mut at.broker, "board");
    let its_call_is_over = (at.broker.show_taken(third, 9), at.broker.open_tickets());
    assert_eq!(
        (
            stood,
            taken_before,
            no_show,
            open_for_its_own_answer,
            no_call,
            its_call_is_over
        ),
        (
            (true, 1),
            (false, 1),
            (false, 1, None),
            Some(OK.to_string()),
            (false, 1),
            (false, 1),
        )
    );
}

/// AT MOST 64 STORED ACTIONS ARE SHOWN AT ONCE, counted when the call
/// comes: the tickets that are open, and those of the shows handed out
/// that the host has not answered. No one app's shows reach it: here two
/// apps' plugins, each serving its own page, hold half each. One more, of
/// a third app's show, is refused in words, and no host is handed it. When
/// a place is gone its tickets count no more.
#[test]
fn at_most_64_stored_actions_are_shown_at_once_with_those_the_host_has_not_answered() {
    let sixteen = vec![of(account!("tokens")); 16];
    let one = [of(account!("tokens"))];
    let mut at = a_page_asked();
    let shop = at.page_of("shop");
    let desk = at.page_of("desk");
    let mut handed_out: Vec<u64> = Vec::new();
    for n in 0..2 {
        handed_out.extend(at.shows_list(10 + n, &sixteen).map(|(id, _)| id));
        handed_out.extend(at.shows_of(&shop, 10 + n, &sixteen).map(|(id, _)| id));
    }
    let while_none_is_answered = at.shows_of(&desk, 20, &one).is_some();
    for (place, id) in handed_out.iter().enumerate() {
        at.broker.show_taken(*id, 100 + place as u64);
    }
    let open = at.broker.open_tickets();
    let while_all_are_open = at.shows_of(&desk, 21, &one).is_some();
    at.broker.place_gone(100);
    let when_a_place_is_gone = at.shows_of(&desk, 22, &sixteen).is_some();
    assert_eq!(
        (
            MAX_OPEN_TICKETS,
            handed_out.len(),
            (while_none_is_answered, desk.plugin.heard(20)),
            open,
            (while_all_are_open, desk.plugin.heard(21)),
            when_a_place_is_gone,
        ),
        (
            64,
            4,
            (false, failed(THE_MOST)),
            64,
            (false, failed(THE_MOST)),
            true
        )
    );
}

/// THE STORED ACTIONS OF THE SHOWS THAT WAIT FOR A PLUGIN ARE COUNTED TOO:
/// with 64 waiting, half of them one app's shows and half another's, one
/// more of a third app's show is refused in the same words, and it does
/// not wait.
#[test]
fn the_stored_actions_of_the_shows_that_wait_for_a_plugin_are_counted_too() {
    let sixteen = vec![of(account!("tokens")); 16];
    let mut at = a_page_asked();
    let shop = at.page_of("shop");
    let desk = at.page_of("desk");
    at.broker.set_host_loads_plugins(true);
    let mut handed = 0;
    for n in 0..2 {
        handed += usize::from(at.shows_list(10 + n, &sixteen).is_some());
        handed += usize::from(at.shows_of(&shop, 10 + n, &sixteen).is_some());
    }
    let one_more = at.shows_of(&desk, 20, &[of(account!("tokens"))]).is_some();
    assert_eq!(
        (
            handed,
            (at.board.heard(11), shop.plugin.heard(11)),
            at.broker.shows_kept(),
            one_more,
            desk.plugin.heard(20)
        ),
        (0, (None, None), 4, false, failed(THE_MOST))
    );
}

/// A SHOW WHOSE PLUGIN WAS STARTED AGAIN IS NOBODY'S. The shows the host
/// was handed and has not answered, as many as one app's shows hold, were
/// asked by a plugin that is started again: what the host says of one
/// afterwards opens nothing, and their stored actions count no more, so
/// the plugin shows as many again for the page's next call.
#[test]
fn a_show_whose_plugin_was_started_again_is_nobodys() {
    let sixteen = vec![of(account!("tokens")); 16];
    let mut at = a_page_asked();
    let handed_out: Vec<u64> = (0..2)
        .filter_map(|n| at.shows_list(10 + n, &sixteen))
        .map(|(id, _)| id)
        .collect();
    at.broker.add_plugin("board", Box::new(at.board.clone()));
    for id in handed_out.iter().take(1) {
        at.broker.show_taken(*id, 7);
    }
    let opened_late = at.broker.open_tickets();
    at.broker.pump();
    at.root = at.broker.request_as("board/view", "board", "open", vec![]);
    at.broker.pump();
    at.serving = at.board.last().request;
    let as_many_again: Vec<bool> = (0..2)
        .map(|n| at.shows_list(20 + n, &sixteen).is_some())
        .collect();
    assert_eq!(
        (handed_out.len(), opened_late, as_many_again),
        (2, 0, vec![true, true])
    );
}

// ---- one asking app's share of the most ----

/// AN APP AT ITS HALF BY SHOWS THE HOST HAS NOT ANSWERED is refused one
/// more in the words of its own share, and no host is handed it. Another
/// app's show of sixteen, and its sixteen again, are handed out
/// meanwhile.
#[test]
fn an_app_at_its_half_by_shows_handed_out_is_refused_and_another_apps_are_taken() {
    let sixteen = vec![of(account!("tokens")); 16];
    let mut at = a_page_asked();
    let shop = at.page_of("shop");
    let own: Vec<bool> = (0..2)
        .map(|n| at.shows_list(10 + n, &sixteen).is_some())
        .collect();
    let one_more = at.shows_list(20, &[of(account!("tokens"))]).is_some();
    let anothers: Vec<bool> = (0..2)
        .map(|n| at.shows_of(&shop, 10 + n, &sixteen).is_some())
        .collect();
    assert_eq!(
        (
            own,
            (one_more, at.board.heard(20)),
            (anothers, shop.plugin.heard(11)),
            at.broker.shows_kept(),
        ),
        (
            vec![true, true],
            (false, failed(ONE_APPS_SHARE)),
            (vec![true, true], None),
            4,
        )
    );
}

/// AN APP AT ITS HALF BY WHAT IS OPEN AT TWO PLACES is refused one more
/// in the same words. Another app's show of sixteen is taken at a place of
/// its own meanwhile, and its sixteen again are handed out while those
/// are open.
#[test]
fn an_app_at_its_half_by_what_is_open_at_two_places_is_refused_and_another_apps_are_taken() {
    let sixteen = vec![of(account!("tokens")); 16];
    let mut at = a_page_asked();
    let shop = at.page_of("shop");
    let own: Vec<bool> = (0..2)
        .map(|n| {
            let handed = at.shows_list(10 + n, &sixteen);
            at.takes(handed, 100 + n)
        })
        .collect();
    let open = at.broker.open_tickets();
    let one_more = at.shows_list(20, &[of(account!("tokens"))]).is_some();
    let handed = at.shows_of(&shop, 10, &sixteen);
    let anothers = at.takes(handed, 200);
    let anothers_again = at.shows_of(&shop, 11, &sixteen).is_some();
    assert_eq!(
        (
            (own, open),
            (one_more, at.board.heard(20)),
            (anothers, shop.plugin.heard(10), at.broker.open_tickets()),
            (anothers_again, shop.plugin.heard(11)),
        ),
        (
            (vec![true, true], 32),
            (false, failed(ONE_APPS_SHARE)),
            (true, taken(), 48),
            (true, None),
        )
    );
}

/// AN APP AT ITS HALF BY SHOWS THAT WAIT FOR A PLUGIN is refused one more
/// in the same words, and that one does not wait. Another app's show of
/// sixteen, and its sixteen again, wait beside them meanwhile.
#[test]
fn an_app_at_its_half_by_shows_that_wait_is_refused_and_another_apps_wait_beside_them() {
    let sixteen = vec![of(account!("tokens")); 16];
    let mut at = a_page_asked();
    let shop = at.page_of("shop");
    at.broker.set_host_loads_plugins(true);
    let mut handed = 0;
    for n in 0..2 {
        handed += usize::from(at.shows_list(10 + n, &sixteen).is_some());
    }
    let own = (at.board.heard(11), at.broker.shows_kept());
    handed += usize::from(at.shows_list(20, &[of(account!("tokens"))]).is_some());
    let one_more = (at.board.heard(20), at.broker.shows_kept());
    for n in 0..2 {
        handed += usize::from(at.shows_of(&shop, 10 + n, &sixteen).is_some());
    }
    assert_eq!(
        (
            handed,
            own,
            one_more,
            (shop.plugin.heard(10), shop.plugin.heard(11)),
            at.broker.shows_kept(),
        ),
        (0, (None, 2), (failed(ONE_APPS_SHARE), 2), (None, None), 4,)
    );
}

/// AN APP AT ONE PLACE SHOWS SIXTEEN, AND SIXTEEN AGAIN WHILE THE FIRST
/// ARE OPEN: where a show is taken is known only when the host answers
/// it, so both count until then, and they are exactly the app's share (the
/// figure its words say). One more meanwhile is refused. Taken at the same
/// place, the second ends the first, and sixteen more are handed out.
#[test]
fn an_app_at_one_place_shows_sixteen_and_sixteen_again_while_the_first_are_open() {
    let sixteen = vec![of(account!("tokens")); 16];
    let mut at = a_page_asked();
    let first = at.shows_list(10, &sixteen);
    let first = at.takes(first, 100);
    let again = at.shows_list(11, &sixteen);
    let one_more = at.shows_list(20, &[of(account!("tokens"))]).is_some();
    let again = at.takes(again, 100);
    let open = at.broker.open_tickets();
    let and_again = at.shows_list(12, &sixteen).is_some();
    assert_eq!(
        (
            MAX_OPEN_TICKETS_OF_ONE_APP,
            (first, again),
            (one_more, at.board.heard(20)),
            open,
            and_again,
        ),
        (32, (true, true), (false, failed(ONE_APPS_SHARE)), 16, true)
    );
}

/// WHAT AN APP HAS COUNTED ENDS WITH ITS PLACE. With sixteen open at each
/// of two places an app shows no sixteen more; when one of the places is
/// gone it does.
#[test]
fn what_an_app_has_counted_ends_with_its_place() {
    let sixteen = vec![of(account!("tokens")); 16];
    let mut at = a_page_asked();
    let mut open = Vec::new();
    for n in 0..2 {
        let handed = at.shows_list(10 + n, &sixteen);
        at.takes(handed, 100 + n);
    }
    open.push(at.broker.open_tickets());
    let while_both_are_there = at.shows_list(20, &sixteen).is_some();
    at.broker.place_gone(100);
    open.push(at.broker.open_tickets());
    let when_one_is_gone = at.shows_list(21, &sixteen).is_some();
    assert_eq!(
        (
            open,
            (while_both_are_there, at.board.heard(20)),
            when_one_is_gone
        ),
        (vec![32, 16], (false, failed(ONE_APPS_SHARE)), true)
    );
}

/// AND WITH THE HOST'S REFUSAL, AND WITH A SHOW NOBODY WAITS FOR. An app
/// at its half by shows handed out shows sixteen more once the host has
/// refused one of them. An app at its half by shows that wait for a
/// plugin has sixteen more wait once the time of those is up (the page
/// asked again meanwhile, so the plugin serves a request whose time is
/// not up).
#[test]
fn what_an_app_has_counted_ends_with_the_hosts_refusal_and_with_a_show_nobody_waits_for() {
    const HOSTS_WORDS: &str = "show: the host's own words";
    let sixteen = vec![of(account!("tokens")); 16];
    let mut at = a_page_asked();
    let first = at.shows_list(10, &sixteen);
    at.shows_list(11, &sixteen);
    let at_its_half = at.shows_list(20, &sixteen).is_some();
    if let Some((id, _)) = first {
        at.broker.host_fail(id, HOSTS_WORDS);
    }
    let once_one_is_refused = at.shows_list(21, &sixteen).is_some();
    let handed_out = (
        (at_its_half, at.board.heard(20)),
        at.board.heard(10),
        once_one_is_refused,
    );
    let mut at = a_page_asked();
    at.broker.set_host_loads_plugins(true);
    for n in 0..2 {
        at.shows_list(10 + n, &sixteen);
    }
    at.shows_list(20, &sixteen);
    let at_its_half = at.board.heard(20);
    at.broker.expire(REQUEST_TIMEOUT_MS / 2, 0);
    at.root = at.broker.request_as("board/view", "board", "open", vec![]);
    at.broker.pump();
    at.serving = at.board.last().request;
    at.broker.expire(REQUEST_TIMEOUT_MS, 0);
    at.shows_list(21, &sixteen);
    let waiting = (
        at_its_half,
        at.board.heard(11),
        at.board.heard(21),
        at.broker.shows_kept(),
    );
    assert_eq!(
        (handed_out, waiting),
        (
            ((false, failed(ONE_APPS_SHARE)), failed(HOSTS_WORDS), true),
            (failed(ONE_APPS_SHARE), failed("timed out"), None, 1),
        )
    );
}

/// WHERE BOTH APPLY, AN APP IS TOLD OF ITS OWN SHARE: that is what it can
/// mend itself. Two apps stand at their half, so that 64 are counted: one
/// more of either's is refused in the words of the share, one of a third
/// app's in the words of the most.
#[test]
fn where_both_apply_an_app_is_told_of_its_own_share() {
    let sixteen = vec![of(account!("tokens")); 16];
    let one = [of(account!("tokens"))];
    let mut at = a_page_asked();
    let shop = at.page_of("shop");
    let desk = at.page_of("desk");
    let mut handed = 0;
    for n in 0..2 {
        handed += usize::from(at.shows_list(10 + n, &sixteen).is_some());
        handed += usize::from(at.shows_of(&shop, 10 + n, &sixteen).is_some());
    }
    let own = at.shows_list(20, &one).is_some();
    let a_thirds = at.shows_of(&desk, 20, &one).is_some();
    assert_eq!(
        (
            handed,
            (own, at.board.heard(20)),
            (a_thirds, desk.plugin.heard(20)),
        ),
        (
            4,
            (false, failed(ONE_APPS_SHARE)),
            (false, failed(THE_MOST)),
        )
    );
}

/// A SHOW IS ANSWERED BY ONE DOOR. A host that answers a show it was
/// handed as it answers another host call has the plugin failed in words,
/// and no ticket opens, also not when it says afterwards where the show
/// was taken. A host's refusal is the plugin's answer, in the host's own
/// words, and opens nothing either.
#[test]
fn a_show_answered_as_another_host_call_is_fails_the_plugin_and_opens_nothing() {
    const HOSTS_WORDS: &str = "show: the host's own words";
    let list = [of(account!("tokens"))];
    let mut at = a_page_asked();
    let (first, _) = at.shows_list(5, &list).expect("a show");
    at.broker.host_reply(first, OK, psio::to_pssz(&()));
    at.broker.show_taken(first, 7);
    let by_the_other_door = (at.board.heard(5), at.broker.open_tickets());
    let (second, _) = at.shows_list(6, &list).expect("a show");
    at.broker.host_fail(second, HOSTS_WORDS);
    at.broker.show_taken(second, 7);
    let refused_by_the_host = (at.board.heard(6), at.broker.open_tickets());
    assert_eq!(
        (by_the_other_door, refused_by_the_host),
        (
            (
                failed("the host answered what is not a result: a show is answered by where it was taken (show_taken), not as another host call is"),
                0
            ),
            (failed(HOSTS_WORDS), 0),
        )
    );
}

// ---- the call that shows one stored action ----

/// `board` showed two stored actions of `tokens` and one of `symbol`, and
/// the host took the show at place 7. Both owning apps' plugins are
/// started.
struct Taken {
    at: Asked,
    tokens: Played,
    symbol: Played,
    /// The show's tickets and its stored actions, in its order.
    tickets: Vec<u64>,
    stored: Vec<Stored>,
}

fn a_show_was_taken() -> Taken {
    let mut at = a_page_asked();
    let (tokens, symbol) = (Played::that_shows(), Played::that_shows());
    at.add("tokens", tokens.clone());
    at.add("symbol", symbol.clone());
    let stored = vec![
        Stored {
            data: vec![1],
            ..of(account!("tokens"))
        },
        Stored {
            data: vec![2, 2],
            ..of(account!("tokens"))
        },
        Stored {
            data: vec![3, 3, 3],
            ..of(account!("symbol"))
        },
    ];
    let (id, show) = at.shows_list(5, &stored).expect("a show");
    at.broker.show_taken(id, 7);
    Taken {
        tickets: tickets(&show),
        at,
        tokens,
        symbol,
        stored,
    }
}

impl Taken {
    /// The host enters, as `tokens`' own page, the call that shows the
    /// stored action of `ticket`. The request's number, and what `tokens`'
    /// plugin is serving for it (0: it was handed nothing).
    fn enters(&mut self, ticket: u64) -> (u64, u64) {
        let before = self.tokens.0.borrow().seen.len();
        let root = self.at.broker.request_as_for_ticket(
            "tokens/view",
            "tokens",
            SHOW_STORED,
            Vec::new(),
            ticket,
        );
        self.at.broker.pump();
        let handed = self.tokens.0.borrow().seen[before..]
            .iter()
            .find(|e| e.method == SHOW_STORED)
            .map_or(0, |e| e.request);
        (root, handed)
    }
    /// The ticket at `place` in the show's order (0: the show has none
    /// there).
    fn ticket(&self, place: usize) -> u64 {
        self.tickets.get(place).copied().unwrap_or(0)
    }
}

const SHOWN_WORDS: &str =
    "host: shown: a stored action is answered to the app it belongs to, in the call that shows it";

/// `shown` IS ANSWERED TO THE OWNING APP'S PLUGIN, IN THE CALL THAT SHOWS
/// THE ACTION, WITH EXACTLY THE STORED ACTION OF THAT CALL'S TICKET: the
/// second of the show's three, packed as the library unpacks it. No host
/// is handed the call.
#[test]
fn shown_answers_the_owning_plugin_with_exactly_the_stored_action_of_its_calls_ticket() {
    let mut shown = a_show_was_taken();
    let (_, serving) = shown.enters(shown.ticket(1));
    shown
        .tokens
        .send_next(host_call("shown", 3, psio::to_pssz(&()), serving));
    let calls = poke(&mut shown.at.broker, "tokens");
    assert_eq!(
        (
            shown.tickets.len(),
            serving != 0,
            calls.len(),
            shown.tokens.answered(3)
        ),
        (
            3,
            true,
            0,
            shown
                .stored
                .get(1)
                .map(|stored| (OK.to_string(), psio::to_pssz(stored)))
        )
    );
}

/// `shown` IS REFUSED EVERYWHERE ELSE, in one sentence: to a plugin of its
/// own accord; to the owning plugin serving an ordinary call of its own
/// page; to ANOTHER app's plugin that the owning plugin called in the
/// call that shows (the root is the ticket's, the asker is not its app);
/// and to the owning plugin in that call once the place is gone. Sent as
/// a notification it is answered nothing. No host is handed one, and each
/// is counted.
#[test]
fn shown_is_refused_outside_the_call_that_shows_and_to_another_apps_plugin_inside_it() {
    let mut shown = a_show_was_taken();
    let nothing = || psio::to_pssz(&());
    let before = shown.at.broker.counters.refused;
    let mut handed = Vec::new();
    // Of its own accord.
    shown.tokens.send_next(host_call("shown", 3, nothing(), 0));
    handed.extend(poke(&mut shown.at.broker, "tokens"));
    // Serving an ordinary call of its own page.
    shown
        .at
        .broker
        .request_as("tokens/view", "tokens", "rows", Vec::new());
    shown.at.broker.pump();
    let ordinary = shown.tokens.last().request;
    shown
        .tokens
        .send_next(host_call("shown", 4, nothing(), ordinary));
    handed.extend(poke(&mut shown.at.broker, "tokens"));
    // Another app's plugin, called by the owning plugin in the call that shows.
    let (_, serving) = shown.enters(shown.ticket(0));
    shown.tokens.send_next(Envelope {
        on_behalf_of: Some(serving),
        ..call("symbol", "price", 9)
    });
    handed.extend(poke(&mut shown.at.broker, "tokens"));
    let at_symbol = shown.symbol.last();
    shown
        .symbol
        .send_next(host_call("shown", 5, nothing(), at_symbol.request));
    handed.extend(poke(&mut shown.at.broker, "symbol"));
    // The owning plugin in that call: answered while the show is there
    // (a notification is answered nothing), refused once its place is gone.
    shown
        .tokens
        .send_next(host_call("shown", 6, nothing(), serving));
    shown
        .tokens
        .send_next(host_call("shown", 0, nothing(), serving));
    handed.extend(poke(&mut shown.at.broker, "tokens"));
    shown.at.broker.place_gone(7);
    shown
        .tokens
        .send_next(host_call("shown", 7, nothing(), serving));
    handed.extend(poke(&mut shown.at.broker, "tokens"));
    assert_eq!(
        (
            shown.tokens.heard(3),
            shown.tokens.heard(4),
            (at_symbol.method.as_str(), shown.symbol.heard(5)),
            shown.tokens.heard(6),
            shown.tokens.heard(7),
            handed.iter().filter(|call| call.method == "shown").count(),
            shown.at.broker.counters.refused - before,
        ),
        (
            failed(SHOWN_WORDS),
            failed(SHOWN_WORDS),
            ("price", failed(SHOWN_WORDS)),
            taken(),
            failed(SHOWN_WORDS),
            0,
            5,
        )
    );
}

/// A CALL THAT SHOWS IS ENTERED ONLY WITH AN OPEN TICKET OF ITS OWN APP.
/// With another app's open ticket, with a number that is no ticket, and
/// with a ticket whose place is gone, the page is answered ONE sentence,
/// byte for byte the same (so the answer does not tell a page whether a
/// number is somebody's open ticket), the plugin is handed nothing, and
/// each is counted.
#[test]
fn a_call_that_shows_is_entered_only_with_an_open_ticket_of_its_own_app() {
    const WORDS: &str = "host: show: no stored action is shown to this app under this call";
    let mut shown = a_show_was_taken();
    let before = shown.at.broker.counters.refused;
    // The third of the show is symbol's: entered as tokens' page.
    let (another_apps, handed_a) = shown.enters(shown.ticket(2));
    let (no_tickets, handed_b) = shown.enters(999);
    shown.at.broker.place_gone(7);
    let (ended, handed_c) = shown.enters(shown.ticket(0));
    let counted = shown.at.broker.counters.refused - before;
    let replies = shown.at.broker.take_outside();
    let answer = |local: u64| -> Vec<(String, Vec<u8>)> {
        replies
            .iter()
            .filter(|reply| reply.in_reply_to == Some(local))
            .map(|reply| (reply.method.clone(), reply.body.clone()))
            .collect()
    };
    let words = vec![(ERROR.to_string(), psio::to_pssz(&WORDS.to_string()))];
    assert_eq!(
        (
            answer(another_apps),
            answer(no_tickets),
            answer(ended),
            (handed_a, handed_b, handed_c),
            counted,
        ),
        (words.clone(), words.clone(), words, (0, 0, 0), 3)
    );
}

/// A CALL THAT SHOWS ONLY READS: the owning plugin, serving it, is refused
/// a transaction, an action added to one, a presentation and a question,
/// each in the words of a call that shows, and no host is handed one.
#[test]
fn a_call_that_shows_only_reads() {
    let mut shown = a_show_was_taken();
    let (_, serving) = shown.enters(shown.ticket(0));
    let names = ["submit", "tx_add", "present", "ask"];
    for (at, name) in names.iter().enumerate() {
        shown
            .tokens
            .send_next(host_call(name, 10 + at as u64, Vec::new(), serving));
    }
    let calls = poke(&mut shown.at.broker, "tokens");
    assert_eq!(
        (
            serving != 0,
            calls.len(),
            (0..names.len())
                .map(|at| shown.tokens.heard(10 + at as u64))
                .collect::<Vec<_>>()
        ),
        (
            true,
            0,
            names
                .iter()
                .map(|name| failed(&format!(
                    "host: {name}: this call may only read: it shows a stored action, and nothing is done from it"
                )))
                .collect::<Vec<_>>()
        )
    );
}

/// AND IT ONLY READS WHATEVER THE PLUGIN WRITES OF WHOM IT SERVES. In the
/// entry that delivers the call that shows, the owning plugin asks for a
/// signature by its app's key and for an outside host, and names no
/// request (as a task of the module's own does): each is refused in the
/// words of a call that shows, and no host is handed one.
#[test]
fn in_the_entry_of_a_call_that_shows_a_call_that_names_no_request_only_reads() {
    let mut shown = a_show_was_taken();
    let names = ["app_sign", "outside"];
    for (at, name) in names.iter().enumerate() {
        shown.tokens.send_next(call("host", name, 10 + at as u64));
    }
    shown.at.broker.request_as_for_ticket(
        "tokens/view",
        "tokens",
        SHOW_STORED,
        Vec::new(),
        shown.ticket(0),
    );
    let calls = shown.at.broker.pump();
    assert_eq!(
        (
            calls.len(),
            (0..names.len())
                .map(|at| shown.tokens.heard(10 + at as u64))
                .collect::<Vec<_>>()
        ),
        (
            0,
            names
                .iter()
                .map(|name| failed(&format!(
                    "host: {name}: this call may only read: it shows a stored action, and nothing is done from it"
                )))
                .collect::<Vec<_>>()
        )
    );
}

/// EACH HOST CALL OF THE PLUGIN LIBRARY, MADE IN A CALL THAT SHOWS, which
/// is entered by its ticket, with the names taken from the library's own
/// type; and one by a name that is written nowhere. The owning plugin is
/// told that the call may only read, in the words of a call that shows,
/// for exactly the thirty-seven written out here and for the name that
/// is written nowhere, and for no other.
#[test]
fn in_a_call_that_shows_each_host_call_of_the_library_is_refused_or_not_as_written() {
    const REFUSED: [&str; 37] = [
        "submit",
        "submit_with",
        "submit_under",
        "tx_open",
        "tx_callers",
        "tx_add",
        "tx_add_allowed",
        "tx_prove",
        "tx_submit",
        "tx_drop",
        "app_decap",
        "app_sign",
        "app_publish",
        "sealed_run",
        "sealed_run_shared",
        "vault_status",
        "vault_xpub",
        "vault_sign",
        "vault_names",
        "vault_ticket",
        "key_answer",
        "outside",
        "present",
        "ask",
        "background_ask",
        "show",
        "pick_files",
        "file_info",
        "read_file",
        "save_file",
        "write_file",
        "finish_file",
        "dismiss",
        "dismiss_to",
        "wake_at",
        "app_seal",
        "app_open",
    ];
    const WRITTEN_NOWHERE: &str = "a_call_written_nowhere";
    let mut shown = a_show_was_taken();
    let (_, serving) = shown.enters(shown.ticket(0));
    let mut builder = psio::pssz::schema_ir::SchemaBuilder::new();
    builder
        .insert_interface::<pcp::host::api::Tag>()
        .expect("the host's interface");
    let mut names: Vec<String> = builder
        .finish()
        .interfaces
        .into_iter()
        .flat_map(|interface| interface.funcs)
        .map(|func| func.name)
        .collect();
    names.push(WRITTEN_NOWHERE.to_string());
    for (at, name) in names.iter().enumerate() {
        shown
            .tokens
            .send_next(host_call(name, 100 + at as u64, Vec::new(), serving));
    }
    poke(&mut shown.at.broker, "tokens");
    let mut told: Vec<&str> = names
        .iter()
        .enumerate()
        .filter(|(at, name)| {
            shown.tokens.heard(100 + *at as u64)
                == failed(&format!(
                    "host: {name}: this call may only read: it shows a stored action, and nothing is done from it"
                ))
        })
        .map(|(_, name)| name.as_str())
        .collect();
    let mut written: Vec<&str> = REFUSED.to_vec();
    written.push(WRITTEN_NOWHERE);
    told.sort();
    written.sort();
    assert_eq!((serving != 0, told), (true, written));
}

/// WHEN THE CALL IS OVER, NO STORED ACTION IS ANSWERED IN IT. Which one a
/// plugin is answered is read from the record of the view's call alone,
/// while that call is open, and no word of a host ends it: the page lets
/// go of the call while the plugin still serves it, and what the plugin
/// still asks in it is refused, where before it was answered.
#[test]
fn a_call_that_shows_and_is_over_answers_no_stored_action() {
    let mut shown = a_show_was_taken();
    let (root, serving) = shown.enters(shown.ticket(0));
    let nothing = || psio::to_pssz(&());
    shown
        .tokens
        .send_next(host_call("shown", 3, nothing(), serving));
    poke(&mut shown.at.broker, "tokens");
    shown.at.broker.cancel_as("tokens/view", root);
    shown.at.broker.pump();
    shown
        .tokens
        .send_next(host_call("shown", 4, nothing(), serving));
    poke(&mut shown.at.broker, "tokens");
    assert_eq!(
        (shown.tokens.heard(3), shown.tokens.heard(4)),
        (taken(), failed(SHOWN_WORDS))
    );
}

/// A LIVE QUERY UNDER A TICKET IS ENTERED AS THE CALL THAT SHOWS IS. With
/// another app's ticket it ends in the entry's one sentence and the plugin
/// is handed nothing. With an open ticket of the view's own app the
/// plugin is handed the query, and serving it is answered the stored
/// action and refused a transaction in the words of a call that shows.
#[test]
fn a_live_query_under_a_ticket_is_entered_as_the_call_that_shows_is() {
    let mut at = a_page_asked();
    let tokens = Played::that_shows_and_streams();
    at.add("tokens", tokens.clone());
    at.add("symbol", Played::that_shows());
    let stored = [of(account!("tokens")), of(account!("symbol"))];
    let (id, show) = at.shows_list(5, &stored).expect("a show");
    at.broker.show_taken(id, 7);
    let ticket = |place: usize| tickets(&show).get(place).copied().unwrap_or(0);
    let handed = |from: usize| -> Vec<u64> {
        tokens.0.borrow().seen[from..]
            .iter()
            .filter(|e| e.method == pcp::live::METHOD)
            .map(|e| e.request)
            .collect()
    };
    let mut live = LiveCalls::default();
    // symbol's ticket, for tokens' view.
    let before = tokens.0.borrow().seen.len();
    let anothers = live.open_for_ticket(&mut at.broker, "tokens", b"q:", ticket(1));
    at.broker.pump();
    let ended: Vec<Option<LiveOut>> = at
        .broker
        .take_outside()
        .iter()
        .map(|message| live.out(&mut at.broker, message))
        .collect();
    let handed_anothers = handed(before).len();
    // tokens' own.
    let own = live.open_for_ticket(&mut at.broker, "tokens", b"q:", ticket(0));
    at.broker.pump();
    let serving = handed(before).first().copied().unwrap_or(0);
    tokens.send_next(host_call("shown", 3, psio::to_pssz(&()), serving));
    tokens.send_next(host_call("submit", 4, Vec::new(), serving));
    let calls = poke(&mut at.broker, "tokens");
    assert_eq!(
        (
            (anothers.is_ok(), handed_anothers, ended),
            (own.is_ok(), serving != 0, calls.len()),
            tokens.heard(3),
            tokens.heard(4),
        ),
        (
            (
                true,
                0,
                vec![Some(LiveOut::End(Some(
                    "host: show: no stored action is shown to this app under this call".to_string()
                )))]
            ),
            (true, true, 0),
            taken(),
            failed("host: submit: this call may only read: it shows a stored action, and nothing is done from it"),
        )
    );
}

// ---- the record every host reads ----

/// The record's cases, by name.
fn records() -> Vec<(&'static str, Show)> {
    let item = |ticket: u64, app: AccountNumber, says: bool| ShowItem { ticket, app, says };
    vec![
        (
            "nothing",
            Show {
                root: 7,
                items: Vec::new(),
            },
        ),
        (
            "one-that-its-app-says",
            Show {
                root: 7,
                items: vec![item(1, account!("tokens"), true)],
            },
        ),
        (
            "three-of-which-one-is-said",
            Show {
                root: 1 << 40,
                items: vec![
                    item(4, account!("accounts"), true),
                    item(5, account!("symbol"), false),
                    item(6, SPELLS_NO_NAME, false),
                ],
            },
        ),
        (
            "the-greatest-numbers",
            Show {
                root: u64::MAX,
                items: vec![item(u64::MAX, AccountNumber::new(u64::MAX), true)],
            },
        ),
    ]
}

const ABOUT: &str = "The packed record the broker hands its host as the body of the host call show (psibase_broker::show::Show). Every number is decimal digits in a string; every byte string is lower-case hex; a member that ends in Text is for a person who reads this file and decides nothing. root: the request of the page that asked, as the host numbered it, a whole number of 64 bits. items: one for each stored action of the show, in the show's order. ticket: the number a call that shows that one action is entered under, a whole number of 64 bits. app: the account of the app the action belongs to. says: whether that app's plugin has the method by which an app says what a stored action is. Nothing of a stored action's own bytes is in the record. WRITTEN BY rust/psibase_broker/tests/show.rs (UPDATE_VECTORS=1), which holds this file to its own cases; for every host's test.";

/// The whole file, as this crate's cases make it.
fn file() -> String {
    let rows: Vec<String> = records()
        .iter()
        .map(|(name, show)| {
            let items: Vec<String> = show
                .items
                .iter()
                .map(|item| {
                    format!(
                        "{{\"ticket\": \"{}\", \"app\": \"{}\", \"appText\": \"{}\", \"says\": {}}}",
                        item.ticket,
                        item.app.value,
                        item.app.text(),
                        item.says
                    )
                })
                .collect();
            format!(
                "  {{\"name\": \"{name}\", \"root\": \"{}\", \"items\": [{}], \"packed\": \"{}\"}}",
                show.root,
                items.join(", "),
                hex(&psio::to_pssz(show))
            )
        })
        .collect();
    format!(
        "{{\n \"about\": \"{ABOUT}\",\n \"shows\": [\n{}\n ]\n}}\n",
        rows.join(",\n")
    )
}

const PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/packed-show-record.json"
);

/// THE FILE IS WHAT THIS CRATE PACKS: a change to the record's members,
/// their order or a number type's packed form changes these bytes and
/// fails here until the file is written again on purpose, and every host's
/// test then reads the new bytes.
#[test]
fn the_record_every_host_reads_is_these_bytes() {
    let now = file();
    if std::env::var("UPDATE_VECTORS").is_ok() {
        std::fs::write(PATH, &now).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(PATH).unwrap_or_default(),
        now,
        "run once with UPDATE_VECTORS=1 if the change is meant"
    );
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct ItemRow {
    ticket: String,
    app: String,
    says: bool,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct RecordRow {
    name: String,
    root: String,
    items: Vec<ItemRow>,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct Records {
    shows: Vec<RecordRow>,
}

/// THE OTHER WAY ROUND, as a host that is handed the file does it: the
/// bytes of each case unpack to the members the file states, and the
/// members pack to the bytes.
#[test]
fn each_records_bytes_read_as_the_members_the_file_states() {
    let file: Records = psio::from_json(&std::fs::read_to_string(PATH).unwrap()).unwrap();
    let stated: Vec<(String, Show)> = file
        .shows
        .iter()
        .map(|row| {
            (
                row.name.clone(),
                Show {
                    root: number(&row.root),
                    items: row
                        .items
                        .iter()
                        .map(|item| ShowItem {
                            ticket: number(&item.ticket),
                            app: AccountNumber::new(number(&item.app)),
                            says: item.says,
                        })
                        .collect(),
                },
            )
        })
        .collect();
    let read: Vec<Option<Show>> = file
        .shows
        .iter()
        .map(|row| psio::from_pssz(&unhex(&row.packed)).ok())
        .collect();
    let packed: Vec<String> = stated
        .iter()
        .map(|(_, show)| hex(&psio::to_pssz(show)))
        .collect();
    assert_eq!(
        (stated.clone(), read, packed),
        (
            records()
                .into_iter()
                .map(|(name, show)| (name.to_string(), show))
                .collect::<Vec<_>>(),
            stated.iter().map(|(_, show)| Some(show.clone())).collect(),
            file.shows.iter().map(|row| row.packed.clone()).collect(),
        )
    );
}
