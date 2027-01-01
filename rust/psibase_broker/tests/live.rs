//! A live query from end to end: a view's runtime, the broker, a plugin's
//! runtime. Each module is the real runtime (`psibase_client_plugin::rt`)
//! on a thread of its own, since a runtime keeps its state per thread as a
//! wasm instance keeps its own memory; the broker carries between them as
//! it does between instances.

use psibase_broker::{Broker, HostCall, ModuleIo};
use psibase_client_plugin as pcp;
use psibase_client_plugin::envelope::Envelope;
use std::sync::mpsc::{channel, Receiver, Sender};

struct Threaded {
    to: Sender<Envelope>,
    from: Receiver<Vec<Envelope>>,
    contract: u32,
}

impl ModuleIo for Threaded {
    fn deliver(&mut self, envelope: &Envelope) -> anyhow::Result<Vec<Envelope>> {
        self.to
            .send(envelope.clone())
            .map_err(|_| anyhow::anyhow!("the module stopped"))?;
        self.from
            .recv()
            .map_err(|_| anyhow::anyhow!("the module stopped"))
    }
    fn contract(&self) -> u32 {
        self.contract
    }
}

/// Starts a module: its dispatcher and the contract its `export!` said.
fn module(dispatcher: pcp::rt::Dispatcher, contract: u32) -> Box<dyn ModuleIo> {
    let (to, incoming) = channel::<Envelope>();
    let (outgoing, from) = channel();
    std::thread::spawn(move || {
        for envelope in incoming {
            pcp::rt::deliver(envelope, dispatcher);
            if outgoing.send(pcp::rt::testing::sent()).is_err() {
                return;
            }
        }
    });
    Box::new(Threaded { to, from, contract })
}

/// A plugin that carries streams: one text, and the block it was written in.
mod board {
    use super::pcp::{self, interface, live, live::Live, Result, Signal};
    use std::cell::{Cell, RefCell};

    thread_local! {
        static TEXT: RefCell<(u32, String)> = RefCell::new((1, "first".to_string()));
        static CHANGED: Signal = Signal::new();
        static EVALUATED: Cell<u32> = const { Cell::new(0) };
    }

    interface! {
        pub trait Api = "board" {
            /// The query's bytes and then the text, again whenever it is written.
            fn live(query: Vec<u8>) -> Live;
            fn write(text: String);
            /// How often a live query was evaluated.
            fn evaluated() -> u32;
            fn crash();
            /// Announces a change where nothing was written.
            fn announce() -> u32;
        }
    }

    struct Board;

    impl ApiHandler for Board {
        async fn live(&self, query: Vec<u8>) -> Result<Live> {
            let changed = CHANGED.with(|c| c.clone());
            live::serve(&changed, || async {
                EVALUATED.with(|e| e.set(e.get() + 1));
                let (block, text) = TEXT.with(|t| t.borrow().clone());
                let mut answer = match query.as_slice() {
                    b"big" => vec![0; live::MAX_ITEM_BYTES + 1],
                    query => query.to_vec(),
                };
                answer.extend_from_slice(text.as_bytes());
                Ok(Live {
                    block,
                    pending: false,
                    followed: !text.ends_with('~'),
                    answer,
                })
            })
            .await
        }
        async fn write(&self, text: String) -> Result<()> {
            TEXT.with(|t| {
                let mut t = t.borrow_mut();
                *t = (t.0 + 1, text);
            });
            CHANGED.with(|c| c.notify_all());
            Ok(())
        }
        async fn evaluated(&self) -> Result<u32> {
            Ok(EVALUATED.with(|e| e.get()))
        }
        async fn crash(&self) -> Result<()> {
            panic!("the test has this module stop")
        }
        async fn announce(&self) -> Result<u32> {
            CHANGED.with(|c| c.notify_all());
            Ok(0)
        }
    }

    pcp::export! {
        contract: 6,
        interfaces: [api::Tag],
        tables: [],
        dispatch: |m: pcp::Incoming| async move { api_dispatch(&Board, &m.method, &m.body).await },
    }
}

/// A plugin exported without a contract, that answers more than once all
/// the same.
mod old {
    use super::pcp::{self, interface, live::Live, Result};

