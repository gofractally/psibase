//! What the view holds and what it draws, with no terminal and no host:
//! the answers of its live queries as they came, which screen is in
//! front, what is being typed, and what the keys mean. `lib.rs` opens the
//! queries, hands their answers in, and does what [`Model::press`] asks.
//!
//! The view works nothing out of the bridge's state and reads nothing: it
//! draws the last answer of each query. It decides nothing about when to
//! ask again: an answer comes when what its query selects changed.
//!
//! EVERY COIN OF THE BRIDGE IS SHOWN AS ITSELF: by what the plugin says it
//! is called here (`label`: `eth`, `eth.usdt`, or `eth.#9` until its token
//! is named), with an amount written with the coin's own places
//! ([`coin_text`]). What a coin's contract calls itself (`said`) is a
//! stranger's word: it is drawn in quotes, as the contract's own claim,
//! beside the contract's address, and never where a name is.

use crate::queries::{batch, mine, moves, public, relay, wallet};
use ethereum_client_api::{batch_status, coin_text, coin_units, eth, move_state, status, EthCall};
use psibase_client_plugin::kind;
use psibase_client_plugin::live::Live;

pub const TABS: [&str; 6] = [
    "Bridge", "Deposit", "Withdraw", "Activity", "Explorer", "Relay",
];
pub const BRIDGE: usize = 0;
pub const DEPOSIT: usize = 1;
pub const WITHDRAW: usize = 2;
pub const ACTIVITY: usize = 3;
pub const EXPLORER: usize = 4;
pub const RELAY: usize = 5;

/// The view was built for other definitions than the plugin answers by.
pub const UPDATED: &str =
    "The bridge's app was updated since this view was opened: close it and open it again.";
pub const NO_SIGNATURE: &str =
    "no signature is published and waiting: the signing providers publish them (Esc, then Enter, reads the batch again)";

/// How a part of a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Head,
    Dim,
    Bold,
    Good,
    Bad,
    /// The screen in front, among the tabs.
    Tab,
    /// The row chosen in a list.
    Chosen,
}

/// One line of the screen: its parts, and the key it stands for when it
/// is pointed at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub parts: Vec<(Kind, String)>,
    pub hit: Option<String>,
}

impl Row {
    pub fn text(&self) -> String {
        self.parts.iter().map(|(_, text)| text.as_str()).collect()
    }
}

fn row(kind: Kind, text: impl Into<String>) -> Row {
    Row {
        parts: vec![(kind, text.into())],
        hit: None,
    }
}

fn key(kind: Kind, text: impl Into<String>, key: &str) -> Row {
    Row {
        parts: vec![(kind, text.into())],
        hit: Some(key.to_string()),
    }
}

/// What is being typed, and for what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    DepositAmount,
    /// A coin to bring over: its contract's address on Ethereum.
    BringContract,
    ClaimRecipient,
    /// A withdrawal: first where to, then how much.
    WithdrawAddress,
    WithdrawAmount,
    /// A proof to publish: the path of a file that holds its steps.
    ProofFile,
    /// A deposit to bring over: its Ethereum transaction's hash.
    DepositHash,
    /// WHICH of several deposits a key is for: the first digits of its
    /// transaction's hash, as its line shows them.
    WhichBring,
    WhichForget,
    /// The account's own Ethereum node, and its own beacon node: an
    /// `https://` address each (empty: none).
    OwnNode,
    OwnBeacon,
}

impl Prompt {
    /// The most characters of what is typed for it.
    fn room(self) -> usize {
        match self {
            Prompt::ProofFile => 400,
            // (As long as the plugin takes an address of a node.)
            Prompt::OwnNode | Prompt::OwnBeacon => 200,
            _ => 80,
        }
    }
}

/// What the view asks to have done: an intent of the plugin's, or leaving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Leave,
    /// Of the coin whose token this is.
    Withdraw {
        token: u32,
        address: String,
        amount: u64,
    },
    Cancel {
        request: u64,
    },
    MakeBatch,
    Gather {
        batch: u64,
        signer: u8,
    },
    /// The steps are in the file `path` names, which the client reads.
    Prove {
        path: String,
    },
    /// The calls that move `amount` of the coin in. `approve`: the coin
    /// has a contract, which is asked to allow the vault first (the
    /// plugin's `approve_call`), and then the vault's deposit; ETH has
    /// none, and is the deposit alone.
    DepositCall {
        token: u32,
        amount: u64,
        approve: bool,
    },
    /// The vault's `register` for a contract the person typed.
    RegisterCall {
        contract: String,
    },
    BatchCall {
        nonce: u64,
    },
    /// For what the vault keeps of the coin whose token this is.
    ClaimCall {
        token: u32,
        recipient: String,
    },
    /// A deposit sent from any wallet, by its transaction's hash as it
    /// was typed: followed, and read.
    DepositAdd {
        hash: String,
    },
    /// Ethereum is read once for the deposits on the list.
    DepositRead,
    /// The proof that is ready for this deposit is published.
    DepositBring {
        hash: String,
    },
    DepositForget {
        hash: String,
    },
    /// The account's own Ethereum node, and its own beacon node, as typed.
    ServersOwn {
        address: String,
    },
    BeaconsOwn {
        address: String,
    },
}

/// What became of something asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// Its transaction was applied: the transaction's id.
    Sent(String),
    /// Each step's transaction was applied: their ids.
    Proved(Vec<String>),
    /// The Ethereum calls, to be shown in the order they are to be sent.
    Calls(Vec<EthCall>),
    /// It was done, and no transaction of this network was needed for it.
    Done,
}

/// Why it was not done: the failure's kind, and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub kind: String,
    pub text: String,
}

impl Refusal {
    pub fn words(text: impl Into<String>) -> Refusal {
        Refusal {
            kind: kind::PLUGIN.to_string(),
            text: text.into(),
        }
    }
}

#[derive(Default)]
pub struct Model {
    /// The terminal's size, as far as it was said.
    pub cols: u16,
    pub rows: u16,
    pub tab: usize,

    /// The first answer of what everybody sees came.
    pub answered: bool,
    /// The block that answer is as of, and whether the plugin is told each
    /// change as it happens.
    pub block: u32,
    pub followed: bool,
    /// Why what everybody sees could not be answered, if it could not.
    pub public_failed: String,
    pub bridge: Option<public::DataBridge>,
    /// The bridge's coins, as the plugin says them (ETH is first).
    pub coins: Vec<public::DataCoins>,
    pub batches: Vec<public::DataBatches>,
    /// The coin a deposit, a withdrawal or a collection is of: its token.
    /// None, or one the bridge no longer says: the first of its coins.
    pub coin: Option<u32>,

    /// Who is signed in, as the plugin says; empty: nobody.
    pub user: String,
    pub mine: Option<mine::DataMine>,
    pub mine_failed: String,
    /// The answer shows something the chain has not said yet.
    pub pending: bool,

    pub relay: Option<relay::DataRelay>,
    pub relay_failed: String,

    /// What the plugin says of the vault that holds the keys of the
    /// account's own Ethereum wallet, in its words; empty: nothing.
    pub wallet_said: String,

    /// The deposits the account brings over itself, as the plugin says
    /// them, and its own Ethereum node and beacon node (empty: none).
    pub moves: Option<moves::DataMoves>,
    pub moves_failed: String,
    pub own_node: String,
    pub own_beacon: String,

    /// Which of the user's lists the Activity shows: 0 withdrawals, 1
    /// deposits, 2 what the vault keeps.
    pub activity: usize,
    pub selected: usize,
    /// The batch in front, if one is.
    pub detail: Option<u64>,
    /// The batch the open query is of (`lib.rs` keeps the two the same).
    pub detail_asked: Option<u64>,
    /// That query's answer came, and what it said.
    pub detail_answered: bool,
    pub detail_said: Option<batch::DataBatch>,
    pub detail_failed: String,

    /// The Ethereum calls in front, in the order they are to be sent.
    pub calls: Vec<EthCall>,
    pub input: Option<(Prompt, String)>,
    /// A withdrawal being typed: where to.
    pub to: String,
    pub message: String,
    pub failed: bool,
}

/// The answer's data and errors, or why the answer could not be read.
macro_rules! read {
    ($module:ident, $item:expr) => {
        $item.and_then(|live: Live| match $module::read(&live.answer) {
            Ok($module::Answer::Data { data, errors }) => Ok((
                (live.block, live.pending, live.followed),
                data,
                errors
                    .first()
                    .map(|e| e.message.clone())
                    .unwrap_or_default(),
            )),
            Ok($module::Answer::Refused(why)) => Err(why),
            Ok($module::Answer::OtherDefinitions) => Err(UPDATED.to_string()),
            Err(why) => Err(why.to_string()),
        })
    };
}

