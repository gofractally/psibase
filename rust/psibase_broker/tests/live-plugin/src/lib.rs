//! A board: one text and the block it was written in, read by a live query.
//! Exported with `contract: 2`; with the feature `contract-1`, without a
//! contract (the same module, for the refusal a host gives a module that
//! does not say it answers more than once).

use psibase_client_plugin::{
    self as pcp, host, interface, live,
    live::Live,
    store::{Store, Write},
    Page, Result, Signal,
};
use std::cell::{Cell, RefCell};

thread_local! {
    static TEXT: RefCell<(u32, String)> = RefCell::new((1, "first".to_string()));
    static CHANGED: Signal = Signal::new();
    static EVALUATED: Cell<u32> = const { Cell::new(0) };
    /// What became of each transaction the board sent of its own accord (`arm`), in order.
    static SENT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SENT_MORE: Signal = Signal::new();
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
        /// Write one binary row and fetch it back. Only the result crosses the page boundary.
        fn table_probe(size: u32, run: u32) -> bool;
        /// Compare paginated host reads against the plugin's own ordered store after a failed batch.
        fn table_pages() -> bool;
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
        // ---- what the board's own actions answered, as a plugin reads it
        // (`Applied::answer`) ----
        /// Sends `actions` actions `stamp` of the board's own in ONE
        /// transaction, for the page that asks (`submit`; the n-th
        /// action's data is the one byte n), and says what the library
        /// hands the board at each of the first `places` places: the number
        /// that action answered (`answer::<u32>`), `none` where no answers
        /// were handed, or `error: ` and the library's words.
        fn answered(actions: u32, places: u32) -> Vec<String>;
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
    async fn table_probe(&self, size: u32, run: u32) -> Result<bool> {
        let table = "Probe".to_string();
        let key = vec![0xff, 0, 0x80];
        let mut row = vec![0x80 | (run as u8 & 0x3f); size as usize];
        for (dst, byte) in row.iter_mut().skip(1).zip(run.to_le_bytes()) {
            *dst = byte;
        }
        let write = Write {
            table: table.clone(),
            key: key.clone(),
            value: Some(row.clone()),
            ..Write::default()
        };
        let proxy = host::proxy();
        if !proxy.table_apply(vec![write]).await? {
            return Ok(false);
        }
        Ok(proxy.table_get(table, key).await? == Some(row))
    }
    async fn table_pages(&self) -> Result<bool> {
        const TABLE: &str = "ProbePages";
        let write = |key, value| Write {
            table: TABLE.to_string(),
            key,
            value: Some(value),
            ..Write::default()
        };
        let rows = vec![
            write(vec![0xff], vec![0x80, 2]),
            write(vec![0, 0xff], vec![]),
            write(vec![0x80], vec![0xff, 0, 1]),
            write(vec![0x80, 0], vec![0x80]),
        ];
        let proxy = host::proxy();
        let mut expected = Store::default();
        expected.apply(&rows);
        if !proxy.table_apply(rows).await? {
            return Ok(false);
        }
        let conflict = Write {
            check: true,
            expect: Some(vec![0x80, 3]),
            ..write(vec![0xff], vec![])
        };
        if proxy
            .table_apply(vec![write(vec![0x80], vec![]), conflict])
            .await?
        {
            return Ok(false);
        }
        for forward in [true, false] {
            let mut page = if forward {
                Page::first(2)
            } else {
                Page::last(2)
            };
            for _ in 0..3 {
                let wanted = expected.range(TABLE, &page)?;
                let received = proxy.table_range(TABLE.to_string(), page).await?;
                if received != wanted {
                    return Ok(false);
                }
                let info = received.page_info;
                page = if forward {
                    Page::after(2, info.end_cursor)
                } else {
                    Page::before(2, info.start_cursor)
                };
            }
        }
        Ok(true)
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
    async fn answered(&self, actions: u32, places: u32) -> Result<Vec<String>> {
        let mut tx = host::transaction();
        for n in 0..actions {
            tx.add("stamp", vec![n as u8]);
        }
        let applied = tx.submit().await?;
        Ok((0..places as usize)
            .map(|place| match applied.answer::<u32>(place) {
                Ok(Some(number)) => number.to_string(),
                Ok(None) => "none".to_string(),
                Err(error) => format!("error: {error}"),
            })
            .collect())
    }
}

#[cfg(not(feature = "contract-1"))]
pcp::export! {
    contract: 2,
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Board, &m.method, &m.body).await },
}

#[cfg(feature = "contract-1")]
pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Board, &m.method, &m.body).await },
}
