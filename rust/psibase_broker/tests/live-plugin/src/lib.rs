//! A board: one text and the block it was written in, read by a live query.
//! Exported with `contract: 4` (it carries streams); with the feature
//! `no-streams`, without a contract (the same module, for the refusal a
//! host gives a module that does not say it answers more than once).

use psibase_client_plugin::{self as pcp, host, interface, live, live::Live, Result, Signal};
use std::cell::{Cell, RefCell};

thread_local! {
    static TEXT: RefCell<(u32, String)> = RefCell::new((1, "first".to_string()));
    static CHANGED: Signal = Signal::new();
    static EVALUATED: Cell<u32> = const { Cell::new(0) };
    /// What became of each transaction the board sent of its own accord (`arm`), in order.
    static SENT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SENT_MORE: Signal = Signal::new();
}

/// The board's one action, by the number the chain calls it by: made here,
/// when the board is compiled.
const STAMP: pcp::MethodNumber = pcp::method!("stamp");

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What the library hands the board at `place` of a transaction that was
/// applied: the number the action there answered, `none` where no answers
/// were handed, or `error: ` and the library's words.
fn handed(applied: &host::Applied, place: usize) -> String {
    match applied.answer::<u32>(place) {
        Ok(Some(number)) => number.to_string(),
        Ok(None) => "none".to_string(),
        Err(error) => format!("error: {error}"),
    }
}

fn sealed_said(said: host::SealedAnswer) -> Vec<String> {
    [
        format!("declined {}", said.declined),
        format!("result {}", hex(&said.result)),
    ]
    .into_iter()
    .chain(said.sealed.iter().map(|one| format!("sealed {}", hex(one))))
    .collect()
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
        /// accord, in order: `applied <id>` (the id's 32 bytes in hex;
        /// `applied` alone where the host was not told the id), or the
        /// refusal's words.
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
        // ---- a send that carries evidence, as a plugin makes it
        // (`Transaction::evidence`) ----
        /// Sends ONE action `stamp` of the board's own (its data the one
        /// byte 0) in one transaction that carries ONE piece of evidence,
        /// for the page that asks (`submit`): the claim `claim`, which the
        /// account whose number is `verify` checks against `proof`. Says
        /// what the library hands the board at the action's place, as
        /// `answered` says it for each of its places. A send that is
        /// refused is this call's failure, in the refusal's words.
        fn proved(verify: u64, claim: Vec<u8>, proof: Vec<u8>) -> Vec<String>;
        // ---- a sealed module of the board's own, as a plugin has it run
        // (`host::sealed_run`) ----
        /// Has `method` of the board's sealed module `amounts` run on
        /// `count` records (the n-th is the bytes n, 0, 255) and the
        /// arguments `args`, and says what the host answered: `declined`
        /// and the module's code, `result` and its bytes in hex, then
        /// `sealed` and its bytes in hex for each record the module had
        /// sealed.
        fn sealed(method: String, count: u32, args: Vec<u8>) -> Vec<String>;
        /// The same of the sealed module `prove` that the package `tools`
        /// publishes, named by `hash` (`host::sealed_run_shared`).
        fn sealed_shared(hash: String, method: String, count: u32, args: Vec<u8>) -> Vec<String>;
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
                    tx.add(STAMP, vec![1, 2, 3]);
                    match tx.submit_under(words).await {
                        Ok(applied) => match applied.id {
                            Some(id) => format!("applied {}", hex(&id)),
                            None => "applied".to_string(),
                        },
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
            tx.add(STAMP, vec![n as u8]);
        }
        let applied = tx.submit().await?;
        Ok((0..places as usize)
            .map(|place| handed(&applied, place))
            .collect())
    }
    async fn proved(&self, verify: u64, claim: Vec<u8>, proof: Vec<u8>) -> Result<Vec<String>> {
        let mut tx = host::transaction();
        tx.add(STAMP, vec![0]);
        tx.evidence(pcp::AccountNumber::new(verify), claim, proof);
        let applied = tx.submit().await?;
        Ok(vec![handed(&applied, 0)])
    }
    async fn sealed(&self, method: String, count: u32, args: Vec<u8>) -> Result<Vec<String>> {
        let records = (0..count).map(|n| vec![n as u8, 0, 255]).collect();
        Ok(sealed_said(
            host::sealed_run("amounts", &method, records, args).await?,
        ))
    }
    async fn sealed_shared(
        &self,
        hash: String,
        method: String,
        count: u32,
        args: Vec<u8>,
    ) -> Result<Vec<String>> {
        let records = (0..count).map(|n| vec![n as u8, 0, 255]).collect();
        Ok(sealed_said(
            host::sealed_run_shared("tools", "prove", &hash, &method, records, args).await?,
        ))
    }
}

#[cfg(not(feature = "no-streams"))]
pcp::export! {
    contract: 4,
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Board, &m.method, &m.body).await },
}

#[cfg(feature = "no-streams")]
pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Board, &m.method, &m.body).await },
}