fn short(text: &str, keep: usize) -> String {
    let count = text.chars().count();
    if count <= keep * 2 + 1 {
        return text.to_string();
    }
    let head: String = text.chars().take(keep).collect();
    let tail: String = text.chars().skip(count - keep).collect();
    format!("{head}…{tail}")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A coin as a row of an answer carries it: what it is called here (the
/// plugin's `label`) and how many places an amount of it has.
pub trait Called {
    fn label(&self) -> &str;
    fn places(&self) -> u8;
}

macro_rules! called {
    ($($coin:ty),* $(,)?) => {$(
        impl Called for $coin {
            fn label(&self) -> &str {
                &self.label
            }
            fn places(&self) -> u8 {
                self.places as u8
            }
        }
    )*};
}
called!(
    public::DataCoins,
    public::DataBatchesSumsCoin,
    mine::DataMineHeldCoin,
    mine::DataMineDepositsCoin,
    mine::DataMineWithdrawalsCoin,
    mine::DataMineKeptCoin,
    batch::DataBatchPaymentsCoin,
);

/// THE ONE PLACE AN AMOUNT OF A COIN IS WRITTEN: the figure, with the
/// coin's own places.
fn figure(units: u64, coin: &impl Called) -> String {
    coin_text(units, coin.places())
}

/// The figure, and what the coin is called here: `2.500000 eth.usdt`.
fn amount(units: u64, coin: &impl Called) -> String {
    format!("{} {}", figure(units, coin), coin.label())
}

/// What a batch pays, coin by coin: `0.00800000 eth, 3.000000 eth.usdt`.
fn sums(batch: &public::DataBatches) -> String {
    batch
        .sums
        .iter()
        .map(|sum| amount(sum.total, &sum.coin))
        .collect::<Vec<_>>()
        .join(", ")
}

/// WHAT A COIN IS, under a coin whose token has no name the plugin says:
/// its contract's address and, in quotes, what that contract calls itself.
/// A stranger's word, marked as the contract's own claim: never the coin's
/// name. (ETH has no contract; a named coin is known by its name.)
fn stranger(coin: &public::DataCoins) -> Option<String> {
    if coin.name.is_some() || coin.contract.is_empty() {
        return None;
    }
    let said = match &coin.said {
        Some(said) => format!("  calls itself “{said}”"),
        None => String::new(),
    };
    Some(format!("0x{}{said}", hex(&coin.contract)))
}

/// A transaction's id, as far as a line has room for one.
fn transaction(id: &str) -> String {
    match id.is_empty() {
        true => String::new(),
        false => format!(
            "  ·  transaction {}…",
            id.chars().take(12).collect::<String>()
        ),
    }
}

/// Whether signer `i`'s signature is gathered into the batch.
fn gathered(mask: u64, i: usize) -> bool {
    mask >> i & 1 == 1
}

/// What a batch waits for, in words. `published`: the signers' published
/// signatures, where the batch's detail is known.
/// A time of this chain (seconds since 1970) as a date and a time of day,
/// in UTC: a terminal's own clock and zone are not asked.
pub fn utc(seconds: u64) -> String {
    let (days, rest) = ((seconds / 86_400) as i64, seconds % 86_400);
    // (Days since 1970 as a date of the calendar: the count of days is
    // shifted to begin on 1 March 0000, so a leap day ends its year.)
    let shifted = days + 719_468;
    let (era, day_of_era) = (shifted.div_euclid(146_097), shifted.rem_euclid(146_097));
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

pub fn stage(settled: bool, ready: bool, mask: u64, published: Option<&[bool]>) -> String {
    if settled {
        return "settled: its execution on Ethereum was proved here".to_string();
    }
    if ready {
        return "signed: anybody can execute it on Ethereum; then its proof settles it here"
            .to_string();
    }
    let have = (0..3).filter(|i| gathered(mask, *i)).count();
    match published {
        None => format!("{have} of 2 signatures gathered"),
        Some(published) => {
            let waiting = (0..3)
                .filter(|i| published.get(*i).copied().unwrap_or(false) && !gathered(mask, *i))
                .count();
            match waiting {
                0 => format!("{have} of 2 signatures gathered: waiting for the signing providers"),
                n => {
                    format!(
                        "{have} of 2 signatures gathered: {n} more published and ready to gather"
                    )
                }
            }
        }
    }
}

fn status_words(state: u64, pending: bool) -> &'static str {
    match (state as u8, pending) {
        (status::QUEUED, true) => "asking… (not yet said)",
        (status::CANCELLED, true) => "cancelling…",
        (status::QUEUED, false) => "queued",
        (status::IN_BATCH, _) => "in a batch",
        (status::PAID, _) => "paid",
        (status::CANCELLED, false) => "cancelled",
        _ => "?",
    }
}

impl Model {
    fn say(&mut self, result: Result<String, String>) {
        (self.message, self.failed) = match result {
            Ok(text) => (text, false),
            Err(text) => (text, true),
        };
    }

    // ------------------------------------------------ the answers

    /// An answer of what everybody sees, or why the query ended.
    pub fn public(&mut self, item: Result<Live, String>) {
        self.answered = true;
        match read!(public, item) {
            Ok(((block, _, followed), data, failed)) => {
                self.block = block;
                self.followed = followed;
                self.public_failed = failed;
                let data = data.map(|data| (data.bridge, data.coins, data.batches));
                let (bridge, coins, batches) = data.unwrap_or_default();
                self.bridge = bridge.flatten();
                self.coins = coins.flatten().unwrap_or_default();
                self.batches = batches.flatten().unwrap_or_default();
            }
            Err(why) => self.public_failed = why,
        }
        self.keep_selection();
    }

    /// An answer of what is the signed-in account's own.
    pub fn mine(&mut self, item: Result<Live, String>) {
        match read!(mine, item) {
            Ok(((_, pending, _), data, failed)) => {
                self.pending = pending;
                self.mine_failed = failed;
                let data = data.map(|data| (data.user, data.mine));
                let (user, mine) = data.unwrap_or_default();
                self.user = user.unwrap_or_default();
                self.mine = mine.flatten();
            }
            Err(why) => self.mine_failed = why,
        }
        self.keep_selection();
    }

    /// An answer of the relay's state.
    pub fn relay(&mut self, item: Result<Live, String>) {
        match read!(relay, item) {
            Ok((_, data, failed)) => {
                self.relay_failed = failed;
                self.relay = data.and_then(|data| data.relay).flatten();
            }
            Err(why) => self.relay_failed = why,
        }
    }

    /// An answer of the account's own Ethereum wallet: the vault's state,
    /// in the plugin's words. (Where the wallet cannot be answered there
    /// is nothing to say of it here: the bridge's own failures have their
    /// own lines.)
    pub fn wallet(&mut self, item: Result<Live, String>) {
        self.wallet_said = match read!(wallet, item) {
            Ok((_, data, _)) => data
                .and_then(|data| data.wallet)
                .flatten()
                .map(|wallet| wallet.vault_said)
                .unwrap_or_default(),
            Err(_) => String::new(),
        };
    }

    /// An answer of the deposits the account brings over itself, and of
    /// its own two nodes.
    pub fn moves(&mut self, item: Result<Live, String>) {
        match read!(moves, item) {
            Ok((_, data, failed)) => {
                self.moves_failed = failed;
                let data = data.map(|data| (data.moves, data.servers, data.beacons));
                let (moves, servers, beacons) = data.unwrap_or_default();
                self.moves = moves.flatten();
                self.own_node = servers.flatten().map(|s| s.own).unwrap_or_default();
                self.own_beacon = beacons.flatten().map(|s| s.own).unwrap_or_default();
            }
            Err(why) => self.moves_failed = why,
        }
    }

    /// The deposits the account brings over itself.
    fn own_deposits(&self) -> &[moves::DataMovesDeposits] {
        self.moves.as_ref().map_or(&[], |moves| &moves.deposits)
    }

    /// The deposits `o` may be for: each whose proof the plugin says is
    /// ready, and that is not being brought over now.
    fn ready(&self) -> Vec<String> {
        self.own_deposits()
            .iter()
            .filter(|d| d.state as u8 == move_state::READY && !d.bringing)
            .map(|d| d.hash.clone())
            .collect()
    }

    /// The deposits `x` may be for: THE PLUGIN'S OWN RULE, and no other
    /// is made here: every one that is not being brought over now.
    fn free(&self) -> Vec<String> {
        self.own_deposits()
            .iter()
            .filter(|d| !d.bringing)
            .map(|d| d.hash.clone())
            .collect()
    }

    /// `o` for the deposit `hash`: said which, and asked of the plugin.
    fn bring(&mut self, hash: String) -> Vec<Ask> {
        self.say(Ok(format!("Bringing 0x{} over…", short(&hash, 8))));
        vec![Ask::DepositBring { hash }]
    }

    /// The one of `among` whose hash begins with what was typed (with or
    /// without `0x`, in either case); said why where it is none, or more
    /// than one.
    fn which(&mut self, typed: &str, among: Vec<String>) -> Option<String> {
        let digits = typed.trim().to_ascii_lowercase();
        let digits = digits.strip_prefix("0x").unwrap_or(&digits);
        let mut begin = among.into_iter().filter(|hash| hash.starts_with(digits));
        match (digits.is_empty(), begin.next(), begin.next()) {
            (true, _, _) => self.say(Err(
                "the first digits of its hash, as its line shows them".to_string()
            )),
            (_, None, _) => self.say(Err(format!("none of them begins with 0x{digits}"))),
            (_, Some(hash), None) => return Some(hash),
            _ => self.say(Err(format!(
                "more than one begins with 0x{digits}: type more of it"
            ))),
        }
        None
    }

    /// An answer of the batch `nonce`'s detail. (One that is no longer in
    /// front says nothing.)
    pub fn batch(&mut self, nonce: u64, item: Result<Live, String>) {
        if self.detail_asked != Some(nonce) {
            return;
        }
        self.detail_answered = true;
        match read!(batch, item) {
            Ok((_, data, failed)) => {
                self.detail_failed = failed;
                self.detail_said = data.and_then(|data| data.batch).flatten();
            }
            Err(why) => self.detail_failed = why,
        }
    }

    /// Where the batch in front is not the one the open query is of:
    /// what is to be open now (none: nothing). `lib.rs` lets go of the
    /// query before and opens this one.
    pub fn ask_batch(&mut self) -> Option<Option<u64>> {
        if self.detail == self.detail_asked {
            return None;
        }
        self.detail_asked = self.detail;
        self.detail_answered = false;
        self.detail_said = None;
        self.detail_failed.clear();
        Some(self.detail)
    }

    // ------------------------------------------------ the lists

    fn withdrawals(&self) -> &[mine::DataMineWithdrawals] {
        self.mine.as_ref().map_or(&[], |mine| &mine.withdrawals)
    }

    fn deposits(&self) -> &[mine::DataMineDeposits] {
        self.mine.as_ref().map_or(&[], |mine| &mine.deposits)
    }

    /// What the vault keeps for the addresses the account's paid
    /// withdrawals went to, as the plugin holds it.
    fn kept(&self) -> &[mine::DataMineKept] {
        self.mine.as_ref().map_or(&[], |mine| &mine.kept)
    }

    /// The coin a deposit, a withdrawal or a collection is of: the one
    /// chosen, while the bridge says it; else the first of its coins.
    pub fn chosen(&self) -> Option<&public::DataCoins> {
        self.coins
            .iter()
            .find(|coin| Some(coin.token as u32) == self.coin)
            .or_else(|| self.coins.first())
    }

    /// The coin `by` places after the chosen one becomes the chosen one.
    fn choose(&mut self, by: isize) {
        let Some(chosen) = self.chosen().map(|coin| coin.token) else {
            return;
        };
        let at = self.coins.iter().position(|coin| coin.token == chosen);
        let last = self.coins.len() as isize - 1;
        let at = (at.unwrap_or(0) as isize + by).clamp(0, last) as usize;
        self.coin = Some(self.coins[at].token as u32);
    }

    /// What the bridge holds for the account of the coin `token`, written
    /// with that coin's places; none: the plugin has not said.
    fn held(&self, token: u32) -> Option<String> {
        let held = self.mine.as_ref()?.held.iter();
        held.filter(|held| held.coin.token as u32 == token)
            .map(|held| figure(held.amount, &held.coin))
            .next()
    }

    /// How many rows the list in front has; none: the screen shows no list.
    pub fn list_len(&self) -> Option<usize> {
        match self.tab {
            ACTIVITY if self.activity % 3 == 0 => Some(self.withdrawals().len()),
            ACTIVITY if self.activity % 3 == 1 => Some(self.deposits().len()),
            ACTIVITY => Some(self.kept().len()),
            // Batches only: there is no list of everybody's deposits or
            // withdrawals (an account's rows are answered to that account).
            EXPLORER => Some(self.batches.len()),
            _ => None,
        }
    }

    fn keep_selection(&mut self) {
        let rows = self.list_len().unwrap_or(0);
        self.selected = self.selected.min(rows.saturating_sub(1));
    }

    /// How many rows of a list the screen has room for.
    fn room(&self) -> usize {
        let rows = if self.rows == 0 { 24 } else { self.rows };
        usize::from(rows.saturating_sub(9)).clamp(3, 50)
    }

    fn open_tab(&mut self, tab: usize) {
        self.tab = tab.min(TABS.len() - 1);
        self.selected = 0;
        self.detail = None;
        self.input = None;
        self.calls.clear();
    }

    /// The batch row the detail in front is of, if it is among the batches.
    fn detail_row(&self) -> Option<&public::DataBatches> {
        let nonce = self.detail?;
        self.batches.iter().find(|b| b.nonce == nonce)
    }

    // ------------------------------------------------ the keys

    pub fn hint(&self) -> String {
        if self.input.is_some() {
            return "Enter done   Esc cancel".to_string();
        }
        if !self.calls.is_empty() {
            return "Esc close   (send it with your own Ethereum wallet)".to_string();
        }
        if self.detail.is_some() {
            return "g gather a published signature   x the call that executes it   Esc back"
                .to_string();
        }
        let tabs = "1-6 screens   Esc leave";
        match self.tab {
            // (The keys of a deposit brought over oneself are each on a
            // line of the screen: h, r, o, x, n, e.)
            DEPOSIT => format!("↑↓ a coin   d deposit   b bring a coin over   {tabs}"),
            WITHDRAW => format!("↑↓ a coin   w withdraw   {tabs}"),
            ACTIVITY => format!(
                "Tab withdrawals/deposits/kept   ↑↓ a row   c cancel, or collect what is kept   {tabs}"
            ),
            EXPLORER => format!("↑↓ a row   Enter a batch   {tabs}"),
            RELAY => {
                format!("m make a batch   c collect what the vault keeps   p publish a proof   {tabs}")
            }
            _ => tabs.to_string(),
        }
    }

    /// A key, or a line pointed at (its key): what is to be asked of the
    /// plugin for it, if anything.
    pub fn press(&mut self, code: &str, ctrl: bool) -> Vec<Ask> {
        // Typing.
        if let Some((prompt, _)) = self.input.clone() {
            match code {
                "Esc" => self.input = None,
                "Enter" => {
                    let text = self.input.take().map(|(_, text)| text).unwrap_or_default();
                    return self.typed(prompt, text);
                }
                "Backspace" => {
                    if let Some((_, text)) = &mut self.input {
                        text.pop();
                    }
                }
                c if c.chars().count() == 1 && !ctrl => {
                    if let Some((_, text)) = &mut self.input {
                        if text.chars().count() < prompt.room() {
                            text.push_str(c);
                        }
                    }
                }
                _ => {}
            }
            return vec![];
        }
        // Calls that are shown: Esc closes them.
        if !self.calls.is_empty() {
            if matches!(code, "Esc" | "Enter" | "q") {
                self.calls.clear();
            }
            return vec![];
        }
        // A batch that is in front.
        if let Some(nonce) = self.detail {
            match code {
                "Esc" | "q" => self.detail = None,
                "g" => {
                    // The first signer whose signature is published and not gathered.
                    let mask = self.detail_row().map_or(0, |b| b.gathered as u64);
                    let ready = self.detail_said.as_ref().and_then(|d| {
                        (0..3).find(|i| {
                            d.published.get(*i).copied().unwrap_or(false) && !gathered(mask, *i)
                        })
                    });
                    match ready {
                        Some(signer) => {
                            self.say(Ok("Gathering…".to_string()));
                            return vec![Ask::Gather {
                                batch: nonce,
                                signer: signer as u8,
                            }];
                        }
                        None => self.say(Err(NO_SIGNATURE.to_string())),
                    }
                }
                "x" => return vec![Ask::BatchCall { nonce }],
                _ => {}
            }
            return vec![];
        }
        match code {
            // The top level: Esc leaves (the client shows the landing page).
            "Esc" | "q" => return vec![Ask::Leave],
            "1" | "2" | "3" | "4" | "5" | "6" => {
                self.open_tab(code.parse::<usize>().unwrap_or(1) - 1)
            }
            "Right" => self.open_tab((self.tab + 1) % TABS.len()),
            "Left" => self.open_tab((self.tab + TABS.len() - 1) % TABS.len()),
            "Tab" | "BackTab" if self.tab == ACTIVITY => {
                self.activity = (self.activity + 1) % 3;
                self.selected = 0;
            }
            // Where a coin is chosen: the coin before, the coin after, or
            // the one pointed at.
            "Up" | "k" if matches!(self.tab, DEPOSIT | WITHDRAW) => self.choose(-1),
            "Down" | "j" if matches!(self.tab, DEPOSIT | WITHDRAW) => self.choose(1),
            pointed if pointed.starts_with("coin:") => {
                if let Ok(token) = pointed[5..].parse::<u32>() {
                    self.coin = Some(token);
                }
            }
            "Up" | "k" => self.selected = self.selected.saturating_sub(1),
            "Down" | "j" => {
                let rows = self.list_len().unwrap_or(0);
                self.selected = (self.selected + 1).min(rows.saturating_sub(1));
            }
            pointed if pointed.starts_with("row:") => {
                if let Ok(at) = pointed[4..].parse::<usize>() {
                    let again = self.selected == at;
                    let rows = self.list_len().unwrap_or(0);
                    self.selected = at.min(rows.saturating_sub(1));
                    // Pointing at the chosen batch again opens it.
                    if again {
                        self.open_batch();
                    }
                }
            }
            // What the vault keeps, chosen: the call that sends it on, for
            // the coin and the address of that very row.
            "Enter" | "c" if self.tab == ACTIVITY && self.activity % 3 == 2 => {
                if let Some(kept) = self.kept().get(self.selected) {
                    return vec![Ask::ClaimCall {
                        token: kept.coin.token as u32,
                        recipient: hex(&kept.address),
                    }];
                }
            }
            "Enter" => self.open_batch(),
            "c" if self.tab == ACTIVITY => {
                if self.activity % 3 != 0 {
                    self.say(Err("choose a withdrawal (Tab shows them)".to_string()));
                    return vec![];
                }
                match self.withdrawals().get(self.selected) {
                    Some(w) if w.can_cancel => {
                        let request = w.id;
                        self.say(Ok("Cancelling…".to_string()));
                        return vec![Ask::Cancel { request }];
                    }
                    Some(_) => self.say(Err(
                        "only a queued withdrawal of your own can be cancelled".to_string(),
                    )),
                    None => self.say(Err("there is no withdrawal to cancel".to_string())),
                }
            }
            // (Each is of the coin chosen: offered where the bridge has one.)
            "d" if self.tab == DEPOSIT && self.chosen().is_some() => {
                self.input = Some((Prompt::DepositAmount, String::new()))
            }
            "b" if self.tab == DEPOSIT => self.input = Some((Prompt::BringContract, String::new())),
            // A DEPOSIT THE PERSON BRINGS OVER THEMSELVES: named by its
            // hash, read when asked, and published by its own key.
            "h" if self.tab == DEPOSIT => self.input = Some((Prompt::DepositHash, String::new())),
            "n" if self.tab == DEPOSIT => self.input = Some((Prompt::OwnNode, String::new())),
            "e" if self.tab == DEPOSIT => self.input = Some((Prompt::OwnBeacon, String::new())),
            "r" if self.tab == DEPOSIT => {
                self.say(Ok("Reading Ethereum…".to_string()));
                return vec![Ask::DepositRead];
            }
            // ONE DEPOSIT IT CAN BE FOR: that one, and it is said which.
            // SEVERAL: which is asked for (by the first digits of its
            // hash), drawn or not.
            "o" if self.tab == DEPOSIT => {
                let mut ready = self.ready();
                match ready.len() {
                    0 => self.say(Err(
                        "no deposit's proof is ready: r reads, and each deposit says when to come back"
                            .to_string(),
                    )),
                    1 => return self.bring(ready.remove(0)),
                    _ => self.input = Some((Prompt::WhichBring, String::new())),
                }
            }
            "x" if self.tab == DEPOSIT => {
                let mut free = self.free();
                match free.len() {
                    0 => self.say(Err(
                        "there is no deposit to take off the list now".to_string()
                    )),
                    1 => {
                        return vec![Ask::DepositForget {
                            hash: free.remove(0),
                        }]
                    }
                    _ => self.input = Some((Prompt::WhichForget, String::new())),
                }
            }
            "w" if self.tab == WITHDRAW && self.chosen().is_some() => {
                self.input = Some((Prompt::WithdrawAddress, String::new()))
            }
            "c" if self.tab == RELAY && self.chosen().is_some() => {
                self.input = Some((Prompt::ClaimRecipient, String::new()))
            }
            "p" if self.tab == RELAY => self.input = Some((Prompt::ProofFile, String::new())),
            "m" if self.tab == RELAY => {
                self.say(Ok("Making a batch…".to_string()));
                return vec![Ask::MakeBatch];
            }
            _ => {}
        }
        vec![]
    }

    fn open_batch(&mut self) {
        if self.tab == EXPLORER {
            if let Some(batch) = self.batches.get(self.selected) {
                self.detail = Some(batch.nonce);
            }
        }
    }

    /// What was typed for `prompt` was entered.
    fn typed(&mut self, prompt: Prompt, text: String) -> Vec<Ask> {
        // The coin it is of: its token, its places (an amount typed is
        // read with them), and whether it has a contract.
        let coin = self
            .chosen()
            .map(|coin| (coin.token as u32, coin.places(), !coin.contract.is_empty()));
        match (prompt, coin) {
            (Prompt::BringContract, _) => return vec![Ask::RegisterCall { contract: text }],
            // (As typed: the plugin reads it, and refuses in its words
            // what is no hash, and what is no address of a node.)
            (Prompt::DepositHash, _) => {
                self.say(Ok("Reading Ethereum…".to_string()));
                return vec![Ask::DepositAdd { hash: text }];
            }
            (Prompt::WhichBring, _) => {
                let ready = self.ready();
                if let Some(hash) = self.which(&text, ready) {
                    return self.bring(hash);
                }
            }
            (Prompt::WhichForget, _) => {
                let free = self.free();
                if let Some(hash) = self.which(&text, free) {
                    return vec![Ask::DepositForget { hash }];
                }
            }
            (Prompt::OwnNode, _) => {
                return vec![Ask::ServersOwn {
                    address: text.trim().to_string(),
                }]
            }
            (Prompt::OwnBeacon, _) => {
                return vec![Ask::BeaconsOwn {
                    address: text.trim().to_string(),
                }]
            }
            (Prompt::ProofFile, _) => {
                self.say(Ok("Publishing the proof…".to_string()));
                return vec![Ask::Prove {
                    path: text.trim().to_string(),
                }];
            }
            // (No coin: the bridge says none any more. Nothing is asked.)
            (_, None) => {}
            (Prompt::DepositAmount, Some((token, places, approve))) => {
                match coin_units(&text, places) {
                    Ok(amount) => {
                        return vec![Ask::DepositCall {
                            token,
                            amount,
                            approve,
                        }]
                    }
                    Err(why) => self.say(Err(why)),
                }
            }
            (Prompt::ClaimRecipient, Some((token, _, _))) => {
                return vec![Ask::ClaimCall {
                    token,
                    recipient: text,
                }]
            }
            (Prompt::WithdrawAddress, _) => {
                // Then how much.
                self.to = text;
                self.input = Some((Prompt::WithdrawAmount, String::new()));
            }
            (Prompt::WithdrawAmount, Some((token, places, _))) => match coin_units(&text, places) {
                Ok(amount) => {
                    self.say(Ok("Asking for the withdrawal…".to_string()));
                    return vec![Ask::Withdraw {
                        token,
                        address: self.to.clone(),
                        amount,
                    }];
                }
                Err(why) => self.say(Err(why)),
            },
        }
        vec![]
    }

    /// What became of something asked: said on the screen. What it
    /// changed is not put anywhere here: the live queries say it.
    pub fn heard(&mut self, ask: Ask, result: Result<Heard, Refusal>) {
        let said = match (ask, result) {
            (_, Ok(Heard::Calls(calls))) => {
                self.calls = calls;
                Ok(String::new())
            }
            (Ask::Withdraw { .. }, Ok(Heard::Sent(id))) => {
                Ok(format!("The withdrawal is asked for{}", transaction(&id)))
            }
            (Ask::Cancel { .. }, Ok(Heard::Sent(id))) => {
                Ok(format!("The withdrawal is cancelled{}", transaction(&id)))
            }
            (Ask::MakeBatch, Ok(Heard::Sent(id))) => {
                Ok(format!("The batch is made{}", transaction(&id)))
            }
            (Ask::Gather { .. }, Ok(Heard::Sent(id))) => {
                Ok(format!("The signature is gathered{}", transaction(&id)))
            }
            (_, Ok(Heard::Proved(ids))) => {
                let last = ids.last().map(String::as_str).unwrap_or_default();
                Ok(match ids.len() {
                    1 => format!("The proof is published{}", transaction(last)),
                    count => format!(
                        "The proof is published in {count} transactions; the last{}",
                        transaction(last).replacen("  ·  ", ": ", 1)
                    ),
                })
            }
            (_, Ok(Heard::Sent(id))) => Ok(format!("Done{}", transaction(&id))),
            // (What a read found, each deposit's own line says.)
            (Ask::DepositAdd { .. } | Ask::DepositRead, Ok(Heard::Done)) => Ok(String::new()),
            (Ask::DepositForget { hash }, Ok(Heard::Done)) => {
                Ok(format!("0x{} is taken off the list.", short(&hash, 8)))
            }
            (Ask::ServersOwn { .. }, Ok(Heard::Done)) => {
                Ok("Your Ethereum node is set.".to_string())
            }
            (Ask::BeaconsOwn { .. }, Ok(Heard::Done)) => Ok("Your beacon node is set.".to_string()),
            (_, Ok(Heard::Done)) => Ok("Done.".to_string()),
            (_, Err(refusal)) => Err(match refusal.kind.as_str() {
                kind::OUT_OF_FUEL => format!("Out of fuel: {}", refusal.text),
                kind::DECLINED => "Not done: you did not approve it.".to_string(),
                kind::NOT_SIGNED_IN => format!("{} (F1, then Sign in)", refusal.text),
                _ => refusal.text,
            }),
        };
        self.say(said);
    }
}

// ---------------------------------------------------------------- drawing

/// Where each tab's title is on the first line: its column, its width,
/// and the key it stands for (the digit that opens it).
pub fn tab_regions() -> Vec<(u16, u16, String)> {
    let mut at = 0u16;
    TABS.iter()
        .enumerate()
        .map(|(n, title)| {
            let width = (title.chars().count() + 4) as u16;
            let region = (at, width, (n + 1).to_string());
            at += width + 1;
            region
        })
        .collect()
}

/// A sentence on lines of at most `width` characters, broken at spaces
/// (a word longer than a line is cut). At least one line, and at most six.
pub fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines = broken(text, width);
    lines.truncate(6);
    lines
}

/// The same, on as many lines as the text needs: all of it is there.
pub fn broken(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let mut word: Vec<char> = word.chars().collect();
        loop {
            let last = lines.last_mut().unwrap();
            let used = last.chars().count();
            let room = width.saturating_sub(used + usize::from(used > 0));
            if word.len() <= room {
                if used > 0 {
                    last.push(' ');
                }
                last.extend(word.iter());
                break;
            }
            if used == 0 {
                last.extend(word.drain(..width.max(1)));
            }
            lines.push(String::new());
        }
    }
    lines
}