    interface! {
        pub trait Api = "old" {
            fn live(query: Vec<u8>) -> Live;
        }
    }

    struct Old;

    impl ApiHandler for Old {
        async fn live(&self, query: Vec<u8>) -> Result<Live> {
            let answer = Live {
                block: 1,
                pending: false,
                followed: true,
                answer: query,
            };
            pcp::rt::next(psio::to_pssz(&answer))?;
            Ok(answer)
        }
    }

    pcp::export! {
        interfaces: [api::Tag],
        tables: [],
        dispatch: |m: pcp::Incoming| async move { api_dispatch(&Old, &m.method, &m.body).await },
    }
}

/// A view: the host tells it what to do (as keys would), and it tells the
/// host what it shows (`line`, a line of text: a name of this test's host
/// alone, since the contract's own `show` is refused until it is built).
mod desk {
    use super::pcp::{self, host, interface, live, Remote, Result};
    use std::cell::RefCell;

    thread_local! {
        static OPEN: RefCell<Option<live::Watch>> = const { RefCell::new(None) };
    }

    fn show(line: String) {
        pcp::rt::notify("host", "line", line.into_bytes());
    }

    interface! {
        pub trait Api = "desk" {
            /// Opens the live query `query` on the plugin of `app` ("": its own).
            fn open(app: String, query: Vec<u8>);
            fn close();
            /// Asks its own plugin to write.
            fn write(text: String);
            /// Asks its own plugin `method` (no arguments, a number back).
            fn ask(method: String);
        }
    }

    struct Desk;

    impl ApiHandler for Desk {
        async fn open(&self, app: String, query: Vec<u8>) -> Result<()> {
            let app = match app.is_empty() {
                true => host::service(),
                false => app,
            };
            let watch = live::watch(&app, query, |item| {
                show(match item {
                    Ok(live) => format!(
                        "{} {} bytes {}",
                        live.block,
                        live.answer.len(),
                        String::from_utf8_lossy(&live.answer[..live.answer.len().min(40)])
                    ),
                    Err(error) => format!("ended: {error}"),
                })
            });
            OPEN.with(|o| *o.borrow_mut() = Some(watch));
            Ok(())
        }
        async fn close(&self) -> Result<()> {
            OPEN.with(|o| o.borrow_mut().take());
            Ok(())
        }
        async fn write(&self, text: String) -> Result<()> {
            Remote::to(host::service())
                .call_raw("write", psio::to_pssz(&(text,)))
                .await?;
            show("written".to_string());
            Ok(())
        }
        async fn ask(&self, method: String) -> Result<()> {
            let line = match Remote::to(host::service())
                .call_raw(&method, psio::to_pssz(&()))
                .await
            {
                Ok(bytes) => format!("{method}: {:?}", psio::from_pssz::<u32>(&bytes).ok()),
                Err(error) => format!("{method} failed: {error}"),
            };
            show(line);
            Ok(())
        }
    }

    pcp::export! {
        contract: 6,
        interfaces: [api::Tag],
        tables: [],
        dispatch: |m: pcp::Incoming| async move { api_dispatch(&Desk, &m.method, &m.body).await },
    }
}

/// What the view of `app` showed since the last look.
fn shown(calls: Vec<HostCall>, app: &str) -> Vec<String> {
    calls
        .into_iter()
        .map(|call| {
            assert_eq!(
                (call.from.as_str(), call.method.as_str()),
                (format!("{app}/view").as_str(), "line"),
                "only the view of {app} speaks to the host here"
            );
            String::from_utf8(call.body).unwrap()
        })
        .collect()
}

/// Has the view of `app` do something, and carries until all wait.
fn press<T: psio::pssz::PsszPack<psio::pssz::Pssz>>(
    broker: &mut Broker,
    app: &str,
    method: &str,
    args: &T,
) -> Vec<String> {
    broker.notify(&format!("{app}/view"), method, psio::to_pssz(args));
    shown(broker.pump(), app)
}

fn board_and_its_view() -> Broker {
    let mut broker = Broker::new("alice", "c0ffee");
    assert!(broker.add_plugin("board", module(board::__dispatcher, board::__CONTRACT)));
    assert!(broker.add_view("board", module(desk::__dispatcher, desk::__CONTRACT)));
    assert!(broker.pump().is_empty());
    broker
}

