//! The ETH bridge on a terminal: `eth`'s `/cli/cli.wasm`.
//!
//! Six screens, by number or by pointing at their names: the Bridge, a
//! Deposit, Withdraw, the user's Activity, the Explorer, and the Relay's
//! tools (among them: publishing a proof from a file).
//!
//! THE BRIDGE HOLDS ETH AND ANY ERC20 COIN ITS VAULT REGISTERED. Each coin
//! is shown as itself: by what the plugin says it is called here (`eth`,
//! `eth.usdt`, or `eth.#9` until its token is named), with its amounts
//! written with its own decimal places. A deposit or a withdrawal is of
//! the coin chosen on its screen; a coin is brought over by its contract's
//! address (the vault's `register`, shown as a call).
//!
//! It is a second view of the bridge's client plugin, beside the page.
//! What it shows it reads through LIVE QUERIES on its own app's plugin
//! (`queries.rs`), kept open for as long as the view is: each is answered
//! again when what it selects changes, and the view draws the answer. It
//! reads nothing itself, keeps nothing but the last answer of each, hears
//! no event, and never asks again. One more query is open only while a
//! batch is in front: what that batch pays and how it is signed.
//!
//! THE ACCOUNT'S OWN ETHEREUM WALLET is in the browser: its keys are in
//! the user's vault, and a terminal has none. The view asks the plugin
//! once, as it opens, to ask the vault (`wallet_open`), and shows in one
//! line what the plugin then says of it (`wallet.vaultSaid`).
//!
//! A DEPOSIT IS BROUGHT OVER FROM HERE TOO (the Deposit screen): one sent
//! from any wallet is named by its Ethereum transaction's hash (`h`), the
//! plugin reads it and makes its proof (`r` reads again: nothing reads
//! because time passed), and `o` publishes the proof that is ready. The
//! Ethereum node and the beacon node the plugin asks are the account's
//! own (`n`, `e`), each a host outside the network that the client asks
//! the person about. A terminal has no vault, so it sends no deposit.
//!
//! What the user does is an intent of the plugin's. What needs a
//! transaction on Ethereum is SHOWN (to, value, data, a ready command
//! line) for the user's own Ethereum wallet: nothing here sends it.

pub mod model;
pub mod queries;

use ethereum_client_api as api;
use model::{Ask, Heard, Kind, Model, Refusal};
use psibase_client_plugin::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, live, Remote, Result};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::cell::RefCell;

#[derive(Default)]
struct Book {
    screen: Option<Screen>,
    model: Model,
    /// The live queries of what everybody sees, of the account's own and
    /// of the relay: kept until the view ends.
    public: Option<live::Watch>,
    mine: Option<live::Watch>,
    relay: Option<live::Watch>,
    wallet: Option<live::Watch>,
    /// The deposits the account brings over itself, and its own nodes.
    moves: Option<live::Watch>,
    /// The live query of the batch in front, while one is.
    batch: Option<live::Watch>,
}

thread_local! {
    static BOOK: RefCell<Book> = RefCell::new(Book::default());
}

fn with<R>(f: impl FnOnce(&mut Book) -> R) -> R {
    BOOK.with(|b| f(&mut b.borrow_mut()))
}

/// A call of the app's own plugin: the only thing a view may call. No
/// limit of this view's on it: a command may wait for the user.
fn plugin() -> api::api::Proxy<Remote> {
    api::api::Proxy(Remote::to(host::service()).timeout(0))
}

fn style(kind: Kind) -> Style {
    match kind {
        Kind::Plain => Style::new(),
        Kind::Head => Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        Kind::Dim => Style::new().fg(Color::DarkGray),
        Kind::Bold => Style::new().add_modifier(Modifier::BOLD),
        Kind::Good => Style::new().fg(Color::Green),
        Kind::Bad => Style::new().fg(Color::LightRed),
        Kind::Tab => Style::new()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
        Kind::Chosen => Style::new().add_modifier(Modifier::REVERSED),
    }
}