/// A line of a call (`head`, then `text`) that may be longer than the
/// terminal is wide: ALL OF IT, on as many lines as it needs, each after
/// the first starting under the first's text. A call cut at the terminal's
/// edge could not be sent.
fn folded(kind: Kind, head: &str, text: &str, width: usize, out: &mut Vec<Row>) {
    let indent = head.chars().count();
    let room = width.saturating_sub(indent).max(20);
    for (n, line) in broken(text, room).into_iter().enumerate() {
        out.push(row(
            kind,
            match n {
                0 => format!("{head}{line}"),
                _ => format!("{:indent$}{line}", ""),
            },
        ));
    }
}

/// A deposit's state as the person brings it over, in a few words.
fn own_state(d: &moves::DataMovesDeposits) -> String {
    if d.bringing {
        return "bringing it over…".to_string();
    }
    match d.state as u8 {
        move_state::SENT => "sent".to_string(),
        move_state::IN_BLOCK => format!("in block {}", d.block),
        move_state::FINAL => "final on Ethereum".to_string(),
        move_state::READY => "proof ready".to_string(),
        move_state::CREDITED => "credited".to_string(),
        move_state::NOTHING => "nothing to bring over".to_string(),
        // (A state a newer plugin may say: its own sentence is under it.)
        _ => "see below".to_string(),
    }
}