fn open(broker: &mut Broker, app: &str, on: &str, query: &[u8]) -> Vec<String> {
    press(broker, app, "open", &(on.to_string(), query.to_vec()))
}

#[test]
fn a_view_opens_a_live_query_is_answered_again_when_the_state_changes_and_lets_go() {
    let mut broker = board_and_its_view();
    // The first answer, at once.
    assert_eq!(open(&mut broker, "board", "", b"q:"), ["1 7 bytes q:first"]);
    assert_eq!(broker.open_requests(), 1);
    // The state the plugin reads changes: the next answer, unasked.
    assert_eq!(
        press(&mut broker, "board", "write", &("second".to_string(),)),
        ["written", "2 8 bytes q:second"]
    );
    assert_eq!(
        press(&mut broker, "board", "write", &("third".to_string(),)),
        ["written", "3 7 bytes q:third"]
    );
    assert_eq!(
        press(&mut broker, "board", "ask", &("evaluated".to_string(),)),
        ["evaluated: Some(3)"]
    );
    // A change is announced that left what the query reads as it was: the
    // plugin evaluates, and the view is handed nothing. Four evaluations,
    // three items.
    assert_eq!(
        press(&mut broker, "board", "ask", &("announce".to_string(),)),
        ["announce: Some(0)"]
    );
    assert_eq!(
        press(&mut broker, "board", "ask", &("evaluated".to_string(),)),
        ["evaluated: Some(4)"]
    );
    // The view lets go.
    assert!(press(&mut broker, "board", "close", &()).is_empty());
    assert_eq!(broker.open_requests(), 0);
    // No item arrives after that,
    assert_eq!(
        press(&mut broker, "board", "write", &("fourth".to_string(),)),
        ["written"]
    );
    // and the plugin evaluates for nobody: the word reached it.
    assert_eq!(
        press(&mut broker, "board", "ask", &("evaluated".to_string(),)),
        ["evaluated: Some(4)"]
    );
    assert_eq!(broker.counters.stale_replies, 0);
    // Opened again, it is answered as of now.
    assert_eq!(
        open(&mut broker, "board", "", b"r:"),
        ["4 8 bytes r:fourth"]
    );
}

#[test]
fn when_the_view_closes_its_live_query_is_withdrawn_at_the_plugin() {
    let mut broker = board_and_its_view();
    assert_eq!(open(&mut broker, "board", "", b"q:"), ["1 7 bytes q:first"]);
    // The view is closed and another start of it takes its place.
    assert!(broker.add_view("board", module(desk::__dispatcher, desk::__CONTRACT)));
    assert!(broker.pump().is_empty());
    assert_eq!(broker.open_requests(), 0);
    assert_eq!(
        press(&mut broker, "board", "write", &("second".to_string(),)),
        ["written"]
    );
    assert_eq!(
        press(&mut broker, "board", "ask", &("evaluated".to_string(),)),
        ["evaluated: Some(1)"],
        "the plugin no longer evaluates the closed view's query"
    );
    assert_eq!(broker.counters.stale_replies, 0);
}

#[test]
fn a_module_exported_without_a_contract_is_not_carried_a_stream_of() {
    let mut broker = Broker::new("alice", "c0ffee");
    // (The numbers, written out: a module that names no contract is of 5,
    // and one that carries streams is of 6.)
    assert_eq!((old::__CONTRACT, board::__CONTRACT), (5, 6));
    assert!(broker.add_plugin("old", module(old::__dispatcher, old::__CONTRACT)));
    assert!(broker.add_view("old", module(desk::__dispatcher, desk::__CONTRACT)));
    broker.pump();
    let shown = open(&mut broker, "old", "", b"q:");
    assert_eq!(
        shown,
        ["ended: host: old answered more than once, which only a module of contract 6 does: it is of contract 5"]
    );
    assert_eq!(broker.open_requests(), 0);
}

