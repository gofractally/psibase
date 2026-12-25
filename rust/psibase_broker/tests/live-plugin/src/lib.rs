//! A board: one text and the block it was written in, read by a live query.
//! Exported with `contract: 2`; with the feature `contract-1`, without a
//! contract (the same module, for the refusal a host gives a module that
//! does not say it answers more than once).
//!
//! It also has the host KEEP two rows, one in each of the host's buckets
//! (`Pinned`: all devices of the user; `Jotted`: this device), for the test
//! of two hosts that run it over the same rows: what one instance wrote
//! shows in the other's live query when its host says the table changed.

use psibase_client_plugin::{
    self as pcp, host, interface, live, live::Live, table, Result, Signal, Table,
};
use std::cell::{Cell, RefCell};

thread_local! {
    static TEXT: RefCell<(u32, String)> = RefCell::new((1, "first".to_string()));
    static CHANGED: Signal = Signal::new();
    static EVALUATED: Cell<u32> = const { Cell::new(0) };
    /// What became of each transaction the board sent of its own accord (`arm`), in order.
    static SENT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SENT_MORE: Signal = Signal::new();
    /// The pinned text as the board holds it IN MEMORY: read once, then
    /// kept by its `table_changed`.
    static HELD: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Every word of the host's that a kept table changed under the board,
    /// as `table: key key` (the keys in hex).
    static TAKEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The text pinned for all devices of the user (one row, under 0).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Pinned {
    pub id: u8,
    pub text: String,
}
table!(Pinned, shared, u8, |row| row.id);

/// The text jotted down on this device (one row, under 0).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Jotted {
    pub id: u8,
    pub text: String,
}
table!(Jotted, local, u8, |row| row.id);

/// The pinned text as the host has it now.
async fn pinned() -> Result<String> {
    Ok(Table::<Pinned>::new()
        .get(&0)
        .await?
        .map(|row| row.text)
        .unwrap_or_default())
}

/// What the board does when its host says a kept table changed under it:
/// writes the word down, and reads again what it holds of that table.
async fn take(change: pcp::table::Changed) -> Result<()> {
    let keys: Vec<String> = change.keys.iter().map(psio::to_hex).collect();
    TAKEN.with(|taken| {
        taken
            .borrow_mut()
            .push(format!("{}: {}", change.table, keys.join(" ")))
    });
    if change.table == "Pinned" && HELD.with(|held| held.borrow().is_some()) {
        let text = pinned().await?;
        HELD.with(|held| *held.borrow_mut() = Some(text));
    }
    Ok(())
}

interface! {
    pub trait Api = "board" {
        /// The query's bytes and then the text, again whenever it is written.
        /// The query `big` is answered with more than a stream carries.
        /// `pending` of a text that ends in `?`; `followed` but of one that
        /// ends in `~`.
        fn live(query: Vec<u8>) -> Live;
        fn write(text: String);
        /// How often a live query was evaluated.
        fn evaluated() -> u32;
        /// The bytes given, last first, with how many they are and the name
        /// given: a call that takes bytes and answers with bytes.
        fn turned(image: Vec<u8>, name: String) -> Turned;
        // ---- sending in the background, as a plugin does it
        // (packages/user/Supervisor/BACKGROUND-SEND.md) ----
        /// Whether the host says the person's switch is on (`host::background`).
        fn may() -> bool;
        /// Has the person asked (`host::background_ask`).
        fn ask(reason: String) -> bool;
        /// Asks for one wake at `at` and answers at once. WHEN THE WAKE
        /// COMES the board, serving nobody, sends its action `stamp` under
        /// `words` (`submit_under`), and keeps what became of it for `sent`.
        fn arm(at: u64, words: String);
        /// What became of each transaction the board sent of its own
        /// accord, in order: `applied <id>`, or the refusal's words.
        /// Answered when there are `count` of them (it waits for the thing
        /// itself, so a test waits on no clock).
        fn sent(count: u32) -> Vec<String>;
        /// What the host calls each account of `numbers`, in the order
        /// given: the host's `account_names`, asked as a plugin asks it.
        fn named(numbers: Vec<u64>) -> Vec<String>;
        /// The account the host finds under `spelling` (its `account_of`),
        /// the signed-in user's own number, and whether the two are one.
        fn account(spelling: String) -> Account;
        // ---- rows the host keeps for the board. The live query `kept` is
        // answered `pinned=<text> jotted=<text>`, both read from the host
        // each time; the live query `held` with the pinned text as the
        // board holds it in memory. The board does NOT announce these
        // writes to its own live queries: what answers them again is the
        // host's word that a table changed under the board. ----
        /// Has the host keep `text` for all devices of the user (`Pinned`).
        fn pin(text: String);
        /// Has the host keep `text` for this device (`Jotted`).
        fn jot(text: String);
        /// Every word of the host's that a kept table changed under the
        /// board, in order: `<table>: <key in hex> ...`.
        fn taken() -> Vec<String>;
    }
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Account {
    pub number: Option<u64>,
    pub me: u64,
    pub mine: bool,
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
)]
pub struct Turned {
    pub name: String,
    pub count: u32,
    pub image: Vec<u8>,
}