/// An account, by its name with `@`: whole. THE ONE PLACE this view
/// draws the name of an account a deposit is for.
fn at(name: &str) -> String {
    format!("@{name}")
}

/// THE DEPOSITS THE PERSON BRINGS OVER THEMSELVES, on the Deposit screen:
/// each by its transaction's hash, with how far it has come and the
/// plugin's own sentence of it (when to come back, what the key sends,
/// why there is nothing to bring over); the keys; and the two nodes a
/// proof is asked of. Nothing here reads: `r` asks the plugin to, and a
/// deposit named by its hash is read as it is named.
///
/// `room`: the lines the deposits may take. The newest is always drawn
/// whole; where the rest do not fit, a line says how many are not drawn
/// (`o` and `x` ask which deposit where it can be more than one: by the
/// first digits of its hash, drawn or not).
fn own_rows(m: &Model, room: usize, out: &mut Vec<Row>) {
    let cols = usize::from(if m.cols == 0 { 100 } else { m.cols });
    out.push(row(
        Kind::Head,
        "A deposit you bring over yourself, once Ethereum has made it final",
    ));
    // (Where the list is kept is the plugin's to say.)
    if let Some(kept) = m.moves.as_ref().map(|moves| moves.kept.as_str()) {
        if !kept.is_empty() {
            folded(Kind::Dim, "  ", kept, cols.saturating_sub(2), out);
        }
    }
    if !m.moves_failed.is_empty() {
        folded(
            Kind::Bad,
            "  ",
            &m.moves_failed,
            cols.saturating_sub(2),
            out,
        );
    }
    if let Some(moves) = &m.moves {
        let mut used = 0;
        for (n, d) in moves.deposits.iter().enumerate() {
            let what = match m.coins.iter().find(|coin| coin.token == d.token) {
                Some(coin) => amount(d.units, coin),
                None if d.token == 0 => String::new(),
                None => format!("{} of token {}", d.units, d.token),
            };
            let whose = match d.account.is_empty() {
                true => String::new(),
                false => format!("   for {}", at(&d.account)),
            };
            let mut lines = vec![row(
                Kind::Plain,
                format!(
                    "  0x{}   {}   {what}{whose}",
                    short(&d.hash, 8),
                    own_state(d)
                ),
            )];
            if !d.said.is_empty() {
                folded(
                    Kind::Dim,
                    "      ",
                    &d.said,
                    cols.saturating_sub(2),
                    &mut lines,
                );
            }
            // (A line is kept for saying how many are not drawn.)
            let last = n + 1 == moves.deposits.len();
            if n > 0 && used + lines.len() + usize::from(!last) > room {
                out.push(row(
                    Kind::Dim,
                    format!(
                        "  … and {} more, not drawn: a taller window shows them",
                        moves.deposits.len() - n
                    ),
                ));
                break;
            }
            used += lines.len();
            out.append(&mut lines);
        }
        if moves.reading {
            out.push(row(Kind::Dim, "  reading…"));
        }
        if !moves.said.is_empty() {
            folded(Kind::Bad, "  ", &moves.said, cols.saturating_sub(2), out);
        }
    }
    out.push(key(
        Kind::Bold,
        "  h   A deposit by its Ethereum transaction's hash: it is read, and listed here",
        "h",
    ));
    out.push(key(Kind::Bold, "  r   Read Ethereum again", "r"));
    out.push(key(
        Kind::Bold,
        "  o   Bring it over: publish the proof that is ready",
        "o",
    ));
    if !m.free().is_empty() {
        out.push(key(Kind::Bold, "  x   Take a deposit off the list", "x"));
    }
    // (Each of the two nodes is a line that can be pointed at: its key
    // asks for another address.)
    let node = |head: &str, own: &str, code: &str, out: &mut Vec<Row>| {
        let at = out.len();
        let named = if own.is_empty() { "none" } else { own };
        folded(Kind::Plain, head, named, cols.saturating_sub(2), out);
        if let Some(first) = out.get_mut(at) {
            first.hit = Some(code.to_string());
        }
    };
    node("  n   Your Ethereum node: ", &m.own_node, "n", out);
    node("  e   Your beacon node:   ", &m.own_beacon, "e", out);
    out.push(row(Kind::Plain, ""));
}