#[test]
fn another_apps_view_is_refused_a_live_query_as_it_is_refused_a_call() {
    let mut broker = board_and_its_view();
    assert!(broker.add_view("shop", module(desk::__dispatcher, desk::__CONTRACT)));
    broker.pump();
    assert_eq!(
        open(&mut broker, "shop", "board", b"q:"),
        ["ended: a view talks only to its own app's plugin"]
    );
    assert_eq!(broker.open_requests(), 0);
    assert_eq!(
        press(&mut broker, "board", "ask", &("evaluated".to_string(),)),
        ["evaluated: Some(0)"],
        "the plugin was not asked"
    );
}

#[test]
fn an_item_over_the_size_a_stream_carries_ends_the_query_in_words() {
    let mut broker = board_and_its_view();
    let shown = open(&mut broker, "board", "", b"big");
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(
        shown[0].starts_with("ended: an item of ")
            && shown[0].ends_with(" bytes is more than a stream carries (8388608 bytes)"),
        "{shown:?}"
    );
    assert_eq!(broker.open_requests(), 0);
}

#[test]
fn when_the_plugin_stops_the_view_is_told_its_live_query_ended() {
    let mut broker = board_and_its_view();
    assert_eq!(open(&mut broker, "board", "", b"q:"), ["1 7 bytes q:first"]);
    let shown = press(&mut broker, "board", "ask", &("crash".to_string(),));
    assert_eq!(
        shown,
        [
            "ended: instance-ended: the module stopped",
            "crash failed: instance-ended: the module stopped"
        ]
    );
    assert_eq!(broker.open_requests(), 0);
}

// ---------------------------------------------------------------------
// A live query asked from outside any module (a page), as bytes
// (`psibase_broker::live`, what `supervisor.wasm` wraps).

use psibase_broker::live::{LiveCalls, LiveOut, MAX_QUERY_BYTES};

/// A plugin that carries streams whose `live` answers with what is not an
/// answer of a live query, and counts how often it was asked.
mod odd {
    use super::pcp::{self, interface, live::Live, Result, Signal};
    use std::cell::Cell;

    thread_local! {
        static ASKED: Cell<u32> = const { Cell::new(0) };
    }

    interface! {
        pub trait Api = "odd" {
            fn live(query: Vec<u8>) -> Live;
            fn asked() -> u32;
        }
    }

    struct Odd;

    impl ApiHandler for Odd {
        async fn live(&self, _query: Vec<u8>) -> Result<Live> {
            ASKED.with(|a| a.set(a.get() + 1));
            pcp::rt::next(vec![0xff])?;
            Signal::new().wait().await;
            Err("never".into())
        }
        async fn asked(&self) -> Result<u32> {
            Ok(ASKED.with(|a| a.get()))
        }
    }

    pcp::export! {
        contract: 6,
        interfaces: [api::Tag],
        tables: [],
        dispatch: |m: pcp::Incoming| async move { api_dispatch(&Odd, &m.method, &m.body).await },
    }
}

/// What came out for the live queries since the last look: (number, what).
fn came(broker: &mut Broker, live: &mut LiveCalls) -> Vec<(u64, LiveOut)> {
    let mut out = Vec::new();
    loop {
        assert!(broker.pump().is_empty());
        let said = broker.take_outside();
        if said.is_empty() {
            return out;
        }
        for message in said {
            if let Some(what) = live.out(broker, &message) {
                out.push((message.in_reply_to.unwrap(), what));
            }
        }
    }
}

/// The page of `app` asks its plugin `method` (a plain call) and is answered.
fn page_asks<T: psio::pssz::PsszPack<psio::pssz::Pssz>>(
    broker: &mut Broker,
    app: &str,
    method: &str,
    args: &T,
) -> u64 {
    broker.request_as(&format!("{app}/view"), app, method, psio::to_pssz(args))
}

/// How often `app`'s plugin says it did what `method` counts.
fn count(broker: &mut Broker, app: &str, method: &str) -> u32 {
    let asked = page_asks(broker, app, method, &());
    broker.pump();
    let said = broker.take_outside();
    let answer = said
        .iter()
        .find(|m| m.in_reply_to == Some(asked))
        .expect("answered");
    psio::from_pssz::<u32>(&answer.body).unwrap()
}