fn redraw() {
    with(|b| {
        let Some(mut screen) = b.screen.take() else {
            return;
        };
        let (rows, cursor) = model::lines(&b.model);
        screen.draw(|frame| {
            let area = frame.area();
            // The tabs: each title is the digit that opens it.
            for (at, width, key) in model::tab_regions() {
                if at + width <= area.width {
                    term::hit(Rect::new(area.x + at, area.y, width, 1), key);
                }
            }
            let lines: Vec<Line> = rows
                .iter()
                .map(|row| {
                    Line::from(
                        row.parts
                            .iter()
                            .map(|(kind, text)| Span::styled(text.clone(), style(*kind)))
                            .collect::<Vec<_>>(),
                    )
                })
                .collect();
            for (line, row) in rows.iter().enumerate() {
                if let (Some(key), true) = (&row.hit, (line as u16) < area.height) {
                    term::hit(
                        Rect::new(area.x, area.y + line as u16, area.width, 1),
                        key.clone(),
                    );
                }
            }
            frame.render_widget(Paragraph::new(lines), area);
            if let Some((x, y)) = cursor {
                if y < area.height {
                    frame.set_cursor_position((area.x + x, area.y + y));
                }
            }
        });
        b.screen = Some(screen);
    });
    term::client().hint(with(|b| b.model.hint()));
}

/// Opens the live queries the view keeps: every answer is put into the
/// model and drawn.
fn watch() {
    let said = |e: pcp::Error| e.text().to_string();
    let public = live::watch(
        &host::service(),
        queries::public::Variables {}
            .request()
            .expect("a query without parameters"),
        move |item| {
            with(|b| b.model.public(item.map_err(said)));
            redraw();
        },
    );
    let mine = live::watch(
        &host::service(),
        queries::mine::Variables {}
            .request()
            .expect("a query without parameters"),
        move |item| {
            with(|b| b.model.mine(item.map_err(said)));
            redraw();
        },
    );
    let relay = live::watch(
        &host::service(),
        queries::relay::Variables {}
            .request()
            .expect("a query without parameters"),
        move |item| {
            with(|b| b.model.relay(item.map_err(said)));
            redraw();
        },
    );
    let wallet = live::watch(
        &host::service(),
        queries::wallet::Variables {}
            .request()
            .expect("a query without parameters"),
        move |item| {
            with(|b| b.model.wallet(item.map_err(said)));
            redraw();
        },
    );
    let moves = live::watch(
        &host::service(),
        queries::moves::Variables {}
            .request()
            .expect("a query without parameters"),
        move |item| {
            with(|b| b.model.moves(item.map_err(said)));
            redraw();
        },
    );
    with(|b| {
        b.public = Some(public);
        b.mine = Some(mine);
        b.relay = Some(relay);
        b.wallet = Some(wallet);
        b.moves = Some(moves);
    });
}

/// Where the batch in front is no longer the one the open query is of:
/// that query is let go of, and the one of the batch in front is opened.
fn watch_batch() {
    let Some(change) = with(|b| b.model.ask_batch()) else {
        return;
    };
    // (The query before is let go of: its watch is dropped.)
    with(|b| b.batch = None);
    let Some(nonce) = change else {
        return;
    };
    let request = queries::batch::Variables { nonce }
        .request()
        .expect("a batch's number is a number");
    let watch = live::watch(&host::service(), request, move |item| {
        with(|b| b.model.batch(nonce, item.map_err(|e| e.text().to_string())));
        redraw();
    });
    with(|b| b.batch = Some(watch));
}

fn refusal(error: pcp::Error) -> Refusal {
    Refusal {
        kind: error.kind().to_string(),
        text: error.text().to_string(),
    }
}

/// The steps of a proof, out of the file the user named: a view has no
/// file system, so the client hands it the file's bytes.
async fn steps(path: String) -> Result<String> {
    let bytes = term::ask_client().file(path).await?;
    String::from_utf8(bytes)
        .map_err(|_| pcp::Error::new("that file is not text: a proof step is JSON"))
}

