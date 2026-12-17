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

/// A plugin of contract 2: one text, and the block it was written in.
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
        contract: 2,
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
/// host what it shows (`show`, a line of text).
mod desk {
    use super::pcp::{self, host, interface, live, Remote, Result};
    use std::cell::RefCell;

    thread_local! {
        static OPEN: RefCell<Option<live::Watch>> = const { RefCell::new(None) };
    }

    fn show(line: String) {
        pcp::rt::notify("host", "show", line.into_bytes());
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
        contract: 2,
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
                (format!("{app}/view").as_str(), "show"),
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
    assert_eq!(old::__CONTRACT, 1);
    assert!(broker.add_plugin("old", module(old::__dispatcher, old::__CONTRACT)));
    assert!(broker.add_view("old", module(desk::__dispatcher, desk::__CONTRACT)));
    broker.pump();
    let shown = open(&mut broker, "old", "", b"q:");
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(
        shown[0].starts_with("ended: host: old answered more than once"),
        "{shown:?}"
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