fn item(block: u32, answer: &[u8]) -> LiveOut {
    item_as(block, true, answer)
}

fn item_as(block: u32, followed: bool, answer: &[u8]) -> LiveOut {
    LiveOut::Item(pcp::live::Live {
        block,
        pending: false,
        followed,
        answer: answer.to_vec(),
    })
}

fn only_the_board() -> Broker {
    let mut broker = Broker::new("alice", "c0ffee");
    assert!(broker.add_plugin("board", module(board::__dispatcher, board::__CONTRACT)));
    assert!(broker.pump().is_empty());
    broker
}

#[test]
fn a_page_opens_a_live_query_as_bytes_is_answered_in_bytes_and_stops_it() {
    let mut broker = only_the_board();
    let mut live = LiveCalls::default();
    // Bytes that are no text, and are not read on the way.
    let query = [0u8, 0xff, 0x80, b':'];
    let request = live.open(&mut broker, "board", &query).unwrap();
    assert!(live.has(request));
    let mut first = query.to_vec();
    first.extend_from_slice(b"first");
    assert_eq!(came(&mut broker, &mut live), [(request, item(1, &first))]);
    // What the plugin reads changes: the next answer, unasked.
    page_asks(&mut broker, "board", "write", &("second".to_string(),));
    let mut second = query.to_vec();
    second.extend_from_slice(b"second");
    assert_eq!(came(&mut broker, &mut live), [(request, item(2, &second))]);
    // Another app's view does not let go of it.
    assert!(!live.stop(&mut broker, "shop", request));
    assert!(live.has(request));
    page_asks(&mut broker, "board", "write", &("third".to_string(),));
    assert_eq!(came(&mut broker, &mut live).len(), 1);
    // The page stops it: no answer after, and the plugin evaluates for nobody.
    assert!(live.stop(&mut broker, "board", request));
    assert!(!live.has(request));
    assert!(came(&mut broker, &mut live).is_empty());
    let evaluated = count(&mut broker, "board", "evaluated");
    assert_eq!(evaluated, 3);
    page_asks(&mut broker, "board", "write", &("fourth".to_string(),));
    assert!(came(&mut broker, &mut live).is_empty());
    assert_eq!(count(&mut broker, "board", "evaluated"), 3);
    assert_eq!(broker.open_requests(), 0);
    assert_eq!(broker.counters.stale_replies, 0);
}

/// (The board says `followed: false` of a text that ends in `~`.)
#[test]
fn whether_the_plugin_is_followed_reaches_the_page_as_the_plugin_said_it() {
    let mut broker = only_the_board();
    let mut live = LiveCalls::default();
    let request = live.open(&mut broker, "board", b"q:").unwrap();
    assert_eq!(
        came(&mut broker, &mut live),
        [(request, item_as(1, true, b"q:first"))]
    );
    page_asks(&mut broker, "board", "write", &("away~".to_string(),));
    assert_eq!(
        came(&mut broker, &mut live),
        [(request, item_as(2, false, b"q:away~"))]
    );
    page_asks(&mut broker, "board", "write", &("back".to_string(),));
    assert_eq!(
        came(&mut broker, &mut live),
        [(request, item_as(3, true, b"q:back"))]
    );
}

#[test]
fn a_page_is_refused_a_live_query_of_a_plugin_that_carries_no_streams_in_words_and_it_is_not_asked()
{
    let mut broker = Broker::new("alice", "c0ffee");
    assert!(broker.add_plugin("old", module(old::__dispatcher, old::__CONTRACT)));
    broker.pump();
    let mut live = LiveCalls::default();
    let why = live.open(&mut broker, "old", b"q:").unwrap_err();
    assert_eq!(
        why,
        "old's client plugin answers no live query: it is of contract 5, and only a module of contract 6 answers more than once"
    );
    assert_eq!(broker.open_requests(), 0, "nothing was asked of it");
    assert!(came(&mut broker, &mut live).is_empty());
    // An app with no plugin here, and what is not an app.
    assert_eq!(
        live.open(&mut broker, "shop", b"q:").unwrap_err(),
        "shop has no client plugin here"
    );
    assert!(live.open(&mut broker, "old/view", b"q:").is_err());
}