struct Board;

impl ApiHandler for Board {
    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        let changed = CHANGED.with(|c| c.clone());
        live::serve(&changed, || async {
            EVALUATED.with(|e| e.set(e.get() + 1));
            // The rows the host keeps: read each time (`kept`), or answered
            // from what the board holds in memory (`held`).
            if query.as_slice() == b"kept" {
                let jotted = Table::<Jotted>::new().get(&0).await?;
                let text = format!(
                    "pinned={} jotted={}",
                    pinned().await?,
                    jotted.map(|row| row.text).unwrap_or_default()
                );
                return Ok(Live {
                    block: 0,
                    pending: false,
                    followed: true,
                    answer: text.into_bytes(),
                });
            }
            if query.as_slice() == b"held" {
                if HELD.with(|held| held.borrow().is_none()) {
                    let text = pinned().await?;
                    HELD.with(|held| *held.borrow_mut() = Some(text));
                }
                return Ok(Live {
                    block: 0,
                    pending: false,
                    followed: true,
                    answer: HELD
                        .with(|held| held.borrow().clone())
                        .unwrap_or_default()
                        .into_bytes(),
                });
            }
            let (block, text) = TEXT.with(|t| t.borrow().clone());
            let mut answer = match query.as_slice() {
                b"big" => vec![0; live::MAX_ITEM_BYTES + 1],
                query => query.to_vec(),
            };
            answer.extend_from_slice(text.as_bytes());
            Ok(Live {
                block,
                pending: text.ends_with('?'),
                // (Followed, but for a text that ends in `~`: the board's way
                // to say it is not.)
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
    async fn turned(&self, mut image: Vec<u8>, name: String) -> Result<Turned> {
        let count = image.len() as u32;
        image.reverse();
        Ok(Turned { name, count, image })
    }
    async fn may(&self) -> Result<bool> {
        host::background().await
    }
    async fn ask(&self, reason: String) -> Result<bool> {
        host::background_ask(reason).await
    }
    async fn arm(&self, at: u64, words: String) -> Result<()> {
        // A task of the board's own: it serves no request when the wake comes.
        pcp::rt::spawn(async move {
            let said = match host::wake_at(at).await {
                Err(error) => format!("wake: {error}"),
                Ok(()) => {
                    let mut tx = host::transaction();
                    tx.add("stamp", vec![1, 2, 3]);
                    match tx.submit_under(words).await {
                        Ok(applied) => format!("applied {}", applied.id),
                        Err(error) => error.to_string(),
                    }
                }
            };
            SENT.with(|sent| sent.borrow_mut().push(said));
            SENT_MORE.with(|more| more.notify_all());
            Ok(())
        });
        Ok(())
    }
    async fn sent(&self, count: u32) -> Result<Vec<String>> {
        let more = SENT_MORE.with(|more| more.clone());
        loop {
            // (Taken before the look: a result that comes between the look
            // and the wait is not missed.)
            let next = more.wait();
            let sent = SENT.with(|sent| sent.borrow().clone());
            if sent.len() >= count as usize {
                return Ok(sent);
            }
            next.await;
        }
    }
    async fn named(&self, numbers: Vec<u64>) -> Result<Vec<String>> {
        pcp::host::account_names(numbers.into_iter().map(pcp::AccountNumber::new).collect()).await
    }
    async fn account(&self, spelling: String) -> Result<Account> {
        let found = pcp::host::account_of(&spelling).await?;
        let me = pcp::rt::user_number();
        Ok(Account {
            number: found.map(|number| number.value),
            me: me.value,
            mine: found == Some(me),
        })
    }
    async fn pin(&self, text: String) -> Result<()> {
        Table::<Pinned>::new().put(&Pinned { id: 0, text }).await
    }
    async fn jot(&self, text: String) -> Result<()> {
        Table::<Jotted>::new().put(&Jotted { id: 0, text }).await
    }
    async fn taken(&self) -> Result<Vec<String>> {
        Ok(TAKEN.with(|taken| taken.borrow().clone()))
    }
}

#[cfg(not(feature = "contract-1"))]
pcp::export! {
    contract: 2,
    interfaces: [api::Tag],
    tables: [Pinned, Jotted],
    table_changed: |change| async move { take(change).await },
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Board, &m.method, &m.body).await },
}

#[cfg(feature = "contract-1")]
pcp::export! {
    interfaces: [api::Tag],
    tables: [Pinned, Jotted],
    table_changed: |change| async move { take(change).await },
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Board, &m.method, &m.body).await },
}