fn deposit_row(d: &mine::DataMineDeposits) -> String {
    format!(
        "#{:<6} {:>24}  credited {:>18}  proof published by {}",
        d.id,
        amount(d.amount, &d.coin),
        figure(d.credited, &d.coin),
        d.publisher
    )
}

/// What the vault keeps of a coin for an address: the coin's own amount,
/// and the address whole (the call that sends it on names both).
fn kept_row(k: &mine::DataMineKept) -> String {
    format!(
        "{:>24}  kept for 0x{}",
        amount(k.amount, &k.coin),
        hex(&k.address)
    )
}

fn withdrawal_row(w: &mine::DataMineWithdrawals) -> String {
    let batch = match w.batch {
        Some(batch) => format!("  batch {batch}"),
        None => String::new(),
    };
    // (One asked for here that the chain has not said has no number yet.)
    let id = match w.id {
        0 => "new".to_string(),
        id => id.to_string(),
    };
    format!(
        "#{:<6} {:>24}  {:<22} to {}{batch}",
        id,
        amount(w.amount, &w.coin),
        status_words(w.status as u64, w.pending),
        short(&w.address, 8)
    )
}

fn batch_row(b: &public::DataBatches) -> String {
    let marks: String = (0..3)
        .map(|i| match gathered(b.gathered as u64, i) {
            true => '●',
            false => '○',
        })
        .collect();
    format!(
        "batch {:<5} {:>24}  {} payment(s)  {}  {}",
        b.nonce,
        sums(b),
        b.count,
        marks,
        stage(
            b.status as u8 == batch_status::SETTLED,
            b.ready,
            b.gathered as u64,
            None
        )
    )
}

