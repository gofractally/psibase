//! What the view holds and what it draws, with no terminal and no host:
//! the answers of its live queries as they came, which screen is in
//! front, what is being typed, and what the keys mean. `lib.rs` opens the
//! queries, hands their answers in, and does what [`Model::press`] asks.
//!
//! The view works nothing out of the bridge's state and reads nothing: it
//! draws the last answer of each query. It decides nothing about when to
//! ask again: an answer comes when what its query selects changed.

use crate::queries::{batch, mine, public, relay, wallet};
use ethereum_client_api::{batch_status, eth, status, units, EthCall};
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
    ClaimRecipient,
    /// A withdrawal: first where to, then how much.
    WithdrawAddress,
    WithdrawAmount,
    /// A proof to publish: the path of a file that holds its steps.
    ProofFile,
}

impl Prompt {
    /// The most characters of what is typed for it.
    fn room(self) -> usize {
        match self {
            Prompt::ProofFile => 400,
            _ => 80,
        }
    }
}

/// What the view asks to have done: an intent of the plugin's, or leaving.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Leave,
    Withdraw {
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
    DepositCall {
        amount: u64,
    },
    BatchCall {
        nonce: u64,
    },
    ClaimCall {
        recipient: String,
    },
}

/// What became of something asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// Its transaction was applied: the transaction's id.
    Sent(String),
    /// Each step's transaction was applied: their ids.
    Proved(Vec<String>),
    /// The Ethereum call, to be shown.
    Call(EthCall),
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
    pub batches: Vec<public::DataBatches>,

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

    /// Which of the user's lists the Activity shows: 0 withdrawals, 1 deposits.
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

    pub call: Option<EthCall>,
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
                let data = data.map(|data| (data.bridge, data.batches));
                let (bridge, batches) = data.unwrap_or_default();
                self.bridge = bridge.flatten();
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

    /// How many rows the list in front has; none: the screen shows no list.
    pub fn list_len(&self) -> Option<usize> {
        match self.tab {
            ACTIVITY if self.activity % 2 == 0 => Some(self.withdrawals().len()),
            ACTIVITY => Some(self.deposits().len()),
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
        self.call = None;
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
        if self.call.is_some() {
            return "Esc close   (send it with your own Ethereum wallet)".to_string();
        }
        if self.detail.is_some() {
            return "g gather a published signature   x the call that executes it   Esc back"
                .to_string();
        }
        let tabs = "1-6 screens   Esc leave";
        match self.tab {
            DEPOSIT => format!("d deposit   {tabs}"),
            WITHDRAW => format!("w withdraw   {tabs}"),
            ACTIVITY => format!("Tab deposits/withdrawals   ↑↓ a row   c cancel   {tabs}"),
            EXPLORER => format!("↑↓ a row   Enter a batch   {tabs}"),
            RELAY => {
                format!("m make a batch   c collect allocated ETH   p publish a proof   {tabs}")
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
        // A call that is shown: Esc closes it.
        if self.call.is_some() {
            if matches!(code, "Esc" | "Enter" | "q") {
                self.call = None;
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
                self.activity = (self.activity + 1) % 2;
                self.selected = 0;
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
            "Enter" => self.open_batch(),
            "c" if self.tab == ACTIVITY => {
                if self.activity % 2 != 0 {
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
            "d" if self.tab == DEPOSIT => self.input = Some((Prompt::DepositAmount, String::new())),
            "w" if self.tab == WITHDRAW => {
                self.input = Some((Prompt::WithdrawAddress, String::new()))
            }
            "c" if self.tab == RELAY => self.input = Some((Prompt::ClaimRecipient, String::new())),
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
        match prompt {
            Prompt::DepositAmount => match units(&text) {
                Ok(amount) => return vec![Ask::DepositCall { amount }],
                Err(why) => self.say(Err(why)),
            },
            Prompt::ClaimRecipient => return vec![Ask::ClaimCall { recipient: text }],
            Prompt::WithdrawAddress => {
                // Then how much.
                self.to = text;
                self.input = Some((Prompt::WithdrawAmount, String::new()));
            }
            Prompt::WithdrawAmount => match units(&text) {
                Ok(amount) => {
                    self.say(Ok("Asking for the withdrawal…".to_string()));
                    return vec![Ask::Withdraw {
                        address: self.to.clone(),
                        amount,
                    }];
                }
                Err(why) => self.say(Err(why)),
            },
            Prompt::ProofFile => {
                self.say(Ok("Publishing the proof…".to_string()));
                return vec![Ask::Prove {
                    path: text.trim().to_string(),
                }];
            }
        }
        vec![]
    }

    /// What became of something asked: said on the screen. What it
    /// changed is not put anywhere here: the live queries say it.
    pub fn heard(&mut self, ask: Ask, result: Result<Heard, Refusal>) {
        let said = match (ask, result) {
            (_, Ok(Heard::Call(call))) => {
                self.call = Some(call);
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
                        "{count} proofs published; the last{}",
                        transaction(last).replacen("  ·  ", ": ", 1)
                    ),
                })
            }
            (_, Ok(Heard::Sent(id))) => Ok(format!("Done{}", transaction(&id))),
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
    lines.truncate(6);
    lines
}

fn deposit_row(d: &mine::DataMineDeposits) -> String {
    format!(
        "#{:<6} {:>20}  credited {:>20}  proof published by {}",
        d.id,
        eth(d.amount),
        eth(d.credited),
        d.publisher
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
        "#{:<6} {:>20}  {:<22} to {}{batch}",
        id,
        eth(w.amount),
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
        "batch {:<5} {:>20}  {} payment(s)  {}  {}",
        b.nonce,
        eth(b.total),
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

fn call_rows(call: &EthCall, out: &mut Vec<Row>) {
    out.push(row(Kind::Head, call.text.clone()));
    out.push(row(Kind::Plain, ""));
    out.push(row(
        Kind::Plain,
        "  Nothing was sent. Send this with your own Ethereum wallet:",
    ));
    out.push(row(Kind::Plain, ""));
    out.push(row(Kind::Plain, format!("  chain   {}", call.chain_id)));
    out.push(row(Kind::Plain, format!("  to      0x{}", call.to)));
    let value = call.value_wei != "0";
    if value {
        out.push(row(
            Kind::Plain,
            format!("  value   {} wei", call.value_wei),
        ));
    }
    out.push(row(Kind::Plain, format!("  data    0x{}", hex(&call.data))));
    out.push(row(Kind::Plain, ""));
    // A ready command line for a wallet at a prompt (Foundry's `cast`).
    let value = match value {
        true => format!(" --value {}", call.value_wei),
        false => String::new(),
    };
    out.push(row(
        Kind::Bold,
        format!(
            "  cast send 0x{} 0x{}{value} --rpc-url $ETH_RPC_URL --interactive",
            call.to,
            hex(&call.data)
        ),
    ));
    out.push(row(Kind::Plain, ""));
    out.push(row(
        Kind::Dim,
        "  It counts here only when its proof is published on this chain (a relayer does that).",
    ));
}

fn detail_rows(m: &Model, nonce: u64, out: &mut Vec<Row>) {
    let batch = m.detail_row();
    let total = batch.map_or(String::new(), |b| format!("  ·  {}", eth(b.total)));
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
                    format!("  {:>20}  to 0x{}", eth(p.amount), p.address),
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

    if let Some(call) = &m.call {
        call_rows(call, &mut out);
        return (out, cursor);
    }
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
                out.push(row(Kind::Head, "Deposit ETH"));
                out.push(plain("  ETH sent to the vault FOR YOUR ACCOUNT is credited here once Ethereum finalized it"));
                out.push(plain("  and its proof is published on this chain. A plain send to the vault is refused."));
                out.push(plain("  The credit is HELD FOR YOU BY THE BRIDGE: your wallet shows it there, to take into"));
                out.push(plain("  your balance or to withdraw from."));
                out.push(row(
                    Kind::Plain,
                    format!("  Fee {fee}%. Amounts have at most eight decimal places."),
                ));
                out.push(plain(""));
                match &m.input {
                    Some((Prompt::DepositAmount, typed)) => {
                        cursor = typing(&mut out, "  Amount of ETH   ", typed);
                    }
                    _ => out.push(key(
                        Kind::Bold,
                        "  d   Say how much: this shows the transaction for your Ethereum wallet",
                        "d",
                    )),
                }
                out.push(plain(""));
                out.push(row(
                    Kind::Dim,
                    "  This client holds no Ethereum key and sends nothing to Ethereum.",
                ));
            }
            WITHDRAW => {
                out.push(row(Kind::Head, "Withdraw ETH"));
                out.push(row(
                    Kind::Plain,
                    format!(
                        "  A withdrawal locks the amount and a fee of {}; two of three signers",
                        eth(bridge.map_or(0, |b| b.withdrawal_fee))
                    ),
                ));
                out.push(plain("  approve a batch, and the ETH is then allocated to the recipient on Ethereum."));
                out.push(plain(""));
                out.push(match (&m.mine, m.user.is_empty()) {
                    (_, true) => plain("  Sign in to withdraw."),
                    (Some(mine), _) => row(
                        Kind::Plain,
                        format!("  The bridge holds for you   {}", eth(mine.held)),
                    ),
                    (None, _) if !m.mine_failed.is_empty() => row(
                        Kind::Bad,
                        format!("  The bridge holds for you   {}", m.mine_failed),
                    ),
                    (None, _) => plain("  The bridge holds for you   …"),
                });
                out.push(plain("  A withdrawal is taken from that. What is missing is put in from your balance by the"));
                out.push(plain("  wallet, in the same transaction: you are then shown both steps before it is signed."));
                out.push(plain(""));
                match &m.input {
                    Some((Prompt::WithdrawAddress, typed)) => {
                        cursor = typing(&mut out, "  To (0x…)        ", typed);
                    }
                    Some((Prompt::WithdrawAmount, typed)) => {
                        out.push(row(Kind::Plain, format!("  To (0x…)        {}", m.to)));
                        cursor = typing(&mut out, "  Amount of ETH   ", typed);
                    }
                    _ => out.push(key(
                        Kind::Bold,
                        "  w   Withdraw: an Ethereum address, then an amount",
                        "w",
                    )),
                }
                out.push(plain(""));
                out.push(row(
                    Kind::Dim,
                    "  A queued withdrawal of yours is cancelled on Activity (4).",
                ));
            }
            ACTIVITY | EXPLORER => {
                let texts: Vec<String> = match (m.tab, m.activity % 2) {
                    (ACTIVITY, 0) => m.withdrawals().iter().map(withdrawal_row).collect(),
                    (ACTIVITY, _) => m.deposits().iter().map(deposit_row).collect(),
                    _ => m.batches.iter().map(batch_row).collect(),
                };
                out.push(row(
                    Kind::Head,
                    match (m.tab, m.activity % 2) {
                        (ACTIVITY, 0) => "Your withdrawals",
                        (ACTIVITY, _) => "Your deposits",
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
                match &m.input {
                    Some((Prompt::ClaimRecipient, typed)) => {
                        cursor = typing(&mut out, "  Recipient (0x…)   ", typed);
                    }
                    _ => out.push(key(
                        Kind::Bold,
                        "  c   Collect ETH a batch allocated to a recipient: shows the call",
                        "c",
                    )),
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
