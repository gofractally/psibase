//! A board: one text and the block it was written in, read by a live query.
//! Exported with `contract: 6` (it carries streams); with the feature
//! `no-streams`, without a contract (the same module, for the refusal a
//! host gives a module that does not say it answers more than once) and
//! without the method by which an app says what a stored action of its
//! own is (`show_stored`: to a host, an app that does not show them).

use psibase_client_plugin::{
    self as pcp, host, interface, live,
    live::Live,
    page::{ScanPage, MAX_KEY},
    store::{Store, Write},
    Result, Signal,
};
use std::cell::{Cell, RefCell};

thread_local! {
    static TEXT: RefCell<(u32, String)> = RefCell::new((1, "first".to_string()));
    static CHANGED: Signal = Signal::new();
    static EVALUATED: Cell<u32> = const { Cell::new(0) };
    /// What became of each transaction the board sent of its own accord (`arm`), in order.
    static SENT: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SENT_MORE: Signal = Signal::new();
    /// What each task of the board's own that `tries_apart` started was told of its host call, in order.
    static APART: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static APART_MORE: Signal = Signal::new();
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

/// Hands the host `size` bytes of zero by the import `send`, which copies
/// what it takes before it returns.
#[cfg(target_arch = "wasm32")]
fn send_raw(size: u32) -> Result<u32> {
    #[link(wasm_import_module = "psi")]
    extern "C" {
        fn send(ptr: *const u8, len: usize);
    }
    let bytes = vec![0u8; size as usize];
    unsafe { send(bytes.as_ptr(), bytes.len()) };
    Ok(size)
}

/// Where the board is no wasm module it has no such import.
#[cfg(not(target_arch = "wasm32"))]
fn send_raw(_size: u32) -> Result<u32> {
    Err(pcp::Error::new("only a wasm module has the import `send`"))
}

/// What the host says to the host call named `call`, made as a module
/// makes one it knows only by name, with a body of no bytes: `answered`,
/// or the words it is refused in.
async fn tried(call: &str) -> String {
    let host = pcp::Remote::new(pcp::envelope::HOST);
    told(host.call_raw(call, Vec::new()).await)
}

/// What a host call came to, in the board's words: `answered`, or the
/// words it is refused in.
fn told<T>(answer: Result<T>) -> String {
    match answer {
        Ok(_) => "answered".to_string(),
        Err(refused) => refused.to_string(),
    }
}

/// What the first `count` tasks that `tries_apart` started were told, in
/// order. It waits for the thing itself, so a test waits on no clock.
async fn told_apart(count: u32) -> Vec<String> {
    let more = APART_MORE.with(|more| more.clone());
    loop {
        // (Taken before the look, as in `sent`.)
        let next = more.wait();
        let told = APART.with(|apart| apart.borrow().clone());
        if told.len() >= count as usize {
            return told;
        }
        next.await;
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
        /// A query that begins `try ` is answered with what the host says
        /// to the host call the rest of it names (`tries`) and then the
        /// text. `pending` of a text that ends in `?`; `followed` but of
        /// one that ends in `~`.
        fn live(query: Vec<u8>) -> Live;
        fn write(text: String);
        /// How often a live query was evaluated.
        fn evaluated() -> u32;
        /// The bytes given, last first, with how many they are and the name
        /// given: a call that takes bytes and answers with bytes.
        fn turned(image: Vec<u8>, name: String) -> Turned;
        // ---- the host's tables, as a plugin writes and reads them
        // (`host::proxy().table_apply`, `table_get`, `table_scan`) ----
        /// Writes ONE row of `size` bytes, none of them text and marked
        /// with `run`, under a key that is no text, reads it back, and
        /// says whether what came back is what was written. Only that
        /// word crosses to the page.
        fn table_probe(size: u32, run: u32) -> bool;
        /// Writes four rows, has a batch refused by its check, and says
        /// whether the host's pages of two rows, forward and backward and
        /// continued from the keys of their ends until a page has no rows,
        /// equal the library's own store's (`store::Store`) of the same
        /// rows.
        fn table_pages() -> bool;
        /// Writes three rows, one of them under the key of no bytes, and
        /// says what the host answers three scans of two rows: from the
        /// start, after the key of no bytes, and after the last key (a
        /// page of no rows). Each as the keys of its rows in hex (`-`: the
        /// key of no bytes), whether rows lie after it and before it, and
        /// its two ends (`none` where the page has no rows).
        fn table_scans() -> Vec<String>;
        /// Asks the host for the row under a key one byte longer than a
        /// key may be, by the host call itself (the library's `Table`
        /// refuses such a key before it sends), and says the words it is
        /// answered: the refusal's, or `answered`.
        fn table_refused() -> String;
        // ---- what a module hands its host by the import `send` ----
        /// Hands the host `size` bytes that are no envelope by the import
        /// `send` itself (the library sends only envelopes it packed), and
        /// says how many. A host's `send` takes or refuses them by their
        /// length alone; the broker drops what is no envelope.
        fn send_raw(size: u32) -> u32;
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
        // ---- a show of stored actions, as the plugin of the page that
        // lists them makes it (`host::show`) ----
        /// Hands the host ONE stored action of each account of `services`
        /// (the n-th's method is `stamp`, its data the one byte n, its
        /// sender the account `sender`), for the page that asks, and says
        /// `taken`; or the words the show is refused in.
        fn shows(services: Vec<u64>, sender: u64) -> String;
        // ---- a host call by its name alone ----
        /// Makes the host call named `call` as a module makes one it knows
        /// only by name, with a body of no bytes, and says `answered`, or
        /// the words it is refused in.
        fn tries(call: String) -> String;
        /// Starts A TASK OF THE BOARD'S OWN, which names no request it
        /// serves, and has IT make the host call named `call` as `tries`
        /// makes it. `after` says when the task makes the call, and what
        /// this call answers:
        /// `` (no text): in the entry that delivers this call; this call
        /// answers what the task was told.
        /// `sleep`: at the host's answer to a pause the task asks for
        /// first (`host::sleep`); this call answers what the task was told.
        /// `reply`: once this call has answered `started`, in the same
        /// entry; what the task was told is kept for `apart`.
        /// `reply, then sleep`: this call answers `started`; the task asks
        /// for a pause and makes the call at the host's answer to it, when
        /// this call is over; what it was told is kept for `apart`.
        /// Any other text is refused, and no task is started.
        fn tries_apart(call: String, after: String) -> String;
        /// What each task that `tries_apart` started was told, in order.
        /// Answered when there are `count` of them.
        fn apart(count: u32) -> Vec<String>;
        /// Makes each of the six calls of the person's own files, with
        /// arguments a host can read, and says of each, in the order
        /// `pick_files`, `file_info`, `read_file`, `save_file`,
        /// `write_file`, `finish_file`: `answered`, or the words it is
        /// refused in.
        fn files() -> Vec<String>;
        // ---- another app's plugin asked, and its view asked for ----
        /// Asks the plugin of the app `app` for its `presents_late` with
        /// `request`, and says what that plugin answered; or the words
        /// the call failed in.
        fn asks(app: String, request: String) -> String;
        /// Asks the host for a pause (`host::sleep`) and, at the host's
        /// answer to it, has its own app's view presented for `request`
        /// on the route `/approve` (`host::present`): `answered`, or the
        /// words it is refused in.
        fn presents_late(request: String) -> String;
    }
}

// What an app has that SHOWS ITS STORED ACTIONS: the one method a host
// looks for (`host::SHOW_STORED`). The board built with `no-streams` has
// no such method: to a host it is an app that does not show them.
#[cfg(not(feature = "no-streams"))]
interface! {
    pub trait Shows = "board.shows" {
        /// The stored action the host says this call shows
        /// (`host::shown`), in words: its `service`, `method` and `sender`
        /// by number and its `data` in hex.
        fn show_stored() -> Vec<String>;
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
                query => match query.strip_prefix(b"try ") {
                    Some(call) => tried(&String::from_utf8_lossy(call)).await.into_bytes(),
                    None => query.to_vec(),
                },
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
        expected.apply(&rows)?;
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
                ScanPage::first(2)
            } else {
                ScanPage::last(2)
            };
            let mut pages = 0;
            loop {
                let wanted = expected.scan(TABLE, &page)?;
                let received = proxy.table_scan(TABLE.to_string(), page).await?;
                if received != wanted {
                    return Ok(false);
                }
                pages += 1;
                // A page of no rows has no ends: nobody pages on from it.
                let info = received.page_info;
                page = match (forward, info.end_cursor, info.start_cursor) {
                    (true, Some(end), _) => ScanPage {
                        after: Some(end),
                        ..ScanPage::first(2)
                    },
                    (false, _, Some(start)) => ScanPage {
                        before: Some(start),
                        ..ScanPage::last(2)
                    },
                    _ => break,
                };
            }
            // Four rows by twos: two pages of rows, and the one of none.
            if pages != 3 {
                return Ok(false);
            }
        }
        Ok(true)
    }
    async fn table_scans(&self) -> Result<Vec<String>> {
        const TABLE: &str = "ProbeScans";
        let write = |key: Vec<u8>, value: Vec<u8>| Write {
            table: TABLE.to_string(),
            key,
            value: Some(value),
            ..Write::default()
        };
        let proxy = host::proxy();
        let rows = vec![
            write(vec![], vec![1]),
            write(vec![0], vec![2]),
            write(vec![0xff, 0], vec![3]),
        ];
        if !proxy.table_apply(rows).await? {
            return Err(pcp::Error::new("the rows were not written"));
        }
        let key = |key: &[u8]| match key {
            [] => "-".to_string(),
            key => hex(key),
        };
        let end = |end: &Option<Vec<u8>>| end.as_deref().map_or("none".to_string(), key);
        let after = |bound: Vec<u8>| ScanPage {
            after: Some(bound),
            ..ScanPage::first(2)
        };
        let mut said = Vec::new();
        for page in [ScanPage::first(2), after(vec![]), after(vec![0xff, 0])] {
            let got = proxy.table_scan(TABLE.to_string(), page).await?;
            let keys: Vec<String> = got.edges.iter().map(|edge| key(&edge.cursor)).collect();
            said.push(format!(
                "rows {} after {} before {} ends {} {}",
                keys.join(","),
                got.page_info.has_next_page,
                got.page_info.has_previous_page,
                end(&got.page_info.start_cursor),
                end(&got.page_info.end_cursor)
            ));
        }
        Ok(said)
    }
    async fn table_refused(&self) -> Result<String> {
        let key = vec![0xab; MAX_KEY + 1];
        Ok(
            match host::proxy().table_get("ProbeOver".to_string(), key).await {
                Ok(_) => "answered".to_string(),
                Err(refused) => refused.message().to_string(),
            },
        )
    }
    async fn send_raw(&self, size: u32) -> Result<u32> {
        send_raw(size)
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
    async fn shows(&self, services: Vec<u64>, sender: u64) -> Result<String> {
        let stored = services
            .into_iter()
            .enumerate()
            .map(|(n, service)| host::Stored {
                service: pcp::AccountNumber::new(service),
                method: STAMP,
                data: vec![n as u8],
                sender: pcp::AccountNumber::new(sender),
            })
            .collect();
        Ok(match host::show(stored).await {
            Ok(()) => "taken".to_string(),
            Err(refused) => refused.message().to_string(),
        })
    }
    async fn tries(&self, call: String) -> Result<String> {
        Ok(tried(&call).await)
    }
    async fn tries_apart(&self, call: String, after: String) -> Result<String> {
        let (answers_first, pauses) = match after.as_str() {
            "" => (false, false),
            "sleep" => (false, true),
            "reply" => (true, false),
            "reply, then sleep" => (true, true),
            other => {
                return Err(pcp::Error::new(format!(
                    "tries_apart: no such form: {other}"
                )))
            }
        };
        let before = APART.with(|apart| apart.borrow().len()) as u32;
        // A task of the board's own: the library gives it no request to name.
        pcp::rt::spawn(async move {
            if pauses {
                // (What the pause came to is not the point: the call after it is.)
                let _ = host::sleep(1).await;
            }
            let said = tried(&call).await;
            APART.with(|apart| apart.borrow_mut().push(said));
            APART_MORE.with(|more| more.notify_all());
            Ok(())
        });
        if answers_first {
            return Ok("started".to_string());
        }
        let told = told_apart(before + 1).await;
        Ok(told.into_iter().nth(before as usize).unwrap_or_default())
    }
    async fn apart(&self, count: u32) -> Result<Vec<String>> {
        Ok(told_apart(count).await)
    }
    async fn files(&self) -> Result<Vec<String>> {
        let options = host::PickOptions {
            files: true,
            ..Default::default()
        };
        Ok(vec![
            told(host::pick_files(options).await),
            told(host::proxy().file_info(1).await),
            told(host::read_file(1, 0, 1).await),
            told(host::save_file("notes.txt").await),
            told(host::write_file(1, 0, vec![1]).await),
            told(host::finish_file(1).await),
        ])
    }
    async fn asks(&self, app: String, request: String) -> Result<String> {
        let plugin = api::Proxy(pcp::Remote::to(app));
        Ok(match plugin.presents_late(request).await {
            Ok(said) => said,
            Err(failed) => failed.to_string(),
        })
    }
    async fn presents_late(&self, request: String) -> Result<String> {
        // (What the pause came to is not the point: the call after it is.)
        let _ = host::sleep(1).await;
        Ok(told(host::present("/approve", request).await))
    }
}

#[cfg(not(feature = "no-streams"))]
impl ShowsHandler for Board {
    async fn show_stored(&self) -> Result<Vec<String>> {
        let stored = host::shown().await?;
        Ok(vec![
            format!("service {}", stored.service.value),
            format!("method {}", stored.method.value),
            format!("data {}", hex(&stored.data)),
            format!("sender {}", stored.sender.value),
        ])
    }
}

#[cfg(not(feature = "no-streams"))]
pcp::export! {
    contract: 6,
    interfaces: [api::Tag, shows::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move {
        match m.method.as_str() {
            host::SHOW_STORED => shows_dispatch(&Board, &m.method, &m.body).await,
            _ => api_dispatch(&Board, &m.method, &m.body).await,
        }
    },
}

#[cfg(feature = "no-streams")]
pcp::export! {
    interfaces: [api::Tag],
    tables: [],
    dispatch: |m: pcp::Incoming| async move { api_dispatch(&Board, &m.method, &m.body).await },
}