/// The line under the tabs: whether what is shown follows the chain.
fn status(m: &Model) -> Row {
    if !m.answered {
        return row(Kind::Dim, "  reading the bridge…");
    }
    if !m.public_failed.is_empty() {
        return row(Kind::Bad, format!("  {}", m.public_failed));
    }
    let mut text = match m.followed {
        true => format!("  live  ·  block {}", m.block),
        false if m.user.is_empty() => format!(
            "  as of block {}  ·  not followed: nobody is signed in (opened again, it is read again)",
            m.block
        ),
        false => format!("  as of block {}  ·  not followed", m.block),
    };
    if m.pending {
        text.push_str("  ·  sending…");
    }
    row(Kind::Dim, text)
}

/// The calls in front, in the order they are to be sent: each with the
/// plugin's words for it, and everything of it whole.
fn call_rows(calls: &[EthCall], width: usize, out: &mut Vec<Row>) {
    for (n, call) in calls.iter().enumerate() {
        // The plugin's words for the call, whole.
        let words = match calls.len() {
            1 => call.text.clone(),
            count => format!("Step {} of {count}: {}", n + 1, call.text),
        };
        folded(Kind::Head, "", &words, width, out);
        out.push(row(Kind::Plain, ""));
        if n == 0 {
            out.push(row(
                Kind::Plain,
                match calls.len() {
                    1 => "  Nothing was sent. Send this with your own Ethereum wallet:",
                    _ => "  Nothing was sent. Send these with your own Ethereum wallet, in this order:",
                },
            ));
            out.push(row(Kind::Plain, ""));
        }
        out.push(row(Kind::Plain, format!("  chain   {}", call.chain_id)));
        out.push(row(Kind::Plain, format!("  to      0x{}", call.to)));
        let value = call.value_wei != "0";
        if value {
            out.push(row(
                Kind::Plain,
                format!("  value   {} wei", call.value_wei),
            ));
        }
        folded(
            Kind::Plain,
            "  data    ",
            &format!("0x{}", hex(&call.data)),
            width,
            out,
        );
        out.push(row(Kind::Plain, ""));
        // A ready command line for a wallet at a prompt (Foundry's `cast`).
        let value = match value {
            true => format!(" --value {}", call.value_wei),
            false => String::new(),
        };
        folded(
            Kind::Bold,
            "  ",
            &format!(
                "cast send 0x{} 0x{}{value} --rpc-url $ETH_RPC_URL --interactive",
                call.to,
                hex(&call.data)
            ),
            width,
            out,
        );
        out.push(row(Kind::Plain, ""));
    }
    out.push(row(
        Kind::Dim,
        "  It counts here only when its proof is published on this chain (a relayer does that).",
    ));
}

/// THE BRIDGE'S COINS, one line a coin: what it is called here and, where
/// `figures` gives any, its figures in their columns; under a coin with no
/// name, what it is ([`stranger`]). `pick`: a line can be pointed at, and
/// the chosen coin is marked. At most `room` lines of coins, the chosen
/// one among them; what is left out is said.
fn coin_rows(
    m: &Model,
    pick: bool,
    room: usize,
    figures: impl Fn(&public::DataCoins) -> String,
    out: &mut Vec<Row>,
) {
    let chosen = m.chosen().map(|coin| coin.token);
    let at = m.coins.iter().position(|coin| Some(coin.token) == chosen);
    // (Each coin is a line; one with no name is two.)
    let lines = |coin: &public::DataCoins| 1 + usize::from(stranger(coin).is_some());
    let room = room.max(2);
    let mut first = 0;
    if let (true, Some(at)) = (pick, at) {
        // The window is moved down until the chosen coin is in it.
        while first < at && m.coins[first..=at].iter().map(lines).sum::<usize>() > room {
            first += 1;
        }
    }
    let mut used = 0;
    let mut shown = 0;
    for coin in &m.coins[first..] {
        if used + lines(coin) > room {
            break;
        }
        used += lines(coin);
        shown += 1;
        let mark = match (pick, Some(coin.token) == chosen) {
            (true, true) => "  > ",
            _ => "    ",
        };
        let text = format!("{mark}{:<14}{}", coin.label, figures(coin));
        out.push(match pick {
            true => key(
                if Some(coin.token) == chosen {
                    Kind::Chosen
                } else {
                    Kind::Plain
                },
                text,
                &format!("coin:{}", coin.token),
            ),
            false => row(Kind::Plain, text),
        });
        if let Some(what) = stranger(coin) {
            out.push(row(Kind::Dim, format!("        {what}")));
        }
    }
    if shown < m.coins.len() {
        out.push(row(
            Kind::Dim,
            match pick {
                true => format!(
                    "    {} coins in all  ·  showing {} to {}  (↑↓ another)",
                    m.coins.len(),
                    first + 1,
                    first + shown
                ),
                false => format!(
                    "    {} coins in all  ·  the first {shown} shown: Deposit (2) lists every one",
                    m.coins.len()
                ),
            },
        ));
    }
}

fn detail_rows(m: &Model, nonce: u64, out: &mut Vec<Row>) {
    let batch = m.detail_row();
    let total = batch.map_or(String::new(), |b| format!("  ·  {}", sums(b)));
    out.push(row(Kind::Head, format!("Batch {nonce}{total}")));
    let detail = m.detail_said.as_ref();
    let (settled, ready, mask) = batch.map_or((false, false, 0), |b| {
        (
            b.status as u8 == batch_status::SETTLED,
            b.ready,
            b.gathered as u64,
        )
    });
    if let Some(b) = batch {
        out.push(row(
            Kind::Plain,
            format!(
                "  {}",
                stage(
                    settled,
                    b.ready,
                    mask,
                    detail.map(|d| d.published.as_slice())
                )
            ),
        ));
    }
    out.push(row(Kind::Plain, ""));
    match detail {
        None if !m.detail_failed.is_empty() => {
            out.push(row(Kind::Bad, format!("  {}", m.detail_failed)))
        }
        None if m.detail_answered => out.push(row(Kind::Plain, "  There is no such batch.")),
        None => out.push(row(Kind::Dim, "  reading the batch…")),
        Some(d) => {
            let signers = m.bridge.as_ref().map_or(&[][..], |b| &b.signers);
            for (i, signer) in signers.iter().enumerate().take(3) {
                let state = match (
                    gathered(mask, i),
                    d.published.get(i).copied().unwrap_or(false),
                ) {
                    (true, _) => "gathered",
                    (false, true) => "published: ready to gather",
                    _ => "waiting for the provider",
                };
                out.push(row(
                    Kind::Plain,
                    format!(
                        "  Signer {}  {:<12} {}  {state}",
                        i + 1,
                        signer.provider,
                        short(&signer.address, 8)
                    ),
                ));
            }
            out.push(row(Kind::Plain, ""));
            for p in &d.payments {
                // As Ethereum will see it: whose a payment is, is not said.
                out.push(row(
                    Kind::Plain,
                    format!("  {:>24}  to 0x{}", amount(p.amount, &p.coin), p.address),
                ));
            }
            out.push(row(Kind::Plain, ""));
            out.push(row(Kind::Dim, format!("  digest {}", d.digest)));
            out.push(row(
                Kind::Dim,
                "  (Which signatures are published is as of when this was opened.)",
            ));
            out.push(row(Kind::Plain, ""));
            if batch.is_some() && !settled {
                match ready {
                    false => out.push(key(Kind::Bold, "  g   Gather a published signature", "g")),
                    true => out.push(key(
                        Kind::Bold,
                        "  x   Show the call that executes it on Ethereum",
                        "x",
                    )),
                }
            }
        }
    }
    out.push(key(Kind::Dim, "  Esc Back", "Esc"));
}