#[test]
fn a_live_query_of_more_bytes_than_is_taken_is_refused() {
    let mut broker = only_the_board();
    let mut live = LiveCalls::default();
    assert_eq!(MAX_QUERY_BYTES, 64 * 1024);
    let why = live
        .open(&mut broker, "board", &vec![b'q'; MAX_QUERY_BYTES + 1])
        .unwrap_err();
    assert_eq!(
        why,
        "a live query of 65537 bytes is more than is taken (65536 bytes)"
    );
    assert_eq!(count(&mut broker, "board", "evaluated"), 0);
    // At the size itself it is taken.
    let request = live
        .open(&mut broker, "board", &vec![b'q'; MAX_QUERY_BYTES])
        .unwrap();
    let got = came(&mut broker, &mut live);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, request);
}

#[test]
fn a_pages_live_query_ends_in_words_when_an_item_is_over_the_size_a_stream_carries() {
    let mut broker = only_the_board();
    let mut live = LiveCalls::default();
    let request = live.open(&mut broker, "board", b"big").unwrap();
    let got = came(&mut broker, &mut live);
    assert_eq!(got.len(), 1, "{got:?}");
    let (to, LiveOut::End(Some(why))) = &got[0] else {
        panic!("{got:?}")
    };
    assert_eq!(*to, request);
    assert!(
        why.ends_with(" bytes is more than a stream carries (8388608 bytes)"),
        "{why}"
    );
    assert!(!live.has(request));
    assert_eq!(broker.open_requests(), 0);
}

#[test]
fn an_item_that_is_not_an_answer_of_a_live_query_ends_it_in_words_and_at_the_plugin() {
    let mut broker = Broker::new("alice", "c0ffee");
    assert!(broker.add_plugin("odd", module(odd::__dispatcher, odd::__CONTRACT)));
    broker.pump();
    let mut live = LiveCalls::default();
    let request = live.open(&mut broker, "odd", b"q:").unwrap();
    assert_eq!(
        came(&mut broker, &mut live),
        [(
            request,
            LiveOut::End(Some(
                "odd answered a live query with what is not an answer of one".to_string()
            ))
        )]
    );
    assert!(!live.has(request));
    assert_eq!(
        broker.open_requests(),
        0,
        "the plugin was told nobody waits"
    );
    assert_eq!(count(&mut broker, "odd", "asked"), 1);
}

#[test]
fn when_the_plugin_stops_the_pages_live_query_ends_in_words() {
    let mut broker = only_the_board();
    let mut live = LiveCalls::default();
    let request = live.open(&mut broker, "board", b"q:").unwrap();
    assert_eq!(came(&mut broker, &mut live).len(), 1);
    page_asks(&mut broker, "board", "crash", &());
    assert_eq!(
        came(&mut broker, &mut live),
        [(
            request,
            LiveOut::End(Some("instance-ended: the module stopped".to_string()))
        )]
    );
    assert!(!live.has(request));
}

// ---------------------------------------------------------------------
// The board a host that is not Rust runs as a module (`tests/live-plugin`)

/// That plugin's own source, on the real runtime here: what a wasm host is
/// handed for one of its calls is what the broker hands out for it here.
#[allow(dead_code, unexpected_cfgs)]
#[path = "live-plugin/src/lib.rs"]
mod live_board;