/// Does what the model asks of the plugin, and tells the model what
/// became of it. Nothing is read here: the live queries say what changed.
async fn run(asks: Vec<Ask>) {
    for ask in asks {
        let sent = |result: Result<String>| result.map(Heard::Sent);
        let call = |result: Result<api::EthCall>| result.map(|call| Heard::Calls(vec![call]));
        let result = match ask.clone() {
            Ask::Leave => {
                term::client().quit();
                continue;
            }
            Ask::Withdraw {
                token,
                address,
                amount,
            } => sent(plugin().withdraw(token, address, amount).await),
            Ask::Cancel { request } => sent(plugin().cancel(request).await),
            Ask::MakeBatch => sent(plugin().make_batch().await),
            Ask::Gather { batch, signer } => sent(plugin().gather(batch, signer).await),
            Ask::Prove { path } => match steps(path).await {
                Ok(steps) => plugin().prove(steps).await.map(Heard::Proved),
                Err(error) => Err(error),
            },
            // A coin with a contract: the coin is asked to allow the vault
            // first, then the vault is asked to take it. Both calls, in
            // that order, or neither.
            Ask::DepositCall {
                token,
                amount,
                approve: true,
            } => match plugin().approve_call(token, amount).await {
                Ok(allow) => plugin()
                    .deposit_call(token, amount)
                    .await
                    .map(|deposit| Heard::Calls(vec![allow, deposit])),
                Err(error) => Err(error),
            },
            Ask::DepositCall {
                token,
                amount,
                approve: false,
            } => call(plugin().deposit_call(token, amount).await),
            Ask::RegisterCall { contract } => call(plugin().register_call(contract).await),
            Ask::BatchCall { nonce } => call(plugin().batch_call(nonce).await),
            Ask::ClaimCall { token, recipient } => {
                call(plugin().claim_call(token, recipient).await)
            }
            // A deposit the person brings over themselves. (A terminal
            // has no vault: it sends no deposit, and can bring over one
            // that was sent from any wallet.)
            Ask::DepositAdd { hash } => plugin().deposit_add(hash).await.map(|()| Heard::Done),
            Ask::DepositRead => plugin().deposit_read().await.map(|()| Heard::Done),
            Ask::DepositBring { hash } => plugin().deposit_bring(hash).await.map(Heard::Proved),
            Ask::DepositForget { hash } => {
                plugin().deposit_forget(hash).await.map(|()| Heard::Done)
            }
            Ask::ServersOwn { address } => {
                plugin().servers_own(address).await.map(|()| Heard::Done)
            }
            Ask::BeaconsOwn { address } => {
                plugin().beacons_own(address).await.map(|()| Heard::Done)
            }
        };
        with(|b| b.model.heard(ask, result.map_err(refusal)));
        redraw();
    }
}

/// A key, or a line pointed at: the model is told it, the batch's query
/// follows what is in front, the screen is drawn (it says what is being
/// done), and then what the model asked for is done.
async fn pressed(code: &str, ctrl: bool) {
    let asks = with(|b| b.model.press(code, ctrl));
    watch_batch();
    redraw();
    run(asks).await;
}

pub struct View;

impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        let first = with(|b| {
            (b.model.cols, b.model.rows) = (cols, rows);
            match &mut b.screen {
                Some(screen) => {
                    screen.resize(cols, rows);
                    false
                }
                None => {
                    b.screen = Some(Screen::new(cols, rows));
                    true
                }
            }
        });
        if first {
            watch();
        }
        redraw();
        if first {
            // ONCE, AS THE VIEW OPENS: the plugin asks the vault, and its
            // answer (`wallet`) then says what a terminal has of the
            // account's own Ethereum wallet. Where it cannot be asked
            // (nobody is signed in), the wallet's answer is null and
            // there is nothing to say.
            let _ = plugin().wallet_open(String::new(), 0).await;
        }
        Ok(())
    }

    async fn present(&self, _route: String, _request: String) -> Result<()> {
        redraw();
        Ok(())
    }

    async fn key(&self, key: Key) -> Result<()> {
        pressed(key.code.as_str(), key.ctrl).await;
        Ok(())
    }

    async fn mouse(&self, mouse: Mouse) -> Result<()> {
        // Outside every region: the wheel moves the selection.
        match mouse.kind.as_str() {
            "scroll-up" => pressed("Up", false).await,
            "scroll-down" => pressed("Down", false).await,
            _ => {}
        }
        Ok(())
    }
}

psibase_client_plugin::export! {
    // (It opens live queries: a request answered more than once.)
    contract: 2,
    interfaces: [],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        if m.from == pcp::envelope::HOST {
            term::view::api_dispatch(&View, &m.method, &m.body).await
        } else {
            // (Nothing is said to this view but its live queries' answers.)
            Ok(Vec::new())
        }
    },
}
