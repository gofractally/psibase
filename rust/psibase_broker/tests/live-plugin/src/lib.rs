//! A board: one text and the block it was written in, read by a live query.
//! Exported with `contract: 2`; with the feature `contract-1`, without a
//! contract (the same module, for the refusal a host gives a module that
//! does not say it answers more than once).

use psibase_client_plugin::{self as pcp, interface, live, live::Live, Result, Signal};
use std::cell::{Cell, RefCell};

thread_local! {
    static TEXT: RefCell<(u32, String)> = RefCell::new((1, "first".to_string()));
    static CHANGED: Signal = Signal::new();
    static EVALUATED: Cell<u32> = const { Cell::new(0) };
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
        /// What the host calls each account of `numbers`, in the order
        /// given: the host's `account_names`, asked as a plugin asks it.
        fn named(numbers: Vec<u64>) -> Vec<String>;
        /// The account the host finds under `spelling` (its `account_of`),
        /// the signed-in user's own number, and whether the two are one.
        fn account(spelling: String) -> Account;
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