/// THE LIVE PLUGIN'S SEND WITH EVIDENCE (`proved`), asked by its own page:
/// the broker asks the host, once, which verify services the board's
/// plugin may name; handed the packed list, it hands out the transaction,
/// and the packed record of it carries the one piece as the page gave it
/// and says the board attached it.
#[test]
fn the_live_plugins_send_with_evidence_is_handed_out_with_its_piece_and_who_attached_it() {
    let mut broker = Broker::new("alice", "c0ffee");
    broker.set_host_lists_verifiers(true);
    assert!(broker.add_plugin(
        "board",
        module(live_board::__dispatcher, live_board::__CONTRACT)
    ));
    assert!(broker.pump().is_empty());
    let (board, verify) = (pcp::account!("board"), pcp::account!("verify-brd"));
    let (claim, proof) = (vec![0xaa_u8; 4], vec![0xbb_u8, 0xcc]);
    page_asks(
        &mut broker,
        "board",
        "proved",
        &(verify.value, claim.clone(), proof.clone()),
    );
    let asked: Vec<(String, String)> = broker
        .pump()
        .into_iter()
        .map(|call| (call.method, call.app))
        .collect();
    broker.verifiers_said(
        "board",
        &psio::to_pssz(&psibase_broker::Verifiers {
            list: Some(vec![verify]),
        }),
    );
    let handed_out: Vec<(String, Option<psibase_broker::SubmitCall>)> = broker
        .pump()
        .into_iter()
        .map(|call| (call.method, psio::from_pssz(&call.body).ok()))
        .collect();
    let said: Vec<_> = handed_out
        .iter()
        .map(|(method, record)| {
            (
                method.as_str(),
                record.as_ref().map(|record| {
                    (
                        record.app,
                        record.submit.evidence.clone(),
                        record.submit.evidence_by.clone(),
                    )
                }),
            )
        })
        .collect();
    assert_eq!(
        (asked, said),
        (
            vec![("verifiers".to_string(), "board".to_string())],
            vec![(
                "submit",
                Some((
                    board,
                    Some(vec![pcp::host::Evidence {
                        verify_service: verify,
                        claim,
                        proof,
                    }]),
                    Some(vec![board]),
                ))
            )]
        )
    );
}

/// The board's page asks its plugin `method`, and a host that keeps the
/// library's own store answers the table calls that come up: what the
/// plugin said, how many calls the host was handed, and each scan among
/// them.
fn asked_with_a_store(
    broker: &mut Broker,
    store: &mut pcp::store::Store,
    method: &str,
) -> (Vec<u8>, usize, Vec<pcp::page::ScanPage>) {
    use pcp::host::api::args;
    let asked = page_asks(broker, "board", method, &());
    let (mut handed, mut scans) = (0, Vec::new());
    loop {
        let calls = broker.pump();
        if calls.is_empty() {
            break;
        }
        handed += calls.len();
        for call in calls {
            let packed = match call.method.as_str() {
                "table_get" => {
                    let get: args::table_get = psio::from_pssz(&call.body).unwrap();
                    psio::to_pssz(&store.get(&get.table, &get.key).unwrap())
                }
                "table_scan" => {
                    let scan: args::table_scan = psio::from_pssz(&call.body).unwrap();
                    let page = store.scan(&scan.table, &scan.page).unwrap();
                    scans.push(scan.page);
                    psio::to_pssz(&page)
                }
                "table_apply" => {
                    let apply: args::table_apply = psio::from_pssz(&call.body).unwrap();
                    psio::to_pssz(&store.apply(&apply.writes).unwrap())
                }
                other => panic!("the board asked its host {other}"),
            };
            broker.host_reply(call.id, pcp::envelope::OK, packed);
        }
    }
    let said = broker.take_outside();
    let answer = said
        .iter()
        .find(|m| m.in_reply_to == Some(asked))
        .expect("answered");
    assert_eq!(answer.method, pcp::envelope::OK, "{method}");
    (answer.body.clone(), handed, scans)
}

/// THE LIVE PLUGIN'S SCANS, asked by its own page: each is handed to the
/// host as the plugin packed it and the host's page reaches the plugin as
/// the host packed it. A scan after the key of no bytes starts behind that
/// key's row; a scan after the last key is a page of no rows, whose two
/// ends are none; and the plugin that pages on stops there.
#[test]
fn the_live_plugins_scans_reach_a_host_and_its_pages_the_plugin_to_the_page_of_no_rows() {
    use pcp::page::ScanPage;
    let mut broker = Broker::new("alice", "c0ffee");
    assert!(broker.add_plugin(
        "board",
        module(live_board::__dispatcher, live_board::__CONTRACT)
    ));
    assert!(broker.pump().is_empty());
    let mut store = pcp::store::Store::default();
    let after = |key: &[u8]| ScanPage {
        after: Some(key.to_vec()),
        ..ScanPage::first(2)
    };
    let before = |key: &[u8]| ScanPage {
        before: Some(key.to_vec()),
        ..ScanPage::last(2)
    };

    // One group of writes, then the three scans.
    let (said, handed, scans) = asked_with_a_store(&mut broker, &mut store, "table_scans");
    assert_eq!(
        (
            psio::from_pssz::<Vec<String>>(&said).unwrap(),
            handed,
            scans
        ),
        (
            vec![
                "rows -,00 after true before false ends - 00".to_string(),
                "rows 00,ff00 after false before true ends 00 ff00".to_string(),
                "rows  after false before true ends none none".to_string(),
            ],
            4,
            vec![ScanPage::first(2), after(&[]), after(&[0xff, 0])]
        )
    );

    // Two groups of writes, then three scans each way.
    let (said, handed, scans) = asked_with_a_store(&mut broker, &mut store, "table_pages");
    assert_eq!(
        (psio::from_pssz::<bool>(&said).unwrap(), handed, scans),
        (
            true,
            8,
            vec![
                ScanPage::first(2),
                after(&[0x80]),
                after(&[0xff]),
                ScanPage::last(2),
                before(&[0x80, 0]),
                before(&[0, 0xff]),
            ]
        )
    );
}