/// The lines of the screen in front, and where the cursor is while
/// something is typed.
pub fn lines(m: &Model) -> (Vec<Row>, Option<(u16, u16)>) {
    let mut out: Vec<Row> = Vec::new();
    let mut cursor = None;
    let plain = |text: &str| row(Kind::Plain, text);

    // The tabs (their regions: `tab_regions`).
    let mut parts = Vec::new();
    for (n, title) in TABS.iter().enumerate() {
        let kind = if n == m.tab { Kind::Tab } else { Kind::Dim };
        parts.push((kind, format!(" {} {title} ", n + 1)));
        parts.push((Kind::Plain, " ".to_string()));
    }
    out.push(Row { parts, hit: None });
    out.push(status(m));
    out.push(plain(""));

    let bridge = m.bridge.as_ref();
    let fee = bridge.map_or(0.0, |b| b.fee_bps as f64 / 100.0);
    let typing = |out: &mut Vec<Row>, label: &str, typed: &str| {
        out.push(row(Kind::Plain, format!("{label}{typed}")));
        Some((
            (label.chars().count() + typed.chars().count()) as u16,
            (out.len() - 1) as u16,
        ))
    };

    if !m.calls.is_empty() {
        // (A terminal that has not said its size is taken as 100 wide.)
        let cols = if m.cols == 0 { 100 } else { m.cols };
        call_rows(&m.calls, usize::from(cols).saturating_sub(2), &mut out);
        return (out, cursor);
    }
    // How many lines of the screen its coins may take: what the terminal
    // has beyond the lines every screen has.
    let rows = usize::from(if m.rows == 0 { 24 } else { m.rows });
    if let Some(nonce) = m.detail {
        detail_rows(m, nonce, &mut out);
    } else {
        match m.tab {
            BRIDGE => {
                out.push(row(Kind::Head, "ETH Bridge"));
                match bridge {
                    None if !m.answered => out.push(row(Kind::Dim, "  …")),
                    None if !m.public_failed.is_empty() => {}
                    None => out.push(plain("  The bridge is not set up on this network.")),
                    Some(b) => {
                        let relay_paused = m.relay.as_ref().is_some_and(|r| r.paused);
                        if b.paused || relay_paused {
                            let why = m.relay.as_ref().map_or("", |r| r.reason.as_str());
                            out.push(row(Kind::Bad, format!("  PAUSED  {why}")));
                        }
                        let who = match m.user.is_empty() {
                            true => "nobody (reads only)",
                            false => &m.user,
                        };
                        out.push(row(Kind::Plain, format!("  Signed in as      {who}")));
                        out.push(row(
                            Kind::Plain,
                            format!("  Ethereum chain    {}", b.chain_id),
                        ));
                        out.push(row(
                            Kind::Plain,
                            format!("  Vault             0x{}", b.vault),
                        ));
                        out.push(row(
                            Kind::Plain,
                            format!("  In the vault      {}", eth(b.reserve)),
                        ));
                        out.push(row(
                            Kind::Plain,
                            format!(
                                "  Locked            {}   for withdrawals asked for",
                                eth(b.locked)
                            ),
                        ));
                        out.push(row(
                            Kind::Plain,
                            format!(
                                "  Token             #{}   (eight decimal places: one unit is 10 gwei)",
                                b.token
                            ),
                        ));
                        out.push(row(
                            Kind::Plain,
                            format!(
                                "  Deposit fee       {fee}%   ({}% of it to whoever publishes the proof first)",
                                b.publisher_bps as f64 / 100.0
                            ),
                        ));
                        // (Another fee the bridge has announced, and from
                        // when: a deposit is charged the fee of the moment
                        // it is proven.)
                        if b.next_fee_at > 0 {
                            out.push(row(
                                Kind::Plain,
                                format!(
                                    "  Announced fee     {}%   ({}% of it to whoever publishes the proof first)",
                                    b.next_fee_bps as f64 / 100.0,
                                    b.next_publisher_bps as f64 / 100.0
                                ),
                            ));
                            out.push(row(
                                Kind::Plain,
                                format!(
                                    "                    for deposits proven from {} on",
                                    utc(b.next_fee_at)
                                ),
                            ));
                        }
                        out.push(row(
                            Kind::Plain,
                            format!("  Withdrawal fee    {}", eth(b.withdrawal_fee)),
                        ));
                        out.push(row(
                            Kind::Plain,
                            format!(
                                "  Batches           at {} request(s), or after five minutes",
                                b.batch_size
                            ),
                        ));
                        out.push(row(
                            Kind::Plain,
                            match b.batch {
                                None => "  Outstanding       no batch".to_string(),
                                Some(batch) => format!("  Outstanding       batch {batch}"),
                            },
                        ));
                        out.push(match (&m.relay, m.relay_failed.is_empty()) {
                            (Some(relay), _) => {
                                row(Kind::Plain, format!("  Finalized slot    {}", relay.slot))
                            }
                            (None, false) => {
                                row(Kind::Bad, format!("  Finalized slot    {}", m.relay_failed))
                            }
                            (None, true) => row(Kind::Dim, "  Finalized slot    …"),
                        });
                        out.push(plain(""));
                        // EVERY COIN, each with its own places: what the
                        // bridge holds of it for the account, what is in
                        // the vault of it, and what of that is locked.
                        out.push(row(
                            Kind::Plain,
                            format!(
                                "  {:<16}{:>20}{:>20}{:>20}",
                                "Coins", "held for you", "in the vault", "locked"
                            ),
                        ));
                        coin_rows(
                            m,
                            false,
                            rows.saturating_sub(27).max(4),
                            |coin| {
                                let held = match (m.held(coin.token as u32), m.user.is_empty()) {
                                    (Some(held), false) => held,
                                    (None, false) => "…".to_string(),
                                    (_, true) => String::new(),
                                };
                                format!(
                                    "{held:>20}{:>20}{:>20}",
                                    figure(coin.reserve, coin),
                                    figure(coin.locked, coin)
                                )
                            },
                            &mut out,
                        );
                        out.push(plain(""));
                        out.push(plain("  Custody: two of three signers"));
                        for signer in &b.signers {
                            out.push(row(
                                Kind::Plain,
                                format!(
                                    "    {}  {:<12} 0x{}",
                                    signer.index as u64 + 1,
                                    signer.provider,
                                    signer.address
                                ),
                            ));
                        }
                    }
                }
                // The account's own Ethereum wallet: ONE LINE, the
                // plugin's words for the vault that holds its keys.
                if !m.wallet_said.is_empty() {
                    out.push(plain(""));
                    out.push(row(Kind::Dim, format!("  {}", m.wallet_said)));
                }
            }
            DEPOSIT => {
                out.push(row(
                    Kind::Head,
                    "Deposit ETH, or another coin of the bridge",
                ));
                out.push(plain("  What is sent to the vault FOR YOUR ACCOUNT is credited here once Ethereum finalized it"));
                out.push(plain("  and its proof is published on this chain. A plain send to the vault is refused."));
                out.push(plain("  The credit is HELD FOR YOU BY THE BRIDGE: your wallet shows it there, to take into"));
                out.push(plain("  your balance or to withdraw from."));
                out.push(row(
                    Kind::Plain,
                    format!("  Fee {fee}%. An amount has at most its coin's own decimal places."),
                ));
                out.push(plain(""));
                // (The deposits the person brings over themselves are
                // drawn below the coins, and are made first: the coins get
                // the lines they leave, and they the lines the coins'
                // least leaves them.)
                let mut own = Vec::new();
                own_rows(m, rows.saturating_sub(19 + 2 + 8), &mut own);
                coin_rows(
                    m,
                    true,
                    rows.saturating_sub(19 + own.len()),
                    |coin| format!("{:>20}", m.held(coin.token as u32).unwrap_or_default()),
                    &mut out,
                );
                out.push(plain(""));
                match (&m.input, m.chosen()) {
                    (Some((Prompt::DepositAmount, typed)), Some(coin)) => {
                        cursor = typing(&mut out, &format!("  Amount of {}   ", coin.label), typed);
                    }
                    (Some((Prompt::BringContract, typed)), _) => {
                        cursor = typing(&mut out, "  Contract (0x…)   ", typed);
                    }
                    (Some((Prompt::DepositHash, typed)), _) => {
                        cursor =
                            typing(&mut out, "  The deposit's transaction hash (0x…)   ", typed);
                    }
                    (Some((Prompt::WhichBring, typed)), _) => {
                        cursor = typing(
                            &mut out,
                            "  Bring which over? The first digits of its hash (0x…)   ",
                            typed,
                        );
                    }
                    (Some((Prompt::WhichForget, typed)), _) => {
                        cursor = typing(
                            &mut out,
                            "  Take which off the list? The first digits of its hash (0x…)   ",
                            typed,
                        );
                    }
                    (Some((Prompt::OwnNode, typed)), _) => {
                        cursor = typing(
                            &mut out,
                            "  Your Ethereum node (https://…, empty for none)   ",
                            typed,
                        );
                    }
                    (Some((Prompt::OwnBeacon, typed)), _) => {
                        cursor = typing(
                            &mut out,
                            "  Your beacon node (https://…, empty for none)   ",
                            typed,
                        );
                    }
                    (_, coin) => {
                        if let Some(coin) = coin {
                            out.push(key(
                                Kind::Bold,
                                format!(
                                    "  d   Deposit {}: say how much, and this shows what to send from your Ethereum wallet",
                                    coin.label
                                ),
                                "d",
                            ));
                        }
                        out.push(key(
                            Kind::Bold,
                            "  b   Bring another coin over: its contract's address, and this shows the call that registers it",
                            "b",
                        ));
                    }
                }
                out.push(plain(""));
                out.append(&mut own);
                out.push(row(
                    Kind::Dim,
                    "  This client holds no Ethereum key and sends nothing to Ethereum.",
                ));
            }
            WITHDRAW => {
                out.push(row(
                    Kind::Head,
                    "Withdraw ETH, or another coin of the bridge",
                ));
                out.push(row(
                    Kind::Plain,
                    format!(
                        "  A withdrawal locks the amount and, of ETH, a fee of {}; two of three signers",
                        eth(bridge.map_or(0, |b| b.withdrawal_fee))
                    ),
                ));
                out.push(plain(
                    "  approve a batch, and the coin is then paid to the recipient on Ethereum.",
                ));
                out.push(plain(""));
                out.push(match (&m.mine, m.user.is_empty()) {
                    (_, true) => plain("  Sign in to withdraw."),
                    (Some(_), _) => plain("  The bridge holds for you"),
                    (None, _) if !m.mine_failed.is_empty() => row(
                        Kind::Bad,
                        format!("  The bridge holds for you   {}", m.mine_failed),
                    ),
                    (None, _) => plain("  The bridge holds for you   …"),
                });
                coin_rows(
                    m,
                    true,
                    rows.saturating_sub(20),
                    |coin| format!("{:>20}", m.held(coin.token as u32).unwrap_or_default()),
                    &mut out,
                );
                out.push(plain("  A withdrawal is taken from that. What is missing is put in from your balance by the"));
                out.push(plain("  wallet, in the same transaction: you are then shown both steps before it is signed."));
                out.push(plain(""));
                match (&m.input, m.chosen()) {
                    (Some((Prompt::WithdrawAddress, typed)), _) => {
                        cursor = typing(&mut out, "  To (0x…)        ", typed);
                    }
                    (Some((Prompt::WithdrawAmount, typed)), Some(coin)) => {
                        out.push(row(Kind::Plain, format!("  To (0x…)        {}", m.to)));
                        cursor = typing(&mut out, &format!("  Amount of {}   ", coin.label), typed);
                    }
                    (_, Some(coin)) => out.push(key(
                        Kind::Bold,
                        format!(
                            "  w   Withdraw {}: an Ethereum address, then an amount",
                            coin.label
                        ),
                        "w",
                    )),
                    (_, None) => {}
                }
                out.push(plain(""));
                out.push(row(
                    Kind::Dim,
                    "  A queued withdrawal of yours is cancelled on Activity (4).",
                ));
            }
            ACTIVITY | EXPLORER => {
                let texts: Vec<String> = match (m.tab, m.activity % 3) {
                    (ACTIVITY, 0) => m.withdrawals().iter().map(withdrawal_row).collect(),
                    (ACTIVITY, 1) => m.deposits().iter().map(deposit_row).collect(),
                    (ACTIVITY, _) => m.kept().iter().map(kept_row).collect(),
                    _ => m.batches.iter().map(batch_row).collect(),
                };
                out.push(row(
                    Kind::Head,
                    match (m.tab, m.activity % 3) {
                        (ACTIVITY, 0) => "Your withdrawals",
                        (ACTIVITY, 1) => "Your deposits",
                        (ACTIVITY, _) => "Kept by the vault for you",
                        _ => "All batches",
                    },
                ));
                let failed = match m.tab {
                    ACTIVITY => &m.mine_failed,
                    _ => &m.public_failed,
                };
                if m.tab == ACTIVITY && m.user.is_empty() {
                    out.push(row(Kind::Dim, "  Sign in to see what is yours."));
                } else if texts.is_empty() && !failed.is_empty() {
                    out.push(row(Kind::Bad, format!("  {failed}")));
                } else if texts.is_empty() {
                    out.push(row(Kind::Dim, "  none"));
                }
                // The rows the screen has room for, the chosen one among them.
                let room = m.room();
                let first = m.selected.saturating_sub(room - 1);
                for (n, text) in texts.iter().enumerate().skip(first).take(room) {
                    let kind = if n == m.selected {
                        Kind::Chosen
                    } else {
                        Kind::Plain
                    };
                    out.push(key(kind, format!("  {text}"), &format!("row:{n}")));
                }
                out.push(plain(""));
                let mut foot = format!("  {} in all, the newest first", texts.len());
                if texts.len() > room {
                    foot.push_str(&format!(
                        "  ·  showing {} to {}",
                        first + 1,
                        (first + room).min(texts.len())
                    ));
                }
                out.push(row(Kind::Dim, foot));
                if m.tab == EXPLORER {
                    out.push(row(
                        Kind::Dim,
                        "  ● a signature gathered  ○ not yet   (Enter: what a batch pays, and its signers)",
                    ));
                }
                if m.tab == ACTIVITY && m.activity % 3 == 2 {
                    out.push(row(Kind::Dim, "  A payment the vault could not deliver stays in it until somebody sends it on: Enter shows"));
                    out.push(row(Kind::Dim, "  that call. Listed as an Ethereum node last said to your wallet IN THIS CLIENT, which a"));
                    out.push(row(Kind::Dim, "  terminal's never asks: for any coin and address, Relay (6) shows the call all the same."));
                }
            }
            _ => {
                out.push(row(Kind::Head, "Keep the bridge moving"));
                out.push(plain("  Anybody can do these; none needs a custody key."));
                out.push(plain(""));
                out.push(key(
                    Kind::Bold,
                    "  m   Make a batch of the queued withdrawals (when one is due)",
                    "m",
                ));
                // (Of the coin chosen on Deposit or Withdraw: ETH, the
                // first, unless another was chosen there.)
                match (&m.input, m.chosen()) {
                    (Some((Prompt::ClaimRecipient, typed)), _) => {
                        cursor = typing(&mut out, "  Recipient (0x…)   ", typed);
                    }
                    (_, Some(coin)) => out.push(key(
                        Kind::Bold,
                        format!(
                            "  c   Collect what the vault keeps of {} for a recipient: shows the call   (the coin: 2 or 3)",
                            coin.label
                        ),
                        "c",
                    )),
                    (_, None) => {}
                }
                out.push(plain(""));
                out.push(row(
                    Kind::Dim,
                    "  Signatures are gathered and a batch is executed from its row on Explorer (5).",
                ));
                match &m.input {
                    Some((Prompt::ProofFile, typed)) => {
                        cursor = typing(&mut out, "  File with the proof   ", typed);
                    }
                    _ => out.push(key(
                        Kind::Bold,
                        "  p   Publish a proof (finality, a deposit, a completed batch): a file's path",
                        "p",
                    )),
                }
                out.push(plain(""));
                out.push(row(Kind::Dim, "  A proof is one step of a proof source, as JSON in a file: a fact, its witness, and"));
                out.push(row(Kind::Dim, "  for a receipt the Ethereum block (and the batch it completes). It goes to the chain"));
                out.push(row(Kind::Dim, "  with the bridge's action, checked by the relay's validator; a deposit's publisher earns its bounty."));
                out.push(plain(""));
                out.push(match (&m.relay, m.relay_failed.is_empty()) {
                    (Some(relay), _) => {
                        let newest = relay
                            .headers
                            .first()
                            .map_or(String::new(), |h| format!(", the newest of block {}", h.number));
                        let current = match relay.current {
                            true => "",
                            false => "  (as last read: not followed)",
                        };
                        row(
                            Kind::Plain,
                            format!(
                                "  The relay: Ethereum is final up to slot {}; {} of {} headers held{newest}{current}",
                                relay.slot, relay.kept, relay.capacity
                            ),
                        )
                    }
                    (None, false) => row(Kind::Bad, format!("  The relay: {}", m.relay_failed)),
                    (None, true) => row(Kind::Dim, "  The relay: …"),
                });
                if let Some(relay) = m.relay.as_ref().filter(|relay| relay.paused) {
                    out.push(row(
                        Kind::Bad,
                        format!("  The relay is stopped: {}", relay.reason),
                    ));
                }
            }
        }
    }
    out.push(plain(""));
    // The message, on as many lines as it needs (a chain's refusal of one
    // step of several says where it stopped and what was published).
    let cols = if m.cols == 0 { 100 } else { m.cols };
    let width = usize::from(cols).saturating_sub(4).max(20);
    for line in wrapped(&m.message, width) {
        out.push(row(
            if m.failed { Kind::Bad } else { Kind::Good },
            format!("  {line}"),
        ));
    }
    (out, cursor)
}