/// THE LIVE PLUGIN'S TABLE CALL OVER A MOST (a get by a key one byte
/// longer than a key may be) is answered to the plugin in the broker's
/// words, and the host is handed nothing.
#[test]
fn the_live_plugins_table_call_over_a_most_is_answered_the_words_and_no_host_is_handed_it() {
    let mut broker = Broker::new("alice", "c0ffee");
    assert!(broker.add_plugin(
        "board",
        module(live_board::__dispatcher, live_board::__CONTRACT)
    ));
    assert!(broker.pump().is_empty());
    let mut store = pcp::store::Store::default();
    let (said, handed, _) = asked_with_a_store(&mut broker, &mut store, "table_refused");
    assert_eq!(
        (psio::from_pssz::<String>(&said).unwrap(), handed),
        (
            "host: table_get: a table's key is at most 1024 bytes".to_string(),
            0
        )
    );
}

/// One pass: the host calls that came up, by name, and what came out for
/// the live queries.
fn passed(broker: &mut Broker, live: &mut LiveCalls) -> (Vec<String>, Vec<(u64, LiveOut)>) {
    let handed = broker.pump().into_iter().map(|call| call.method).collect();
    let mut out = Vec::new();
    for message in broker.take_outside() {
        if let Some(what) = live.out(broker, &message) {
            out.push((message.in_reply_to.unwrap_or(0), what));
        }
    }
    (handed, out)
}

/// A LIVE QUERY THAT ONLY READS, asked of the live plugin by its own page
/// with the host's word for it (`LiveCalls::open_reads`): the host call
/// the plugin makes while it evaluates is refused in the mark's words, at
/// its first answer and at a later one, and no host is handed it. The
/// same query opened without the word has its call handed to the host.
#[test]
fn the_live_plugins_call_in_a_live_query_that_only_reads_is_refused_at_each_answer() {
    use psibase_broker::show::OnlyReads;
    const REFUSED: &str = "host: outside: this call may only read: the dock asked for itself, with no press of the person behind it";
    let mut broker = Broker::new("alice", "c0ffee");
    assert!(broker.add_plugin(
        "board",
        module(live_board::__dispatcher, live_board::__CONTRACT)
    ));
    assert!(broker.pump().is_empty());
    let mut live = LiveCalls::default();
    let query = b"try outside";
    let marked = live
        .open_reads(&mut broker, "board", query, OnlyReads::Dock)
        .unwrap();
    let first = passed(&mut broker, &mut live);
    // What the board reads changes: the query is evaluated again.
    page_asks(&mut broker, "board", "write", &("second".to_string(),));
    let later = passed(&mut broker, &mut live);
    live.open(&mut broker, "board", query).unwrap();
    let plain = passed(&mut broker, &mut live);
    let told = |text: &str| format!("{REFUSED}{text}").into_bytes();
    assert_eq!(
        (first, later, plain),
        (
            (Vec::new(), vec![(marked, item(1, &told("first")))]),
            (Vec::new(), vec![(marked, item(2, &told("second")))]),
            (vec!["outside".to_string()], Vec::new()),
        )
    );
}
