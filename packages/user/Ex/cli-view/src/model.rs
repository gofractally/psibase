//! THE EXCHANGE'S VIEW WITHOUT A TERMINAL: what is shown, as lines of
//! text, and what each key does. The page's words (packages/user/Ex/ui),
//! screen for screen; only the rendering differs.
//!
//! WHAT IS SHOWN comes as the answers of the view's live queries on its own
//! app's plugin ([`Model::item`]: each is handed every answer, now and
//! whenever what it selects changes). [`Model::wanted`] says which queries
//! the screen shown needs open; the model reads nothing and asks for
//! nothing to be read again, except where the person presses Refresh on a
//! view that is not live. WHAT THE PERSON DOES is an [`Ask`], and what
//! became of it a [`Heard`]: an intent changes nothing on the screen but
//! the word said of it; the lists change when the plugin's answers do.

use crate::queries::{entry, history, list, market, mine, position, price, quote};
use ex_client_api::{outcome, state, OrderInput, RatioInput, Receipt, StopInput};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::AccountNumber;

/// The plugin was replaced by one with another schema while the view was open.
pub const UPDATED: &str = "Exchange was updated: open it again.";
pub const NOT_LIVE: &str = "Not live";
/// The history could not be read just now: the page's words for it (components/account.tsx).
pub const NOT_AVAILABLE: &str = "Not available";
/// THE PERSON'S BALANCES COULD NOT BE READ (the wallet could not say what the exchange holds for them): the
/// page's words for it (ui/src/view.ts, `NO_BALANCES`). Said wherever one of them would be shown, once, and
/// what a press that rests on them is refused with. What failed the read is no word of a person's: it stands
/// under these as the screen's one dim line ([`detail`]).
pub const NO_BALANCES: &str = "Balances not available";
pub const TABS: [&str; 4] = ["Markets", "Orders", "Balances", "History"];
pub const BOOK_ROWS: usize = 8;

/// The service's words of refusal in a person's: the page's table (ui/src/view.ts).
pub fn words(refused: &str) -> String {
    let said = match refused {
        "not signed in" => "Sign in",
        "no market" => "No such market",
        "no token" => "No such token",
        "no order" => "This order is gone",
        "bad price" => "Enter a price",
        "zero amount" => "Enter an amount",
        "expired" => "That time has passed",
        "order too small" => "Amount too small",
        "would cross" => "This price would trade now",
        "insufficient funds" => "Not enough balance",
        "insufficient shares" => "More than your shares",
        "too few shares" => "Fewer shares than expected",
        "too little" => "Less than expected",
        "filled too little" => "Not filled whole at that price",
        "nothing done" => "Nothing to trade at this price",
        "too many orders" => "Order limit reached",
        "pool too small" => "A pool cannot be left empty",
        // (The exchange's own refusal that names an amount of collateral, in atoms: the page's words where
        // nothing says which token they are of.)
        other if needs_more(other) => "More collateral needed",
        other => {
            let mut c = other.chars();
            return c
                .next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default();
        }
    };
    said.to_string()
}

/// The exchange's sentence `needs more collateral: N` (ui/src/view.ts, `needsMore`).
fn needs_more(refused: &str) -> bool {
    refused
        .strip_prefix("needs more collateral: ")
        .is_some_and(|figure| !figure.is_empty() && figure.bytes().all(|b| b.is_ascii_digit()))
}

/// What a kind of history entry is called: the page's table (components/account.tsx).
pub fn what_word(what: &str) -> &str {
    match what {
        "DEPOSIT" => "Deposit",
        "WITHDRAW" => "Withdraw",
        "ENTER" => "Enter pool",
        "EXIT" => "Exit pool",
        other => other,
    }
}

/// A trade the person made, by its side; proceeds paid to them, of one
/// order (which the line then names) or of the orders one "Cancel all"
/// cancelled: the page's words (components/account.tsx).
pub const BOUGHT: &str = "Bought";
pub const SOLD: &str = "Sold";
pub const PAID_OUT: &str = "Order paid out";
pub const PAID_OUT_ALL: &str = "Cancelled orders paid out";
/// THE MARGIN ACCOUNT'S LINES. A loan made when an order was posted (the line names the order). Under a line
/// of the margin account, each on a line of its own: what the action borrowed, what it paid back of the loan,
/// and how much of what it paid was interest.
pub const BORROWED: &str = "Borrowed";
pub const BORROWED_FOR: &str = "Borrowed for order";
pub const REPAID: &str = "Repaid";
pub const INTEREST_IN_IT: &str = "of which interest";
/// An order of the margin account (the line names it), or the orders one "Cancel all" cancelled, gave back
/// what paid the loan and paid the person nothing: the line says what was paid back, and nothing of a payout.
pub const REPAID_FROM: &str = "Repaid from order";
pub const REPAID_FROM_ALL: &str = "Repaid from cancelled orders";
/// A FORCED COVER (the page's words, components/account.tsx and margin.tsx): the exchange sold some of the
/// margin account's collateral and paid the loan down with it. The line's amount is what was sold, out of
/// the account, and its price the cover's own; under it, each on a line of its own, what of the loan that
/// paid back and the charge, in the token it was taken in.
pub const FORCED_COVER: &str = "Forced cover";
pub const CHARGE: &str = "Charge";
/// Funds moved into a market's margin account, or back to the exchange balance. (Out to the person's own is
/// that move and then a withdrawal: two lines.)
pub const MOVED_TO_MARGIN: &str = "Moved to margin";
/// A market's margin account, in the page's words (components/margin.tsx): what is borrowed and what it costs
/// a day, the collateral, the margin level; and, where the level is under what a loan must have, that it is.
/// The forced-cover price is the page's "Liq. price", written with "≈" (it is a figure that moves), and the
/// same a day on behind it.
pub const MARGIN: &str = "Margin";
pub const NOTHING_BORROWED: &str = "Nothing borrowed";
pub const INTEREST: &str = "Interest";
pub const A_DAY: &str = "a day";
pub const COLLATERAL: &str = "Collateral";
pub const MARGIN_LEVEL: &str = "Margin level";
pub const UNDER: &str = "Under";
pub const LIQ_PRICE: &str = "Liq. price";
pub const ABOUT: &str = "≈";
pub const IN_A_DAY: &str = "in a day";
/// The loan is near where a cover is forced (the page's tag), behind the level where the plugin says so: it
/// stands where "Under" would, as on the page.
pub const NEAR_LIQ: &str = "▲ Near liq. price";
/// WHAT THE LOAN HAS WON OR LOST at the price now, as the plugin says it (the page's "Profit / loss"): a shape
/// and a sign, the amount in the quote token, and the same in hundredths of a percent, to the nearest (`share`).
/// Under it what the figure counts, in the words of the page's tip. "—": the plugin says none (nothing of the
/// loan has traded).
pub const PROFIT_LOSS: &str = "Profit / loss";
pub const PROFIT_COUNTS: &str = "Interest so far counted in, the closing fee left out";
pub const MOVED_TO_SPOT: &str = "Moved to spot";
/// One "cancel all" cancels 32 orders at the most: what is said when it is applied, with none of the person's
/// left open in that market and with some; and the note that stands while one of those is open.
pub const CANCELLED_ALL: &str = "Orders cancelled";
pub const CANCELLED_MORE: &str = "Orders cancelled, more are still open";
pub const MORE_OPEN: &str = "More orders are still open. Press C again.";
/// A transaction that is in a block whose action's own answer could not be read (the page's words,
/// ui/src/view.ts `RESULT_UNREAD`): what became of it is not said, either way.
pub const RESULT_UNREAD: &str =
    "Sent. The result could not be read: check your orders and balances.";
/// An order that is in a block of which nothing says what it did; and what is said of an order that only
/// collected (the page's words, ui/src/view.ts `SUBMITTED.ORDER`, `NOT_PLACED`): of an order the person
/// sends, and of a stop's on its row.
pub const ORDER_SUBMITTED: &str = "Order submitted";
pub const NOT_PLACED: &str = "Your order was not placed";
/// A stop's order was sent and NO ANSWER CAME (no reply to it; or the app closed while it was out): it may
/// have gone through, or not (the page's words, ui/src/view.ts `RESULT_NOT_KNOWN`).
pub const RESULT_NOT_KNOWN: &str = "Sent. No answer came: check your orders and balances.";
/// A stop of another device of the person's: the state of one that waits there, and all that is said of one
/// sent from there (the page's words).
pub const ON_ANOTHER_DEVICE: &str = "On another device";
/// A stop that WAITS on another device of the person's is cancelled there and nowhere else (the page's words):
/// that device holds it in memory and would send its order whatever this one wrote, so this device has no key
/// for it, and the plugin refuses the cancel.
pub const CANCEL_ON_ITS_DEVICE: &str = "Cancel it on the device that placed it";
/// THE ONE QUESTION's key (the page's button): the host asks the person whether the exchange may send by
/// itself. Offered while the person's switch is off, and pressed by the person alone. And what stands under
/// it once an ask was answered no: where the switch is changed from a terminal (the host may answer every
/// later ask with no question, so the key alone could do nothing a person can see).
pub const SEND_WITHOUT_ASKING: &str = "Send without asking";
pub const CHANGE_WITH: &str = "Change with clpsi background";
/// THE PRICE IS ALREADY PAST THE STOP BEING TYPED: what the form says in the place of "when the price reaches".
pub const ALREADY_REACHED: &str = "Already reached";

/// A PAYOUT THAT PAID THE PERSON NOTHING AND PAID A LOAN BACK (a margin order cancelled before it earned
/// anything: what it gave back went to the loan): what was paid back, and the loan's token. Such a line is
/// worded as the payment it was; none of it is a payout.
fn repaid_alone(e: &HistoryRow) -> Option<(u64, u32)> {
    // (Its amount is what it paid her, of whichever token: 0 is nothing of either.)
    (e.what == "PAYOUT" && e.amount == 0).then_some((e.repaid?, e.loan_token?))
}

/// A line of the history, as the page says it.
pub fn line_word(e: &HistoryRow) -> String {
    match (e.what.as_str(), e.side.as_deref(), e.order) {
        ("FILL", Some("SELL"), _) => SOLD.into(),
        ("FILL", _, _) => BOUGHT.into(),
        ("PAYOUT", _, Some(order)) if repaid_alone(e).is_some() => {
            format!("{REPAID_FROM} #{order}")
        }
        ("PAYOUT", _, None) if repaid_alone(e).is_some() => REPAID_FROM_ALL.into(),
        ("PAYOUT", _, Some(order)) => format!("{PAID_OUT} #{order}"),
        ("PAYOUT", _, None) => PAID_OUT_ALL.into(),
        ("BORROW", _, Some(order)) => format!("{BORROWED_FOR} #{order}"),
        ("BORROW", _, None) => BORROWED.into(),
        ("FORCED_COVER", _, _) => FORCED_COVER.into(),
        ("MOVE", _, _) => match e.to.as_deref() {
            Some("MARGIN") => MOVED_TO_MARGIN.into(),
            Some("SPOT") => MOVED_TO_SPOT.into(),
            // (A place nobody knows, the wallet that lines once named among them: the kind alone.)
            _ => what_word(&e.what).into(),
        },
        _ => what_word(&e.what).into(),
    }
}

// ------------------------------------------------------------------ numbers

fn grouped(whole: &str) -> String {
    let mut out = String::new();
    for (at, c) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Atoms for reading: at most `places` decimals (cut), grouped, no trailing zeros.
pub fn amount(atoms: u64, precision: u32, places: u32) -> String {
    let unit = 10u64.pow(precision);
    let part = format!("{:0width$}", atoms % unit, width = precision as usize);
    let part = part[..places.min(precision) as usize].trim_end_matches('0');
    let whole = grouped(&(atoms / unit).to_string());
    if part.is_empty() {
        whole
    } else {
        format!("{whole}.{part}")
    }
}

/// A MARGIN LEVEL for reading, as the page says it: times, two places, cut and never rounded up ("1.60x"; a
/// level is never said higher than it is). It comes in millionths; the plugin's largest figure stands for
/// itself and anything over it, and is said so.
pub fn times(level: u32) -> String {
    if level == u32::MAX {
        return format!("over {}x", grouped(&(level / 1_000_000).to_string()));
    }
    format!(
        "{}.{:02}x",
        grouped(&(level / 1_000_000).to_string()),
        level % 1_000_000 / 10_000
    )
}

/// A SHARE OF WHAT A LOAN HAS WON OR LOST for reading, as the page says it: the plugin's millionths (the size,
/// and whether it is a loss) as hundredths of a percent, ROUNDED TO THE NEAREST, a half away from nothing:
/// 65,690 lost reads "−6.57%", 65,650 won "+6.57%", 65,649 won "+6.56%", 50 lost "−0.01%". A share that rounds
/// to nothing has no sign ("0.00%", never "−0.00%"). Whole-number arithmetic. (A margin level is cut and never
/// rounded up, `times`: it has a safe side; a share has none.)
pub fn share(ppm: u32, loss: bool) -> String {
    let hundredths = (u64::from(ppm) + 50) / 100;
    let sign = match (hundredths, loss) {
        (0, _) => "",
        (_, true) => "−",
        (_, false) => "+",
    };
    format!("{sign}{}.{:02}%", hundredths / 100, hundredths % 100)
}

/// A number with exactly `d` places, grouped.
pub fn fixed(v: f64, d: usize) -> String {
    let text = format!("{v:.d$}");
    match text.split_once('.') {
        Some((whole, part)) => format!("{}.{part}", grouped(whole)),
        None => grouped(&text),
    }
}

/// What was typed becomes a number as it is typed: digits and one point,
/// at most `decimals` after it. Nothing to fix by hand.
pub fn clean(text: &str, decimals: u32) -> String {
    let mut out = String::new();
    let mut after: Option<u32> = None;
    for c in text.chars() {
        match (c, after) {
            ('0'..='9', None) => out.push(c),
            ('0'..='9', Some(n)) if n < decimals => {
                out.push(c);
                after = Some(n + 1);
            }
            ('.', None) if decimals > 0 => {
                if out.is_empty() {
                    out.push('0');
                }
                out.push('.');
                after = Some(0);
            }
            _ => {}
        }
    }
    let trimmed = out.trim_start_matches('0');
    match trimmed.is_empty() || trimmed.starts_with('.') {
        true if out.is_empty() => out,
        true => format!("0{trimmed}"),
        false => trimmed.to_string(),
    }
}

/// Typed text (already clean) as atoms.
pub fn atoms(text: &str, precision: u32) -> u64 {
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let part = format!("{part:0<width$}", width = precision as usize);
    let whole: u128 = whole.parse().unwrap_or(0);
    let total = whole * 10u128.pow(precision) + part.parse::<u128>().unwrap_or(0);
    u64::try_from(total).unwrap_or(u64::MAX)
}

/// HH:MM:SS of a time, UTC.
pub fn clock(t: u32) -> String {
    let s = t % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// MM-DD HH:MM of a time, UTC.
pub fn short_stamp(t: u32) -> String {
    // (Civil date from days: Howard Hinnant's algorithm.)
    let z = (t / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let _ = era;
    format!("{m:02}-{d:02} {}", &clock(t)[..5])
}

// ------------------------------------------------------------------ what is held

pub type P = (u32, i32);

/// A printed price: m * 2^x quote atoms per base atom, and the plugin's
/// decimal text of it (quote units per base unit).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Printed {
    pub m: u32,
    pub x: i32,
    pub text: String,
}

impl Printed {
    fn value(&self) -> f64 {
        self.m as f64 * 2f64.powi(self.x)
    }
}

/// The plugin's decimal text of a price ROUNDED (half up, never cut) to
/// exactly `d` places, grouped.
pub fn places(text: &str, d: usize) -> String {
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let mut digits: Vec<u8> = whole
        .bytes()
        .chain(part.bytes().chain(std::iter::repeat(b'0')).take(d))
        .map(|b| b - b'0')
        .collect();
    if part.as_bytes().get(d).is_some_and(|next| *next >= b'5') {
        let mut at = digits.len();
        loop {
            if at == 0 {
                digits.insert(0, 1);
                break;
            }
            at -= 1;
            if digits[at] == 9 {
                digits[at] = 0;
            } else {
                digits[at] += 1;
                break;
            }
        }
    }
    let text: String = digits.iter().map(|d| (b'0' + d) as char).collect();
    let (whole, part) = text.split_at(text.len() - d);
    if d == 0 {
        grouped(whole)
    } else {
        format!("{}.{part}", grouped(whole))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Token {
    pub id: u32,
    pub name: Option<String>,
    pub precision: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarketRow {
    pub id: u32,
    pub base: Token,
    pub quote: Token,
    /// The short names the market's creator gave the two tokens, for this market; empty: none given.
    pub base_name: String,
    pub quote_name: String,
    pub fee_ppm: u32,
    pub share_token: u32,
    pub pool: (u64, u64),
    pub last: Option<Printed>,
    pub prev_close: Option<(u32, i32)>,
    /// Today's volume: base, quote.
    pub day: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenMarket {
    pub row: MarketRow,
    pub shares: u64,
    pub fees: (u64, u64),
    /// Today's high and low: the plugin's text.
    pub high: Option<String>,
    pub low: Option<String>,
    /// Side word, price, remaining (in the token the side offers); best first.
    pub book: Vec<(String, P, u64)>,
    /// The tape, newest first: side word, base, the price (the plugin's text: the price a trade reached, a
    /// forced cover's own), time, and whether the row is a forced cover.
    pub trades: Vec<(String, u64, String, u32, bool)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrderRow {
    pub id: u64,
    pub market: u32,
    pub side: String,
    pub price: P,
    pub remaining: u64,
    pub claimable: u64,
    pub expires: Option<u32>,
    pub auto: String,
}

/// One of the person's stops, as the plugin says it: nothing of it is on the chain until it fires.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StopRow {
    pub id: String,
    pub market: u32,
    pub side: String,
    /// The price at which it acts: quote, base (atoms).
    pub trigger: (u64, u64),
    /// Base atoms.
    pub amount: u64,
    /// ARMED (its order is sent by itself when its price is reached: said only while the person's switch is
    /// on), ASK (the person's press sends it), SENT, DONE, FAILED, CANCELLED or DISMISSED.
    pub state: String,
    /// This device armed it, and alone sends its order and says what became of it.
    pub here: bool,
    /// This device has a live picture of its market and would act on it.
    pub watching: bool,
    /// Its order is in a block (of a SENT stop: and no more is known of it).
    pub sent_in_block: bool,
    /// It asks, and its order was taken AS A COLLECTION ONLY from this many covered borrowers.
    pub collected: Option<u32>,
    /// Its order is in a block and the answer could not be read.
    pub unread: bool,
    /// It is SENT, its order is not on its way, and what became of it is not known: the person may put it away.
    pub unknown: bool,
}

impl StopRow {
    fn sell(&self) -> bool {
        self.side == "SELL"
    }

    /// It waits for its price (ARMED or ASK).
    fn waits(&self) -> bool {
        self.state == "ARMED" || self.state == "ASK"
    }
}

/// A STOP'S PRICE IS REACHED by a pool (the page's `stopReached`, ui/src/lib/price.ts, and the plugin's own
/// rule): a sell stop where the pool's price is at or under its trigger, a buy stop at or over. `pool`: base,
/// quote (the reserves without the fee pots); `trigger`: quote, base.
pub fn stop_reached(pool: (u64, u64), sell: bool, trigger: (u64, u64)) -> bool {
    let (price, at) = (
        pool.1 as u128 * trigger.1 as u128,
        pool.0 as u128 * trigger.0 as u128,
    );
    if sell {
        price <= at
    } else {
        price >= at
    }
}

/// A stop of this device that asks and whose price is reached: what its row says. The key under it sends
/// its order (the page's button, in these words).
pub fn reached_words(sell: bool) -> &'static str {
    if sell {
        "Stop reached: sell?"
    } else {
        "Stop reached: buy?"
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BalanceRow {
    pub token: Token,
    pub wallet: Option<u64>,
    pub spot: u64,
    pub in_orders: u64,
    pub claimable: u64,
}

/// What the person owes in a market: the trader's figures alone (how the exchange files a loan is not read).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwesRow {
    pub token: u32,
    pub amount: u64,
    pub interest_day: u64,
    /// The margin level, millionths ([`times`]).
    pub level: u32,
    /// The level is at or over what a loan must have in this market.
    pub holds: bool,
    /// THE FORCED-COVER PRICE, as the plugin says it and as (quote, base) atoms: the price at which a first
    /// part of the collateral would be sold for the loan. None: no price brings that.
    pub at: Option<(u64, u64)>,
    /// The same a day on, should nothing else change.
    pub in_a_day: Option<(u64, u64)>,
    /// The level is near where a cover is forced: the plugin's word.
    pub near: bool,
    /// What the loan has won or lost at the price now, as the plugin says it: quote atoms, whether it is a
    /// loss, and millionths of what traded. None: the plugin says none.
    pub profit: Option<(u64, bool, u32)>,
}

/// The person's margin account of one market.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PositionRow {
    pub market: u32,
    /// What the account holds: base, quote (the wallet's figure).
    pub held: (u64, u64),
    pub owes: Option<OwesRow>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryRow {
    pub time: u32,
    pub what: String,
    pub market: Option<u32>,
    pub side: Option<String>,
    /// A payout: the order paid (none: several, summed). A trade: the order it left resting.
    pub order: Option<u64>,
    pub token: u32,
    pub amount: u64,
    pub incoming: bool,
    /// A payout: what was paid of each token of the market (none: nothing of it). A pool entered or left:
    /// what was pooled of each.
    pub base: Option<u64>,
    pub quote: Option<u64>,
    /// What the person paid or got a unit, over all of the action: (quote, base). A trade's only.
    pub avg: Option<(u64, u64)>,
    /// A line of the margin account: what the action borrowed and paid back of the loan, and the interest
    /// in what it paid, in atoms of the loan's token (`loan_token`; none: it did neither).
    pub borrowed: Option<u64>,
    pub repaid: Option<u64>,
    pub interest: Option<u64>,
    pub loan_token: Option<u32>,
    /// Funds moved: MARGIN or SPOT.
    pub to: Option<String>,
    /// A forced cover: its charge, in atoms of `fee_token` (the token the exchange sold).
    pub fee: Option<u64>,
    pub fee_token: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parsed {
    pub limit: (u64, u64),
    pub rests_at: P,
    pub shown: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Quoted {
    pub base: u64,
    pub quote: u64,
    pub fee: u64,
    pub rests_at: Option<P>,
    pub rests: u64,
    pub returned: u64,
    /// The smallest limit order at its price, base atoms.
    pub minimum: u64,
    /// The least a market order on this side hands over, atoms of the token it pays with.
    pub least_take: u64,
    pub refused: Option<String>,
    /// THE READING COULD NOT BE HAD (the page's `Quote.unread`): what failed it, as it came. Every figure is
    /// nought then and none is shown; Enter sends nothing and says [`NO_BALANCES`].
    pub unread: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entered {
    pub shares: u64,
    pub paid_in: (u64, u64),
    pub returned: (u64, u64),
    pub fee: u64,
    pub refused: Option<String>,
    /// The reading could not be had: what failed it, as it came (as a [`Quoted`]'s).
    pub unread: Option<String>,
}

/// The live queries there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Slot {
    List,
    Market,
    Mine,
    History,
    Price,
    /// A stop's trigger price as it is typed (the query of [`Slot::Price`], with the other text).
    Trigger,
    Quote,
    Entry,
    Position,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Markets,
    Orders,
    Balances,
    History,
    /// One market: its book, its tape, its last price.
    Market,
    /// Order entry in the open market.
    Order,
    /// The open market's pool; with a form, entering or leaving it.
    Pool,
    /// The person's margin account of the open market.
    Margin,
    /// Deposit or withdraw of the token chosen in Balances.
    Fund,
}

/// The order form.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrderForm {
    pub sell: bool,
    /// A market order (a worst price) and not a limit order (a price).
    pub market: bool,
    /// A STOP (never with `market`): a trigger price and a worst price. It rests on this device; when the
    /// pool's price reaches its trigger it becomes ONE market order of its amount, never worse than its
    /// worst price.
    pub stop: bool,
    pub post_only: bool,
    /// The field typed into: 0 the amount, 1 the price. Of a stop: 0 the amount, 1 the trigger price, 2 the
    /// worst price.
    pub field: usize,
    pub amount: String,
    /// A limit order's price; a market order's and a stop's worst price.
    pub price: String,
    pub parsed: Option<Parsed>,
    /// A stop's trigger price, and what the plugin read it as.
    pub trigger: String,
    pub trigger_parsed: Option<Parsed>,
    pub quoted: Option<Quoted>,
    /// When a limit order ends: the place in [`EXPIRES`] (0: until cancelled).
    pub expires: usize,
}

impl OrderForm {
    /// How many fields the form has.
    fn fields(&self) -> usize {
        if self.stop {
            3
        } else {
            2
        }
    }
}

/// The times a limit order may be given, as on the page (seconds from now; 0: until cancelled).
/// (The page's "A date" is not here: this view has no field for a date.)
pub const EXPIRES: [(u32, &str); 5] = [
    (0, "Until cancelled"),
    (3600, "1 hour"),
    (86_400, "1 day"),
    (604_800, "1 week"),
    (2_592_000, "30 days"),
];
/// THE LIMIT A TRADER MUST KNOW of what this app does later with no key pressed (an order cancelled at its
/// time, a stop's order sent at its price): it happens only while Exchange is open on the device that holds
/// the record. Said wherever such a thing is described, and only while the person's switch is on.
pub const WHILE_THIS_DEVICE: &str = "while Exchange is open on this device";

/// An order's time on its row: the app cancels it then, or asks then. WHICH OF THE TWO IS THE PERSON'S
/// SWITCH'S TO SAY, for every order of the device (the plugin says ARMED only while it is on): no order has
/// a choice of its own. And, where the app acts with no key pressed, while what (its second line).
pub fn expiry_words(auto: &str, at: u32) -> (String, Option<&'static str>) {
    match auto {
        "DUE" => ("Expired: cancel?".to_string(), None),
        "ARMED" => (
            format!("cancels at {}", short_stamp(at)),
            Some(WHILE_THIS_DEVICE),
        ),
        _ => (format!("asks at {}", short_stamp(at)), None),
    }
}

/// A waiting stop, in the page's words (ui/src/view.ts `stopWords`): the app sends its order when its price
/// is reached, or asks then; the person's switch says which, as of an order's time. `price`: its trigger,
/// for reading. And, where the app acts with no key pressed, while what: said of a stop of this device
/// alone. None: the stop does not wait.
pub fn stop_words(
    sell: bool,
    state: &str,
    here: bool,
    price: &str,
) -> Option<(String, Option<&'static str>)> {
    match state {
        "ARMED" => Some((
            format!(
                "{} when the price reaches {price}",
                if sell { "sells" } else { "buys" }
            ),
            here.then_some(WHILE_THIS_DEVICE),
        )),
        "ASK" => Some((format!("asks when the price reaches {price}"), None)),
        _ => None,
    }
}

/// The pool form: none, entering (two amounts), leaving (shares).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PoolForm {
    pub entering: bool,
    pub leaving: bool,
    pub field: usize,
    pub base: String,
    pub quote: String,
    pub shares: String,
    pub entered: Option<Entered>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FundForm {
    pub withdraw: bool,
    pub token: Token,
    pub amount: String,
}

/// What the view asks its plugin to DO. (Nothing here reads.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    PlaceLimit(OrderInput),
    Take {
        market: u32,
        side: String,
        amount: u64,
        worst_price: RatioInput,
        at_least: u64,
    },
    Cancel(u64),
    /// Every order of the person's in one market (32 at the most a call).
    CancelAll(u32),
    Claim(u64),
    /// A stop is armed on this device. No transaction of the placing's own.
    PlaceStop(StopInput),
    /// THE PERSON'S PRESS ON A STOP THAT ASKS: one transaction of exactly the order the stop's record says.
    /// (`sell`: for the word said of it.)
    SendStop {
        id: String,
        sell: bool,
    },
    CancelStop(String),
    /// A stop that was sent and whose result is not known is put away.
    DismissStop(String),
    /// THE ONE QUESTION: the host asks the person whether the exchange may send by itself. Its answer is no
    /// receipt: whether it is on now ([`Model::allowed`]).
    AllowAuto,
    Deposit {
        token: u32,
        amount: u64,
    },
    Withdraw {
        token: u32,
        amount: u64,
    },
    EnterPool {
        market: u32,
        base: u64,
        quote: u64,
        at_least: u64,
    },
    ExitPool {
        market: u32,
        shares: u64,
    },
    /// The person asks for a view that is not live to be read again.
    Refresh,
    Leave,
}

impl Ask {
    /// The word said when it is applied and its receipt says it was done.
    pub fn done(&self) -> &'static str {
        match self {
            Ask::PlaceLimit(_) | Ask::Take { .. } => "Order placed",
            Ask::Cancel(_) => "Order cancelled",
            Ask::CancelAll(_) => CANCELLED_ALL,
            Ask::Claim(_) => "Collected",
            Ask::PlaceStop(_) => "Stop placed",
            Ask::SendStop { sell: true, .. } => "Sold",
            Ask::SendStop { .. } => "Bought",
            Ask::CancelStop(_) => "Stop cancelled",
            Ask::DismissStop(_) => "Dismissed",
            Ask::Deposit { .. } => "Deposited",
            Ask::Withdraw { .. } => "Withdrawn",
            Ask::EnterPool { .. } => "Entered",
            Ask::ExitPool { .. } => "Exited",
            Ask::AllowAuto | Ask::Refresh | Ask::Leave => "",
        }
    }

    /// The word said when it is applied AND ITS RECEIPT DOES NOT SAY WHAT BECAME OF ITS ACTION (no `outcome`:
    /// the exchange's own answer was not handed on). The view knows that the transaction went through and no
    /// more, and says that and no more: ONE PATTERN, by what was asked; never a word of what the action did
    /// ("placed", "cancelled"), never a price or an amount. The page's words (ui/src/view.ts `SUBMITTED`).
    pub fn submitted(&self) -> &'static str {
        match self {
            // (A stop's order is an order: sent, and nothing says that anything was sold or bought.)
            Ask::PlaceLimit(_) | Ask::Take { .. } | Ask::SendStop { .. } => ORDER_SUBMITTED,
            Ask::Cancel(_) | Ask::CancelAll(_) => "Cancel submitted",
            Ask::EnterPool { .. } => "Pool entry submitted",
            Ask::ExitPool { .. } => "Pool exit submitted",
            // (Each of the others is known to be done when it is applied: an action of one shape, or nothing
            // sent. The plugin's receipt says so, and this is said only of one that does not.)
            _ => "Submitted",
        }
    }

    /// What is said of it where its action was accepted AS A COLLECTION ONLY ([`collected_only`]): what was
    /// asked did not happen. The page's two sentences (ui/src/view.ts): an order's, and every other's.
    pub fn not_done(&self) -> &'static str {
        match self {
            Ask::PlaceLimit(_) | Ask::Take { .. } | Ask::SendStop { .. } => NOT_PLACED,
            _ => "Your request did not go through",
        }
    }
}

/// COLLECTED, NOT DONE (the page's words, ui/src/view.ts `collectedOnly`): the exchange took the action as a
/// collection from `count` covered borrowers and did nothing else of what was asked. It says how many and
/// that what was asked did not happen, and never a price: the same thing sent again is done or collects on.
pub fn collected_only(count: u32, not_done: &str) -> String {
    let who = if count == 1 { "borrower" } else { "borrowers" };
    format!("Collected from {count} covered {who}. {not_done}: send it again.")
}

/// What became of an [`Ask`]: the plugin's receipt, or why it could not be asked ([`failed`]).
pub type Heard = Result<Receipt, String>;

/// A failed call as a person reads it, from its kind and its text. Where ANOTHER APP NEEDS THE PERSON first
/// (`needs-user: <app> <request>: <its sentence>`: the wallet, for a payment it has not been allowed) it is
/// that app's own sentence. A terminal that can show that app's view never hears it: the call waits there
/// until the person has decided. These are the words where it cannot.
pub fn failed(kind: &str, text: &str) -> String {
    match text.split_once(": ") {
        Some((asked, sentence)) if kind == "needs-user" && asked.split(' ').count() == 2 => {
            sentence.to_string()
        }
        _ => text.to_string(),
    }
}

/// A RECEIPT'S REFUSAL as a person reads it here. The chain's refusal and a plugin's own words come as the
/// sentence alone and are said in the page's words ([`words`]). Any other failure of the sending comes as it
/// travels, its kind before its text (`kind: text`, the plugin library's kinds): the page says such a kind
/// in a few fixed words and keeps the text behind "Details"; the terminal says THE SENTENCE, as it says a
/// failed call's ([`failed`]), and never the kind.
pub fn refusal_said(came: &str) -> String {
    let (kind, text) = psibase_client_plugin::failure_parts(came);
    words(&failed(kind, text))
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    /// Who is signed in: the account's NUMBER (an account is compared by
    /// its number, never by its letters: a hashed name has two texts);
    /// 0: nobody.
    pub user: u64,
    pub screen: Screen,
    pub markets: Vec<MarketRow>,
    pub markets_known: bool,
    pub chosen: usize,
    /// The market shown (Market, Order, Pool).
    pub open: Option<u32>,
    pub market: Option<OpenMarket>,
    pub orders: Vec<OrderRow>,
    /// The person's stops, as the plugin lists them (newest first): the Orders screen shows them under the
    /// orders ([`Model::stops_listed`]).
    pub stops: Vec<StopRow>,
    /// THE PERSON'S SWITCH, as the plugin says the host last said it ("Background transactions" for the
    /// exchange on this device): on, an order is cancelled at its time and a stop's order sent at its price
    /// with no key pressed; off, each asks. The words of every form and row follow it. None: not said yet
    /// (nobody is signed in, or the first answer is still out).
    pub auto_permission: Option<bool>,
    /// THE ONE QUESTION WAS ASKED FROM THIS VIEW AND ANSWERED NO (or closed): its key stays, and from then on
    /// the line that says where the switch is changed stands under it ([`CHANGE_WITH`]).
    pub asked_no: bool,
    pub balances: Vec<BalanceRow>,
    pub mine_known: bool,
    pub history: Vec<HistoryRow>,
    pub history_known: bool,
    /// The person's margin account as it was last answered (none: not answered yet): shown on the Margin
    /// screen of ITS market alone.
    pub position: Option<PositionRow>,
    /// What a loan must have in that market, millionths (1,250,000: 1.25 times).
    pub needed: Option<u32>,
    /// The history shown is not what the exchange holds now: a line of the person's last action may be
    /// missing, or its last read did not come (the plugin's `historyState`). Marked as a picture that is
    /// not live is, with the same key.
    pub history_stale: bool,
    /// "Cancel all" was pressed on the Orders screen and waits for Enter: the market. Any other key keeps the
    /// orders.
    pub asking_all: Option<u32>,
    /// A "cancel all" was applied and its receipt said that more of the person's orders are still open in that
    /// market: the market, and the newest order they had there at the press. The note stands while one of
    /// those is open.
    pub more: Option<(u32, u64)>,
    /// The "cancel all" on its way: its market, and the newest order of the person's there at the press.
    all_sent: Option<(u32, u64)>,
    pub order: OrderForm,
    pub pool: PoolForm,
    pub fund: FundForm,
    /// A LIST THAT COULD NOT BE READ, by the screen that shows it (Orders, Balances, History), in the words
    /// of whoever failed it (the wallet, the node): said on that screen until an answer brings the list, and
    /// never shown as an empty one.
    pub unread: Vec<(Screen, String)>,
    /// By slot: its newest answer is not `followed` (the node does not send the plugin what changes).
    pub not_live: Vec<Slot>,
    pub message: String,
    pub failed: bool,
    pub sending: bool,
    /// The word to say when what was asked is applied and its receipt says done.
    pub done: &'static str,
    /// The word to say when it is applied and its receipt does not say what became of it ([`Ask::submitted`]).
    pub submitted: &'static str,
    /// What to say of it where it was a collection only ([`Ask::not_done`]).
    pub not_done: &'static str,
    /// The device's clock, seconds, as the terminal said it with the last key: an order's time is counted from it.
    pub now: u32,
    /// The terminal's width in cells (0: not said). A list wider than it lets its lesser columns give way
    /// ([`table`]).
    pub cols: u16,
    /// ENTER WAS PRESSED ON A FORM WHOSE READING HAD NOT COME (what the order, or the entry, would do): the
    /// press waits for it, as the page's does, and when it is held the order goes or is refused in words
    /// ([`Model::due`]). Nothing is sent without the reading. Any key withdraws the press.
    pub waiting: bool,
}

/// An answer's data. A FIELD THAT FAILED is null in it and its words are in `$failed`: what the other
/// fields say is shown, and a list that failed is said so on its screen ([`Model::unread`]), never read
/// as "nothing there".
macro_rules! data {
    ($q:ident, $item:expr, $failed:ident) => {
        $item.and_then(|live: Live| match $q::read(&live.answer) {
            Ok($q::Answer::Data {
                data: Some(data),
                errors,
            }) => {
                $failed = errors.first().map(|e| e.message.clone());
                Ok(data)
            }
            Ok($q::Answer::Data { errors, .. }) => Err(errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_default()),
            Ok($q::Answer::Refused(why)) => Err(why),
            Ok($q::Answer::OtherDefinitions) => Err(UPDATED.to_string()),
            Err(why) => Err(why.to_string()),
        })
    };
}

/// What still rests of an order and what of it is ready to collect, as the Orders screen and the history
/// say them: THE PAGE'S FIGURES. What rests is said in the base whichever side (a bid's row holds quote: what
/// that buys at the order's price, rounded down, the page's `baseFloor`); what is to collect is what the order
/// gets, the quote of a sell and the base of a buy.
fn order_figures(model: &Model, m: &MarketRow, o: &OrderRow) -> (String, String) {
    let px = Px::of(m);
    let figure = |atoms: u64, places: u32, token: &Token| {
        format!(
            "{} {}",
            amount(atoms, places, places),
            model.label_in(m, token)
        )
    };
    if o.side == "SELL" {
        (
            figure(o.remaining, px.bp, &m.base),
            figure(o.claimable, px.qp, &m.quote),
        )
    } else {
        (
            figure(base_floor(o.remaining, o.price), px.bp, &m.base),
            figure(o.claimable, px.bp, &m.base),
        )
    }
}

fn side_word(side: &str) -> &'static str {
    if side == "SELL" {
        "Sell"
    } else {
        "Buy"
    }
}

impl Model {
    // -------------------------------------------------------------- names and prices

    /// What a person calls a token outside any market. A POOL'S SHARES ARE CALLED BY THEIR POOL, "BTC/USD
    /// Pool": its two tokens as that market names them (the page's rule, `tokenShown` in ui/src/view.ts). The
    /// name the token service has for such a token, an issuer and a number, says nothing to a person and is
    /// written nowhere. Any other token: its name; one that has none, "Token 7".
    pub fn token_label(&self, token: &Token) -> String {
        self.label_of(token.id, token.name.as_deref(), 0)
    }

    fn label_of(&self, id: u32, name: Option<&str>, depth: u32) -> String {
        match (self.pool_of(id), name) {
            (Some(of), _) if depth < 4 => format!("{} Pool", self.pair_at(of, depth + 1)),
            // (Shares of a pool of shares of a pool ...: past the fourth the innermost is cut short.)
            (Some(_), _) => "… Pool".into(),
            (None, Some(name)) => name.to_string(),
            (None, None) => format!("Token {id}"),
        }
    }

    /// The market whose pool's shares `token` is, among the markets the view holds: its list, which is the
    /// first hundred by id. (Of a market past those nothing the view reads says whose shares its token is.)
    fn pool_of(&self, token: u32) -> Option<&MarketRow> {
        self.markets.iter().find(|m| m.share_token == token)
    }

    /// What a token is called IN A MARKET: the short name the market's creator gave it there; where none
    /// was given, what it is called anywhere ([`Model::token_label`]).
    pub fn label_in(&self, m: &MarketRow, token: &Token) -> String {
        self.label_in_at(m, token, 0)
    }

    fn label_in_at(&self, m: &MarketRow, token: &Token, depth: u32) -> String {
        let short = if token.id == m.base.id {
            m.base_name.as_str()
        } else if token.id == m.quote.id {
            m.quote_name.as_str()
        } else {
            ""
        };
        if short.is_empty() {
            self.label_of(token.id, token.name.as_deref(), depth)
        } else {
            short.to_string()
        }
    }

    fn pair_at(&self, m: &MarketRow, depth: u32) -> String {
        format!(
            "{}/{}",
            self.label_in_at(m, &m.base, depth),
            self.label_in_at(m, &m.quote, depth)
        )
    }

    pub fn pair(&self, m: &MarketRow) -> String {
        self.pair_at(m, 0)
    }

    fn token(&self, id: u32) -> Token {
        let known = self
            .markets
            .iter()
            .flat_map(|m| [&m.base, &m.quote])
            .chain(self.balances.iter().map(|b| &b.token))
            .find(|t| t.id == id);
        known.cloned().unwrap_or(Token {
            id,
            name: None,
            precision: 0,
        })
    }

    /// More of the person's orders are still open in `market` after a "cancel all" there.
    fn more_in(&self, market: u32) -> bool {
        self.more.is_some_and(|(of, up_to)| {
            of == market
                && self
                    .orders
                    .iter()
                    .any(|o| o.market == market && o.id <= up_to)
        })
    }

    /// The market "cancel all" is offered for: the chosen order's, where the person has more than one order
    /// or the note of an earlier "cancel all" stands.
    fn all_of(&self) -> Option<u32> {
        let market = self.orders.get(self.chosen)?.market;
        let here = self.orders.iter().filter(|o| o.market == market).count();
        (here > 1 || self.more_in(market)).then_some(market)
    }

    fn row(&self, id: u32) -> Option<&MarketRow> {
        self.market
            .as_ref()
            .map(|m| &m.row)
            .filter(|m| m.id == id)
            .or_else(|| self.markets.iter().find(|m| m.id == id))
    }

    /// The stops the Orders screen lists, under the orders: every one but those the person cancelled or put
    /// away (the page's rule).
    pub fn stops_listed(&self) -> Vec<&StopRow> {
        self.stops
            .iter()
            .filter(|s| s.state != "CANCELLED" && s.state != "DISMISSED")
            .collect()
    }

    /// The stop the cursor is on: the Orders screen's rows are the orders, then the stops listed.
    fn stop_chosen(&self) -> Option<&StopRow> {
        let at = self.chosen.checked_sub(self.orders.len())?;
        self.stops_listed().get(at).copied()
    }

    /// A STOP OF THIS DEVICE ASKS AND ITS PRICE IS REACHED: its row says so and the person's press sends its
    /// order (the page's rule: state ASK, this device, the pool at its trigger). THE POOL IS THE LIST'S, which
    /// is open on every screen and follows the chain; the open market's own answer is as of when its screen
    /// was left. A market that is not among those listed: nothing is said to be reached.
    fn stop_asks_now(&self, s: &StopRow) -> bool {
        let listed = self.markets.iter().find(|m| m.id == s.market);
        s.state == "ASK"
            && s.here
            && listed.is_some_and(|m| stop_reached(m.pool, s.sell(), s.trigger))
    }

    /// THE PERSON'S SWITCH IS OFF, as the plugin says it. (Not said yet: neither on nor off, and the one
    /// question is not offered.)
    fn switch_off(&self) -> bool {
        self.auto_permission == Some(false)
    }

    /// A ROW OF THE ORDERS SCREEN ASKS BECAUSE THE PERSON'S SWITCH IS OFF (an order with a time, a waiting
    /// stop of this device): the one question is offered there. With no such row its key would do nothing a
    /// person can see.
    fn asks_by_switch(&self) -> bool {
        let timed = self
            .orders
            .iter()
            .any(|o| o.auto == "ASK" || o.auto == "DUE");
        let waits = self
            .stops_listed()
            .iter()
            .any(|s| s.state == "ASK" && s.here);
        self.switch_off() && (timed || waits)
    }

    /// The market shown, once its answer came.
    fn shown(&self) -> Option<&OpenMarket> {
        self.market.as_ref().filter(|m| Some(m.row.id) == self.open)
    }

    /// THE PERSON'S BALANCES COULD NOT BE READ: what failed the read, as it came. None: they were read, or
    /// their answer is still out, or nobody is signed in. (The query that says them is open on every screen.)
    fn balances_unread(&self) -> Option<&str> {
        self.unread
            .iter()
            .find(|(screen, _)| *screen == Screen::Balances)
            .filter(|_| self.user != 0)
            .map(|(_, why)| why.as_str())
    }

    fn spot(&self, token: u32) -> u64 {
        self.balances
            .iter()
            .find(|b| b.token.id == token)
            .map(|b| b.spot)
            .unwrap_or(0)
    }

    // -------------------------------------------------------------- the queries

    /// The live queries the screen shown needs open, each with its request.
    pub fn wanted(&self) -> Vec<(Slot, Vec<u8>)> {
        let mut out = Vec::new();
        let mut want = |slot: Slot, request: Result<Vec<u8>, &'static str>| {
            if let Ok(request) = request {
                out.push((slot, request));
            }
        };
        want(Slot::List, list::Variables {}.request());
        if self.user != 0 {
            want(Slot::Mine, mine::Variables {}.request());
            if self.screen == Screen::History {
                want(Slot::History, history::Variables {}.request());
            }
        }
        let Some(id) = self.open.filter(|_| {
            matches!(
                self.screen,
                Screen::Market | Screen::Order | Screen::Pool | Screen::Margin
            )
        }) else {
            return out;
        };
        want(Slot::Market, market::Variables { id }.request());
        if self.screen == Screen::Margin && self.user != 0 {
            want(Slot::Position, position::Variables { market: id }.request());
        }
        let Some(m) = self.shown() else { return out };
        if self.screen == Screen::Order {
            let f = &self.order;
            let side = if f.sell { "SELL" } else { "BUY" }.to_string();
            if f.stop && !f.trigger.is_empty() {
                want(
                    Slot::Trigger,
                    price::Variables {
                        market: id,
                        side: side.clone(),
                        text: f.trigger.clone(),
                    }
                    .request(),
                );
            }
            if !f.price.is_empty() {
                want(
                    Slot::Price,
                    price::Variables {
                        market: id,
                        side: side.clone(),
                        text: f.price.clone(),
                    }
                    .request(),
                );
            }
            let amount = atoms(&f.amount, m.row.base.precision);
            // (A stop has no reading: its order goes when its price is reached, at the market as it is then.)
            if let Some(parsed) = f.parsed.as_ref().filter(|_| amount > 0 && !f.stop) {
                let kind = Some(
                    if f.post_only && !f.market {
                        "POST_ONLY"
                    } else {
                        "STANDARD"
                    }
                    .to_string(),
                );
                let at_least = f.market.then_some(0);
                want(
                    Slot::Quote,
                    quote::Variables {
                        market: id,
                        side,
                        amount,
                        limit_quote: parsed.limit.0,
                        limit_base: parsed.limit.1,
                        kind,
                        at_least,
                    }
                    .request(),
                );
            }
        }
        if self.screen == Screen::Pool && self.pool.entering {
            let (base, quote) = (
                atoms(&self.pool.base, m.row.base.precision),
                atoms(&self.pool.quote, m.row.quote.precision),
            );
            if base > 0 || quote > 0 {
                want(
                    Slot::Entry,
                    entry::Variables {
                        market: id,
                        base,
                        quote,
                    }
                    .request(),
                );
            }
        }
        out
    }

    fn live(&mut self, slot: Slot, live: bool) {
        self.not_live.retain(|s| *s != slot);
        if !live {
            self.not_live.push(slot);
        }
    }

    fn say(&mut self, said: Result<String, String>) {
        self.failed = said.is_err();
        self.message = said.unwrap_or_else(|why| why);
    }

    /// AN ANSWER OF A LIVE QUERY: now, and whenever what it selects changes.
    pub fn item(&mut self, slot: Slot, item: Result<Live, String>) {
        let mut failed: Option<String> = None;
        // NOT LIVE is the answer's own word (`followed`, the library's): the node does not send the plugin
        // its events, and what is shown is read again only when the person says.
        if let (Ok(live), Slot::List | Slot::Market | Slot::Mine) = (&item, slot) {
            self.live(slot, live.followed);
        }
        let read = match slot {
            Slot::List => data!(list, item, failed).map(|d| {
                if let Some(rows) = d.markets {
                    self.markets = rows
                        .into_iter()
                        .map(|m| MarketRow {
                            id: m.id,
                            base: Token {
                                id: m.base.id,
                                name: m.base.name,
                                precision: m.base.precision,
                            },
                            quote: Token {
                                id: m.quote.id,
                                name: m.quote.name,
                                precision: m.quote.precision,
                            },
                            base_name: m.base_name,
                            quote_name: m.quote_name,
                            fee_ppm: m.fee_ppm,
                            share_token: m.share_token,
                            pool: (m.pool.base, m.pool.quote),
                            last: m.last.map(|p| Printed {
                                m: p.m,
                                x: p.x,
                                text: p.text,
                            }),
                            prev_close: m.prev_close.map(|p| (p.m, p.x)),
                            day: m.day.map(|d| (d.base, d.quote)),
                        })
                        .collect();
                    self.markets_known = true;
                    self.chosen = self.chosen.min(self.markets.len().saturating_sub(1));
                }
            }),
            Slot::Market => data!(market, item, failed).map(|d| {
                let Some(m) = d.market.flatten() else {
                    self.market = None;
                    return;
                };
                self.market = Some(OpenMarket {
                    row: MarketRow {
                        id: m.id,
                        base: Token {
                            id: m.base.id,
                            name: m.base.name,
                            precision: m.base.precision,
                        },
                        quote: Token {
                            id: m.quote.id,
                            name: m.quote.name,
                            precision: m.quote.precision,
                        },
                        base_name: m.base_name,
                        quote_name: m.quote_name,
                        fee_ppm: m.fee_ppm,
                        share_token: m.share_token,
                        pool: (m.pool.base, m.pool.quote),
                        last: m.last.map(|p| Printed {
                            m: p.m,
                            x: p.x,
                            text: p.text,
                        }),
                        prev_close: m.prev_close.map(|p| (p.m, p.x)),
                        day: m.day.as_ref().map(|d| (d.base, d.quote)),
                    },
                    shares: m.pool.shares,
                    fees: (m.pool.fee_base, m.pool.fee_quote),
                    high: m.day.as_ref().map(|d| d.high.text.clone()),
                    low: m.day.as_ref().map(|d| d.low.text.clone()),
                    book: d
                        .book
                        .unwrap_or_default()
                        .into_iter()
                        .map(|l| (l.side, (l.price.m, l.price.x), l.remaining))
                        .collect(),
                    trades: d
                        .trades
                        .unwrap_or_default()
                        .into_iter()
                        .map(|t| (t.side, t.base, t.px.text, t.time, t.cover))
                        .collect(),
                });
            }),
            Slot::Mine => data!(mine, item, failed).map(|d| {
                self.auto_permission = Some(d.auto_permission);
                // (A list that failed stays as it was shown, and its screen says why. The stops are the
                // Orders screen's too.)
                self.read(
                    Screen::Orders,
                    d.orders.is_some() && d.stops.is_some(),
                    &failed,
                );
                if let Some(stops) = d.stops {
                    self.stops = stops
                        .into_iter()
                        .map(|s| StopRow {
                            id: s.id,
                            market: s.market,
                            side: s.side,
                            trigger: (s.trigger.quote, s.trigger.base),
                            amount: s.amount,
                            state: s.state,
                            here: s.here,
                            watching: s.watching,
                            sent_in_block: s.tx.is_some(),
                            collected: s.collected,
                            unread: s.unread,
                            unknown: s.unknown,
                        })
                        .collect();
                }
                if let Some(orders) = d.orders {
                    self.orders = orders
                        .into_iter()
                        .map(|o| OrderRow {
                            id: o.id,
                            market: o.market,
                            side: o.side,
                            price: (o.price.m, o.price.x),
                            remaining: o.remaining,
                            claimable: o.claimable,
                            expires: o.expires,
                            auto: o.auto,
                        })
                        .collect();
                    self.mine_known = true;
                }
                self.read(Screen::Balances, d.balances.is_some(), &failed);
                if let Some(balances) = d.balances {
                    self.balances = balances
                        .into_iter()
                        .map(|b| BalanceRow {
                            token: Token {
                                id: b.token.id,
                                name: b.token.name,
                                precision: b.token.precision,
                            },
                            wallet: b.wallet,
                            spot: b.spot,
                            in_orders: b.in_orders,
                            claimable: b.claimable,
                        })
                        .collect();
                }
                self.chosen = self.chosen.min(self.rows().saturating_sub(1));
            }),
            Slot::History => data!(history, item, failed).map(|d| {
                self.read(Screen::History, d.history.is_some(), &failed);
                if let Some(rows) = d.history {
                    self.history = rows
                        .into_iter()
                        .map(|e| HistoryRow {
                            time: e.time,
                            what: e.what,
                            market: e.market,
                            side: e.side,
                            order: e.order,
                            token: e.token,
                            amount: e.amount,
                            incoming: e.incoming,
                            base: e.base,
                            quote: e.quote,
                            avg: e.avg.map(|a| (a.quote, a.base)),
                            borrowed: e.borrowed,
                            repaid: e.repaid,
                            interest: e.interest,
                            loan_token: e.loan_token,
                            to: e.to,
                            fee: e.fee,
                            fee_token: e.fee_token,
                        })
                        .collect();
                    self.history_known = true;
                }
                // (A history of which nothing could be read is not available, which says more: above.)
                self.history_stale = !self
                    .unread
                    .iter()
                    .any(|(screen, _)| *screen == Screen::History)
                    && d.history_state
                        .is_some_and(|s| s.behind || s.failed.is_some());
            }),
            Slot::Position => data!(position, item, failed).map(|d| {
                // (No row: the plugin has not the market open yet, or the wallet has not said the account's
                // two balances. Nothing is shown of an account then, and never an empty one.)
                let row = d.positions.and_then(|rows| rows.into_iter().next());
                self.position = row.map(|p| PositionRow {
                    market: p.market,
                    held: (p.held.base, p.held.quote),
                    owes: p.owes.map(|o| OwesRow {
                        token: o.token,
                        amount: o.amount,
                        interest_day: o.interest_day,
                        level: o.level,
                        holds: o.holds,
                        at: o.at.map(|p| (p.quote, p.base)),
                        // (`inADay`, as the query's macro spells the field.)
                        in_a_day: o.in_aday.map(|p| (p.quote, p.base)),
                        near: o.near,
                        profit: o.profit.map(|p| (p.amount, p.loss, p.ppm)),
                    }),
                });
                self.needed = d.margin_market.flatten().map(|m| m.open_margin_ppm);
            }),
            Slot::Price => data!(price, item, failed).map(|d| {
                self.order.parsed = d.parse_price.flatten().map(|p| Parsed {
                    limit: (p.limit.quote, p.limit.base),
                    rests_at: (p.rests_at.m, p.rests_at.x),
                    shown: p.shown,
                });
                if self.order.parsed.is_none() {
                    self.order.quoted = None;
                }
            }),
            Slot::Trigger => data!(price, item, failed).map(|d| {
                self.order.trigger_parsed = d.parse_price.flatten().map(|p| Parsed {
                    limit: (p.limit.quote, p.limit.base),
                    rests_at: (p.rests_at.m, p.rests_at.x),
                    shown: p.shown,
                });
            }),
            // (A READING THAT FAILED is held as one that could not be had, never as none: a press with no
            // reading held waits for it, and this one has come.)
            Slot::Quote => data!(quote, item, failed).map(|d| {
                let unread = failed.take().map(|why| Quoted {
                    unread: Some(why),
                    ..Quoted::default()
                });
                self.order.quoted = d
                    .quote
                    .map(|q| Quoted {
                        base: q.base,
                        quote: q.quote,
                        fee: q.fee,
                        rests_at: q.rests_at.map(|p| (p.m, p.x)),
                        rests: q.rests,
                        returned: q.returned,
                        minimum: q.minimum,
                        least_take: q.least_take,
                        refused: q.refused,
                        unread: None,
                    })
                    .or(unread);
            }),
            Slot::Entry => data!(entry, item, failed).map(|d| {
                let unread = failed.take().map(|why| Entered {
                    unread: Some(why),
                    ..Entered::default()
                });
                self.pool.entered = d
                    .pool_entry
                    .map(|e| Entered {
                        shares: e.shares,
                        paid_in: (e.paid_in.base, e.paid_in.quote),
                        returned: (e.returned.base, e.returned.quote),
                        fee: e.fee,
                        refused: e.refused,
                        unread: None,
                    })
                    .or(unread);
            }),
        };
        if let Err(why) = read {
            self.say(Err(why));
        }
        // (What a press was refused with for rows that could not be read does not stand on once they are.)
        let unread = self.balances_unread().is_some()
            || self
                .order
                .quoted
                .as_ref()
                .is_some_and(|q| q.unread.is_some())
            || self
                .pool
                .entered
                .as_ref()
                .is_some_and(|e| e.unread.is_some());
        if !unread && self.message == NO_BALANCES {
            self.message.clear();
            self.failed = false;
        }
    }

    /// A list of `screen` came with an answer (`there`), or failed in it.
    fn read(&mut self, screen: Screen, there: bool, failed: &Option<String>) {
        self.unread.retain(|(s, _)| *s != screen);
        if !there {
            self.unread
                .push((screen, failed.clone().unwrap_or_default()));
        }
    }

    /// Who the host says is signed in, as text (a spelling, or the `#` text
    /// of a number; empty: nobody). Another account signed in (or nobody):
    /// nothing of the one before stays. The same account under another
    /// text of its number is the same.
    pub fn signed_in(&mut self, user: &str) {
        let user = AccountNumber::from_text(user).map_or(0, |account| account.value);
        if self.user != user {
            *self = Model {
                user,
                markets: std::mem::take(&mut self.markets),
                markets_known: self.markets_known,
                screen: self.screen,
                open: self.open,
                market: self.market.take(),
                cols: self.cols,
                ..Model::default()
            };
            if matches!(self.screen, Screen::Order | Screen::Pool | Screen::Fund) {
                self.screen = Screen::Markets;
            }
        }
    }

    // -------------------------------------------------------------- the keys

    /// The rows the cursor moves over on the screen shown.
    fn rows(&self) -> usize {
        match self.screen {
            Screen::Markets => self.markets.len(),
            Screen::Orders => self.orders.len() + self.stops_listed().len(),
            Screen::Balances => self.balances.len(),
            _ => 0,
        }
    }

    fn go(&mut self, screen: Screen) {
        // (The market's query is open on its own screens alone: its mark does not stand on once they are left.)
        if !matches!(
            screen,
            Screen::Market | Screen::Order | Screen::Pool | Screen::Margin
        ) {
            self.not_live.retain(|slot| *slot != Slot::Market);
        }
        self.screen = screen;
        self.chosen = 0;
        self.message.clear();
        self.failed = false;
    }

    /// Typing into the field in front; true: the key was text.
    fn typed(text: &mut String, key: &str, decimals: u32) -> bool {
        match key {
            "Backspace" => {
                text.pop();
            }
            _ if key.len() == 1
                && key
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '.' || c == ',') =>
            {
                *text = clean(&format!("{text}{key}"), decimals)
            }
            _ => return false,
        }
        true
    }

    pub fn press(&mut self, key: &str) -> Vec<Ask> {
        if self.sending {
            return Vec::new();
        }
        self.waiting = false;
        // "CANCEL ALL" IS ASKED FIRST: Enter sends it; any other key keeps the orders and does nothing else.
        if let Some(market) = self.asking_all.take() {
            if key != "Enter" {
                return Vec::new();
            }
            let newest = self.orders.iter().filter(|o| o.market == market);
            self.all_sent = Some((market, newest.map(|o| o.id).max().unwrap_or(0)));
            return self.ask(Ask::CancelAll(market));
        }
        let listed = matches!(
            self.screen,
            Screen::Markets | Screen::Orders | Screen::Balances | Screen::History
        );
        match (self.screen, key) {
            (_, "r") if !self.not_live.is_empty() => return vec![Ask::Refresh],
            // (The history that could not be read, or is not live, is asked for again by the same key.)
            (Screen::History, "r")
                if self.history_stale
                    || self
                        .unread
                        .iter()
                        .any(|(screen, _)| *screen == Screen::History) =>
            {
                return vec![Ask::Refresh]
            }
            (_, "1" | "2" | "3" | "4") if listed => {
                let to = [
                    Screen::Markets,
                    Screen::Orders,
                    Screen::Balances,
                    Screen::History,
                ][key.parse::<usize>().unwrap() - 1];
                self.go(to);
            }
            (_, "q") if listed => return vec![Ask::Leave],
            (_, "Esc") if listed => return vec![Ask::Leave],
            (_, "Up") if listed => self.chosen = self.chosen.saturating_sub(1),
            (_, "Down") if listed => {
                self.chosen = (self.chosen + 1).min(self.rows().saturating_sub(1))
            }
            (Screen::Markets, "Enter") => {
                if let Some(m) = self.markets.get(self.chosen) {
                    self.open = Some(m.id);
                    self.go(Screen::Market);
                }
            }
            (Screen::Orders, "c" | "Enter" | "l" | "d") => {
                // (The rows are the orders, then the stops.)
                if let Some(s) = self.stop_chosen() {
                    let (id, sell) = (s.id.clone(), s.sell());
                    let ask = match key {
                        // Its price is reached and it asks: the person's own press sends its order.
                        "Enter" if self.stop_asks_now(s) => Ask::SendStop { id, sell },
                        // (A stop of another device is cancelled there: no key of this device's.)
                        "c" if s.waits() && s.here => Ask::CancelStop(id),
                        // Sent, and what became of it is not known: nothing sends it again; it is put away.
                        "d" if s.unknown && s.here => Ask::DismissStop(id),
                        _ => return Vec::new(),
                    };
                    return self.ask(ask);
                }
                let Some(o) = self.orders.get(self.chosen) else {
                    return Vec::new();
                };
                // (Whether an order is cancelled at its time with no key pressed is the person's switch's to
                // say, for every order: no key of an order's own gives or withdraws it.)
                let due = o.auto == "DUE";
                return match key {
                    "c" => self.ask(Ask::Cancel(o.id)),
                    "Enter" if due => self.ask(Ask::Cancel(o.id)),
                    "l" if o.claimable > 0 => self.ask(Ask::Claim(o.id)),
                    _ => Vec::new(),
                };
            }
            // THE ONE QUESTION, at the person's press alone: the host asks whether the exchange may send by
            // itself. Offered only where a row asks because the switch is off.
            (Screen::Orders, "b") if self.asks_by_switch() => return self.ask(Ask::AllowAuto),
            (Screen::Orders, "C") => {
                if let Some(market) = self.all_of() {
                    self.asking_all = Some(market);
                    self.message.clear();
                    self.failed = false;
                }
            }
            (Screen::Balances, "d" | "w") => {
                if let Some(b) = self.balances.get(self.chosen) {
                    self.fund = FundForm {
                        withdraw: key == "w",
                        token: b.token.clone(),
                        amount: String::new(),
                    };
                    self.go(Screen::Fund);
                }
            }
            (Screen::Fund, "Esc") => self.go(Screen::Balances),
            (Screen::Fund, "Enter") => {
                let amount = atoms(&self.fund.amount, self.fund.token.precision);
                let have = if self.fund.withdraw {
                    Some(self.spot(self.fund.token.id))
                } else {
                    self.balances
                        .iter()
                        .find(|b| b.token.id == self.fund.token.id)
                        .and_then(|b| b.wallet)
                };
                if amount == 0 {
                    self.say(Err("Enter an amount".into()));
                } else if have.is_some_and(|have| amount > have) {
                    self.say(Err("Not enough balance".into()));
                } else {
                    let token = self.fund.token.id;
                    return self.ask(if self.fund.withdraw {
                        Ask::Withdraw { token, amount }
                    } else {
                        Ask::Deposit { token, amount }
                    });
                }
            }
            (Screen::Fund, _) => {
                let decimals = self.fund.token.precision;
                Self::typed(&mut self.fund.amount, key, decimals);
            }
            (Screen::Market, "Esc") => self.go(Screen::Markets),
            (Screen::Market, "b" | "s") => {
                self.order = OrderForm {
                    sell: key == "s",
                    ..OrderForm::default()
                };
                self.go(Screen::Order);
            }
            (Screen::Market, "p") => {
                self.pool = PoolForm::default();
                self.go(Screen::Pool);
            }
            (Screen::Market, "m") => self.go(Screen::Margin),
            (Screen::Margin, "Esc") => self.go(Screen::Market),
            (Screen::Order, "Esc") => self.go(Screen::Market),
            (Screen::Order, "Tab" | "Down") => {
                self.order.field = (self.order.field + 1) % self.order.fields()
            }
            (Screen::Order, "Up" | "BackTab") => {
                let fields = self.order.fields();
                self.order.field = (self.order.field + fields - 1) % fields
            }
            // (Round: a limit order, a market order, a stop.)
            (Screen::Order, "t") => {
                let f = &mut self.order;
                (f.market, f.stop) = match (f.market, f.stop) {
                    (false, false) => (true, false),
                    (true, _) => (false, true),
                    (false, true) => (false, false),
                };
                f.field = f.field.min(f.fields() - 1);
                f.quoted = None;
            }
            (Screen::Order, "k") if !self.order.market && !self.order.stop => {
                self.order.post_only = !self.order.post_only;
                self.order.quoted = None;
            }
            (Screen::Order, "e") if !self.order.market && !self.order.stop => {
                self.order.expires = (self.order.expires + 1) % EXPIRES.len()
            }
            // THE ONE QUESTION, in the stop form, at the person's press alone.
            (Screen::Order, "b") if self.order.stop && self.switch_off() => {
                return self.ask(Ask::AllowAuto)
            }
            (Screen::Order, "Enter") => return self.send_order(),
            (Screen::Order, _) => {
                let Some(m) = self.shown() else {
                    return Vec::new();
                };
                // (A price is typed with the places that say something at its size, whatever the quote token's own.)
                let (bp, qp) = (
                    m.row.base.precision,
                    m.row
                        .quote
                        .precision
                        .max(8)
                        .max(Px::of(&m.row).decimals as u32),
                );
                let f = &mut self.order;
                if f.field == 0 {
                    if Self::typed(&mut f.amount, key, bp) {
                        f.quoted = None;
                    }
                } else if f.stop && f.field == 1 {
                    if Self::typed(&mut f.trigger, key, qp) {
                        f.trigger_parsed = None;
                    }
                } else if Self::typed(&mut f.price, key, qp) {
                    (f.parsed, f.quoted) = (None, None);
                }
                self.message.clear();
            }
            (Screen::Pool, "Esc") => match self.pool.entering || self.pool.leaving {
                true => self.pool = PoolForm::default(),
                false => self.go(Screen::Market),
            },
            (Screen::Pool, "e") if !self.pool.entering && !self.pool.leaving => {
                self.pool.entering = true
            }
            (Screen::Pool, "x") if !self.pool.entering && !self.pool.leaving => {
                self.pool.leaving = true
            }
            (Screen::Pool, "Tab" | "Down" | "Up" | "BackTab") if self.pool.entering => {
                self.pool.field = 1 - self.pool.field
            }
            (Screen::Pool, "Enter") => return self.send_pool(),
            (Screen::Pool, _) => {
                let Some(m) = self.shown() else {
                    return Vec::new();
                };
                let (bp, qp) = (m.row.base.precision, m.row.quote.precision);
                let f = &mut self.pool;
                let changed = match (f.entering, f.leaving, f.field) {
                    (true, _, 0) => Self::typed(&mut f.base, key, bp),
                    (true, _, _) => Self::typed(&mut f.quote, key, qp),
                    (_, true, _) => Self::typed(&mut f.shares, key, 0),
                    _ => false,
                };
                if changed {
                    f.entered = None;
                    self.message.clear();
                }
            }
            _ => {}
        }
        Vec::new()
    }

    /// THE PRESS THAT WAITED FOR ITS FORM'S READING, once that is held: what Enter does with it (the order or
    /// the entry is sent, or refused in words). Asked with every answer; nothing: no press waits, or the
    /// reading has not come.
    pub fn due(&mut self) -> Vec<Ask> {
        let held = match self.screen {
            Screen::Order => self.order.quoted.is_some(),
            Screen::Pool => self.pool.entered.is_some(),
            _ => false,
        };
        if !(self.waiting && held) {
            return Vec::new();
        }
        self.waiting = false;
        match self.screen {
            Screen::Order => self.send_order(),
            _ => self.send_pool(),
        }
    }

    fn ask(&mut self, ask: Ask) -> Vec<Ask> {
        if self.user == 0 {
            self.say(Err("Sign in".into()));
            return Vec::new();
        }
        self.sending = true;
        self.done = ask.done();
        self.submitted = ask.submitted();
        self.not_done = ask.not_done();
        self.message.clear();
        vec![ask]
    }

    /// The order form is sent: only what the plugin's preview does not refuse. NOTHING IS SENT WITHOUT THE
    /// PREVIEW: where it could not be had the press is refused in words, and where it has not come yet the
    /// press waits for it ([`Model::due`]).
    fn send_order(&mut self) -> Vec<Ask> {
        let Some(m) = self.shown() else {
            return Vec::new();
        };
        let (id, bp) = (m.row.id, m.row.base.precision);
        let f = self.order.clone();
        let amount = atoms(&f.amount, bp);
        let side = if f.sell { "SELL" } else { "BUY" }.to_string();
        // A STOP IS PLACED ON WHAT IS TYPED ALONE: no reading says what it will do, since its order goes
        // when its price is reached, at the market as it is then. It carries the person's permission, as
        // every placing does: whether it is sent by itself then is their switch's to say.
        if f.stop {
            if let Some(why) = stop_refused(self.user != 0, amount, &f) {
                self.say(Err(why.to_string()));
                return Vec::new();
            }
            // (Both prices are read: a stop that lacks one is refused above.)
            let (Some(trigger), Some(worst)) = (&f.trigger_parsed, &f.parsed) else {
                return Vec::new();
            };
            let ratio = |p: &Parsed| RatioInput {
                quote: p.limit.0,
                base: p.limit.1,
            };
            return self.ask(Ask::PlaceStop(StopInput {
                market: id,
                side,
                trigger: ratio(trigger),
                amount,
                worst_price: ratio(worst),
                at_least: 0,
                auto: true,
            }));
        }
        let refused = match (&f.parsed, &f.quoted) {
            _ if self.user == 0 => Some("Sign in".to_string()),
            _ if amount == 0 => Some("Enter an amount".to_string()),
            (None, _) => Some(
                if f.market {
                    "Enter a worst price"
                } else {
                    "Enter a price"
                }
                .to_string(),
            ),
            (_, Some(q)) => refused_words(self, m, q),
            (Some(_), None) => {
                self.waiting = true;
                self.message.clear();
                self.failed = false;
                return Vec::new();
            }
        };
        if let Some(why) = refused {
            self.say(Err(why));
            return Vec::new();
        }
        let parsed = f.parsed.expect("checked");
        let limit = RatioInput {
            quote: parsed.limit.0,
            base: parsed.limit.1,
        };
        self.ask(match f.market {
            true => Ask::Take {
                market: id,
                side,
                amount,
                worst_price: limit,
                at_least: 0,
            },
            // A time chosen in this form carries the person's permission for the one cancel at that time,
            // as every placing does: whether it is sent by itself then is their switch's to say.
            false => Ask::PlaceLimit(OrderInput {
                market: id,
                mode: "SPOT".into(),
                side,
                amount,
                limit,
                kind: if f.post_only { "POST_ONLY" } else { "STANDARD" }.into(),
                expires: Some(EXPIRES[f.expires].0)
                    .filter(|s| *s != 0)
                    .map(|s| self.now + s),
                auto: true,
            }),
        })
    }

    fn send_pool(&mut self) -> Vec<Ask> {
        let Some(m) = self.shown() else {
            return Vec::new();
        };
        let (id, bp, qp, share) = (
            m.row.id,
            m.row.base.precision,
            m.row.quote.precision,
            m.row.share_token,
        );
        let f = self.pool.clone();
        if f.entering {
            let (base, quote) = (atoms(&f.base, bp), atoms(&f.quote, qp));
            match &f.entered {
                _ if base == 0 && quote == 0 => self.say(Err("Enter an amount".into())),
                Some(Entered {
                    unread: Some(_), ..
                }) => self.say(Err(NO_BALANCES.into())),
                Some(Entered {
                    refused: Some(why), ..
                }) => self.say(Err(words(why))),
                // (At least the shares the preview says: less is refused, never taken.)
                Some(e) => {
                    return self.ask(Ask::EnterPool {
                        market: id,
                        base,
                        quote,
                        at_least: e.shares,
                    })
                }
                // (NEVER SILENCE: the press waits for the reading, as an order's does.)
                None => {
                    self.waiting = true;
                    self.message.clear();
                    self.failed = false;
                }
            }
        } else if f.leaving {
            let shares = atoms(&f.shares, 0);
            if shares == 0 {
                self.say(Err("Enter an amount".into()));
            } else if self.balances_unread().is_some() {
                // (Shares that could not be read are not "more than your shares".)
                self.say(Err(NO_BALANCES.into()));
            } else if shares > self.spot(share) {
                self.say(Err("More than your shares".into()));
            } else {
                return self.ask(Ask::ExitPool { market: id, shares });
            }
        }
        Vec::new()
    }

    /// What became of what was asked. Nothing shown changes by it but the
    /// word said: the lists follow the plugin's answers.
    pub fn heard(&mut self, heard: Heard) {
        self.sending = false;
        let all = self.all_sent.take();
        match heard {
            // APPLIED, AND WHAT ITS ACTION ANSWERED COULD NOT BE READ (the receipt's `outcome::UNREAD`):
            // nothing is said of what became of it, neither that it happened nor that it collected, and the
            // form stays as it was typed.
            Ok(r) if r.state == state::APPLIED && r.outcome.as_deref() == Some(outcome::UNREAD) => {
                self.say(Err(RESULT_UNREAD.into()))
            }
            Ok(r) if r.state == state::APPLIED => {
                // NOTHING SAYS WHAT BECAME OF THE ACTION (the receipt has no `outcome`: the exchange's own answer
                // was not handed on): the transaction went through, and that is all that is said ([`Ask::submitted`]).
                // No word of a thing done, and nothing of orders that are still open: the lists show what happened.
                let known = r.outcome.as_deref() == Some(outcome::DONE);
                // (One "cancel all" cancels 32 orders at the most: its receipt says whether more are open.)
                let left = all.filter(|_| known && r.more == Some(true));
                if all.is_some() {
                    self.more = left;
                }
                self.say(Ok(match (known, left) {
                    (false, _) => self.submitted.to_string(),
                    (true, Some(_)) => CANCELLED_MORE.to_string(),
                    (true, None) => self.done.to_string(),
                }));
                match self.screen {
                    Screen::Order => {
                        self.order = OrderForm {
                            sell: self.order.sell,
                            market: self.order.market,
                            stop: self.order.stop,
                            post_only: self.order.post_only,
                            expires: self.order.expires,
                            ..OrderForm::default()
                        }
                    }
                    Screen::Pool => self.pool = PoolForm::default(),
                    Screen::Fund => self.screen = Screen::Balances,
                    _ => {}
                }
            }
            // COLLECTED, NOT DONE (a state of its own of the plugin's receipt): the transaction is in a block
            // and nothing of what was asked happened. Said as a thing that did not happen, and THE FORM STAYS
            // AS IT WAS TYPED: Enter sends it again.
            Ok(r) if r.state == state::COLLECTED => {
                let count = r.collected.unwrap_or_default();
                self.say(Err(collected_only(count, self.not_done)))
            }
            Ok(r) => self.say(Err(refusal_said(&r.refused.unwrap_or_default()))),
            Err(why) => self.say(Err(why)),
        }
    }

    /// THE ONE QUESTION WAS ANSWERED ([`Ask::AllowAuto`]): whether the person's switch is on now, or why it
    /// could not be asked. Nothing shown changes by a yes but what the plugin then says of the switch: the
    /// rows and the forms follow that. NOT ON (the person said no, now or earlier, or closed the question):
    /// the key stays, and from then on the line that says where the switch is changed stands under it.
    pub fn allowed(&mut self, answer: Result<bool, String>) {
        self.sending = false;
        match answer {
            Ok(true) => {}
            Ok(false) => self.asked_no = true,
            Err(why) => self.say(Err(why)),
        }
    }

    pub fn hint(&self) -> &'static str {
        if self.asking_all.is_some() {
            return "Enter cancel all · Esc keep them";
        }
        match self.screen {
            Screen::Markets => "↑↓ choose · Enter open · 1-4 tabs · q leave",
            Screen::Orders => "↑↓ choose · c cancel · C cancel all · l collect · 1-4 tabs · q leave",
            Screen::Balances => "↑↓ choose · d deposit · w withdraw · 1-4 tabs · q leave",
            Screen::History => "1-4 tabs · q leave",
            Screen::Market => "b buy · s sell · p pool · m margin · Esc markets",
            Screen::Margin => "Esc back",
            Screen::Order => "type · Tab next field · t limit/market/stop · k post only · e expires · Enter send · Esc back",
            Screen::Pool => "e enter · x exit · Enter send · Esc back",
            Screen::Fund => "type · Enter send · Esc back",
        }
    }
}

// ------------------------------------------------------------------ the lines

/// A market's prices, for reading (the page's `prices`).
struct Px {
    bp: u32,
    qp: u32,
    decimals: usize,
}

impl Px {
    fn of(m: &MarketRow) -> Px {
        let mut px = Px {
            bp: m.base.precision,
            qp: m.quote.precision,
            decimals: 5,
        };
        let at = m
            .last
            .as_ref()
            .map(|p| p.value() / px.scale())
            .filter(|v| *v > 0.0)
            .unwrap_or_else(|| px.ratio((m.pool.1, m.pool.0)));
        // (The page's `priceDecimals`: far under 1, as many places as leave four digits that say something.)
        px.decimals = if at >= 100.0 {
            2
        } else if at >= 1.0 {
            3
        } else if at > 0.0 {
            (3 - at.log10().floor() as i32).clamp(5, 18) as usize
        } else {
            5
        };
        px
    }
    fn scale(&self) -> f64 {
        10f64.powi(self.qp as i32 - self.bp as i32)
    }
    /// (quote, base) atoms as quote units per base unit.
    fn ratio(&self, r: (u64, u64)) -> f64 {
        if r.1 == 0 {
            0.0
        } else {
            r.0 as f64 / r.1 as f64 / self.scale()
        }
    }
    fn grid(&self, p: P) -> String {
        fixed(p.0 as f64 * 2f64.powi(p.1) / self.scale(), self.decimals)
    }
    fn text(&self, r: (u64, u64)) -> String {
        fixed(self.ratio(r), self.decimals)
    }
}

/// `base` atoms at a grid price, in quote atoms: rounded up or down.
fn at_price(base: u64, p: P, up: bool) -> u64 {
    let n = base as u128 * p.0 as u128;
    let quote = match p.1 {
        x if x >= 0 => n.checked_shl(x as u32).unwrap_or(u128::MAX),
        x if x <= -127 => 0,
        x => (n + if up { (1u128 << -x) - 1 } else { 0 }) >> -x,
    };
    u64::try_from(quote).unwrap_or(u64::MAX)
}

/// `quote` atoms at a grid price, in base atoms, rounded down (the page's `baseFloor`).
fn base_floor(quote: u64, p: P) -> u64 {
    let (quote, m) = (quote as u128, p.0 as u128);
    let base = match p.1 {
        _ if m == 0 => 0,
        x if x >= 64 => 0,
        x if x >= 0 => quote / (m << x),
        x if x <= -64 => u128::MAX,
        x => (quote << -x) / m,
    };
    u64::try_from(base).unwrap_or(u64::MAX)
}

/// A column of a list: its head, whether it is read from the right (a figure), and its turn to give way in a
/// terminal too narrow for the list (0: never; of the others the highest first).
struct Column(&'static str, bool, u8);

/// A LIST IN A TERMINAL `cols` WIDE (0: not said, nothing gives way). Every column is as wide as its widest
/// cell: no cell is cut and none pushes its row out of line. Where the rows are still wider than the terminal,
/// WHOLE columns give way, the least needed first (the page's own order where it is narrow), and only as many
/// as it takes: an amount is never cut in the middle. The first line is the head, then one line a row behind
/// its mark; and which columns are shown.
fn table(cols: u16, columns: &[Column], rows: &[(&str, Vec<String>)]) -> (Vec<String>, Vec<bool>) {
    let widths: Vec<usize> = columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            let cells = rows.iter().map(|(_, cells)| cells[at].chars().count());
            cells.chain([column.0.chars().count()]).max().unwrap_or(0)
        })
        .collect();
    let mut shown = vec![true; columns.len()];
    let width = |shown: &[bool]| {
        let kept = widths.iter().zip(shown).filter(|(_, shown)| **shown);
        kept.map(|(wide, _)| wide + 2).sum::<usize>()
    };
    while cols != 0 && width(&shown) > cols as usize {
        let lesser = (0..columns.len()).filter(|at| shown[*at] && columns[*at].2 > 0);
        match lesser.max_by_key(|at| columns[*at].2) {
            Some(gives_way) => shown[gives_way] = false,
            None => break,
        }
    }
    let line = |mark: &str, cells: &mut dyn Iterator<Item = &str>| {
        let mut text = mark.to_string();
        for (at, cell) in cells.enumerate().filter(|(at, _)| shown[*at]) {
            let wide = widths[at];
            text += &match columns[at].1 {
                true => format!(
                    "{}{cell:>wide$}",
                    if text.len() == mark.len() { " " } else { "  " }
                ),
                false => format!(
                    "{}{cell:<wide$}",
                    if text.len() == mark.len() { " " } else { "  " }
                ),
            };
        }
        text.trim_end().to_string()
    };
    let head = line(" ", &mut columns.iter().map(|column| column.0));
    let rows = rows
        .iter()
        .map(|(mark, cells)| line(mark, &mut cells.iter().map(String::as_str)));
    ([head].into_iter().chain(rows).collect(), shown)
}

fn field(label: &str, text: &str, unit: &str, front: bool) -> String {
    field_at(label, text, unit, front, 12)
}

/// A field whose label stands in a column `wide` cells wide.
fn field_at(label: &str, text: &str, unit: &str, front: bool, wide: usize) -> String {
    format!(
        "{} {label:<wide$} {}{} {unit}",
        if front { "›" } else { " " },
        text,
        if front { "_" } else { "" }
    )
}

/// THE PERSON'S BALANCES COULD NOT BE READ, said where one of them would be shown: in a person's words, and
/// under them what failed the read, as it came.
fn unread_lines(why: &str, out: &mut Vec<String>) {
    out.push(format!("  {NO_BALANCES}"));
    if !why.is_empty() {
        out.push(format!("  {why}"));
    }
}

/// THE ONE LINE OF `lines` (the screen's, [`lines`]) THAT IS A DETAIL: what failed the read of the person's
/// balances, in the words of whoever failed it (the wallet, the node). It is no word of a person's, and the
/// terminal has no place to fold it away: it is drawn dim, under the line that says it in a person's words.
/// None: the screen has none.
pub fn detail(model: &Model, lines: &[String]) -> Option<usize> {
    let why = model.balances_unread().filter(|why| !why.is_empty())?;
    let said = format!("  {NO_BALANCES}");
    let under = lines.iter().position(|line| *line == said)? + 1;
    (lines.get(under) == Some(&format!("  {why}"))).then_some(under)
}

/// The screen, as lines of text.
pub fn lines(model: &Model) -> Vec<String> {
    let mut out = Vec::new();
    let tab = match model.screen {
        Screen::Orders => 1,
        Screen::Balances | Screen::Fund => 2,
        Screen::History => 3,
        _ => 0,
    };
    let tabs: Vec<String> = TABS
        .iter()
        .enumerate()
        .map(|(at, name)| {
            if at == tab {
                format!("[{name}]")
            } else {
                format!(" {name} ")
            }
        })
        .collect();
    out.push(format!("Exchange   {}", tabs.join(" ")));
    // (The history that may lack the newest is not live either: the same words, the same key.)
    let stale = model.screen == Screen::History && model.history_stale && model.user != 0;
    if !model.not_live.is_empty() || stale {
        out.push(format!("{NOT_LIVE}   r   Refresh"));
    }
    out.push(String::new());
    let mark = |at: usize| if at == model.chosen { "›" } else { " " };
    match model.screen {
        Screen::Markets => {
            let mut rows = Vec::new();
            for (at, m) in model.markets.iter().enumerate() {
                let px = Px::of(m);
                let price = m
                    .last
                    .as_ref()
                    .map(|p| places(&p.text, px.decimals))
                    .unwrap_or_else(|| px.text((m.pool.1, m.pool.0)));
                let today = match (&m.last, m.prev_close) {
                    (Some(last), Some(prev)) => format!(
                        "{:+.2}%",
                        (last.value() / (prev.0 as f64 * 2f64.powi(prev.1)) - 1.0) * 100.0
                    ),
                    _ => "—".to_string(),
                };
                let volume = m
                    .day
                    .map(|d| format!("{} {}", amount(d.0, px.bp, 2), model.label_in(m, &m.base)))
                    .unwrap_or_else(|| "—".into());
                rows.push((mark(at), vec![model.pair(m), price, today, volume]));
            }
            let columns = [
                Column("Market", false, 0),
                Column("Price", true, 0),
                Column("Today", true, 1),
                Column("Volume", true, 2),
            ];
            out.extend(table(model.cols, &columns, &rows).0);
        }
        Screen::Orders => {
            let stops = model.stops_listed();
            if model.user == 0 {
                out.push("  Sign in".into());
            } else if model.orders.is_empty() && stops.is_empty() && model.mine_known {
                out.push("  No open orders".into());
            }
            // (An order's time: the last column, and the first to give way. Its words are then said under the
            // order's row, where the second line of an order the app cancels by itself stands in any case.)
            let (mut rows, mut times) = (Vec::new(), Vec::new());
            for (at, o) in model.orders.iter().enumerate() {
                let Some(m) = model.row(o.market) else {
                    continue;
                };
                let px = Px::of(m);
                let (left, collect) = order_figures(model, m, o);
                let (ends, limit) = o
                    .expires
                    .map_or(("—".to_string(), None), |at| expiry_words(&o.auto, at));
                let cells = vec![
                    model.pair(m),
                    side_word(&o.side).to_string(),
                    px.grid(o.price),
                    left,
                    collect,
                    ends.clone(),
                ];
                rows.push((mark(at), cells));
                times.push((o.expires.map(|_| ends), limit));
            }
            let columns = [
                Column("Market", false, 0),
                Column("Side", false, 1),
                Column("Price", true, 0),
                Column("Amount left", true, 0),
                Column("To collect", true, 0),
                Column("Expires", false, 2),
            ];
            if !rows.is_empty() {
                let (listed, shown) = table(model.cols, &columns, &rows);
                let mut listed = listed.into_iter();
                out.extend(listed.next());
                for (row, (ends, limit)) in listed.zip(times) {
                    out.push(row);
                    let under = [ends.filter(|_| !shown[5]), limit.map(str::to_string)];
                    let under: Vec<String> = under.into_iter().flatten().collect();
                    if !under.is_empty() {
                        out.push(format!("    {}", under.join(" ")));
                    }
                }
            }
            // THE PERSON'S STOPS, under the orders, in a list of their own: the market, the side, the price
            // at which each acts, its amount (base) and its state in the page's words; and under each row
            // what it does or what became of its order ([`stop_says`]). The cursor goes on from the orders.
            let (mut rows, mut says) = (Vec::new(), Vec::new());
            for (at, s) in stops.iter().enumerate() {
                let Some(m) = model.row(s.market) else {
                    continue;
                };
                let px = Px::of(m);
                let price = px.text(s.trigger);
                let state = match s.state.as_str() {
                    "DONE" => "Done",
                    "FAILED" => "Failed",
                    "SENT" => "Sent",
                    _ if !s.here => ON_ANOTHER_DEVICE,
                    _ if !s.watching => "Not watching",
                    // ("Armed" only where its order goes by itself; one that will ask waits, and the line
                    // under it says "asks when the price reaches ...".)
                    "ASK" => "Waiting",
                    _ => "Armed",
                };
                let cells = vec![
                    model.pair(m),
                    if s.sell() { "Stop sell" } else { "Stop buy" }.to_string(),
                    price.clone(),
                    format!(
                        "{} {}",
                        amount(s.amount, px.bp, px.bp),
                        model.label_in(m, &m.base)
                    ),
                    state.to_string(),
                ];
                rows.push((mark(model.orders.len() + at), cells));
                says.push((state, stop_says(s, model.stop_asks_now(s), &price)));
            }
            // (A stop's state: the last column, and the first to give way. It is then said under its row.)
            let columns = [
                Column("Market", false, 0),
                Column("Side", false, 1),
                Column("Price", true, 0),
                Column("Amount", true, 0),
                Column("State", false, 2),
            ];
            if !rows.is_empty() {
                if !model.orders.is_empty() {
                    out.push(String::new());
                }
                let (listed, shown) = table(model.cols, &columns, &rows);
                let mut listed = listed.into_iter();
                out.extend(listed.next());
                for (row, (state, says)) in listed.zip(says) {
                    out.push(row);
                    if !shown[4] {
                        out.push(format!("    {state}"));
                    }
                    out.extend(says.into_iter().map(|line| format!("    {line}")));
                }
            }
            // (The question in the place of the keys: while it is asked, Enter is its own and nothing else acts.)
            if let Some(m) = model.asking_all.and_then(|market| model.row(market)) {
                out.push(String::new());
                out.push(format!("  Cancel all your orders in {}?", model.pair(m)));
                out.push("  Enter   Cancel all".into());
                out.push("  Esc   Keep them".into());
            } else {
                // THE KEYS OF THE ROW CHOSEN. (An order's time has no key: whether the app cancels it then
                // with no key pressed is the person's switch's to say, for every order.)
                let mut keys: Vec<String> = Vec::new();
                if let Some(o) = model.orders.get(model.chosen) {
                    keys.push(if o.auto == "DUE" {
                        "  Enter   Cancel".into()
                    } else {
                        "  c   Cancel".into()
                    });
                    if o.claimable > 0 {
                        keys.push("  l   Collect".into());
                    }
                    if let Some(m) = model.all_of().and_then(|market| model.row(market)) {
                        if model.more_in(m.id) {
                            keys.push(format!("  {MORE_OPEN}"));
                        }
                        keys.push(format!("  C   Cancel all {}", model.pair(m)));
                    }
                } else if let Some(s) = model.stop_chosen() {
                    // Its price is reached and it asks: Enter is the person's own press, and sends its order.
                    if model.stop_asks_now(s) {
                        keys.push(format!("  Enter   {}", side_word(&s.side)));
                    }
                    // (One that waits on another device is cancelled there: the line under its row says so.)
                    if s.waits() && s.here {
                        keys.push("  c   Cancel".into());
                    }
                    // Sent, and what became of it is not known: nothing sends it again; it is put away.
                    if s.unknown && s.here {
                        keys.push("  d   Dismiss".into());
                    }
                }
                // THE ONE QUESTION, where a row asks because the person's switch is off.
                if model.asks_by_switch() {
                    question_lines(model, &mut keys);
                }
                if !keys.is_empty() {
                    out.push(String::new());
                    out.extend(keys);
                }
            }
        }
        Screen::Balances => {
            if model.user == 0 {
                out.push("  Sign in".into());
            } else {
                let mut rows = Vec::new();
                for (at, b) in model.balances.iter().enumerate() {
                    let p = b.token.precision;
                    let wallet = b
                        .wallet
                        .map(|w| amount(w, p, p))
                        .unwrap_or_else(|| "—".into());
                    let cells = vec![
                        model.token_label(&b.token),
                        amount(b.spot, p, p),
                        amount(b.in_orders, p, p),
                        amount(b.claimable, p, p),
                        wallet,
                    ];
                    rows.push((mark(at), cells));
                }
                let columns = [
                    Column("Token", false, 0),
                    Column("Available", true, 0),
                    Column("In orders", true, 1),
                    Column("To collect", true, 0),
                    Column("In wallet", true, 2),
                ];
                out.extend(table(model.cols, &columns, &rows).0);
                if !model.balances.is_empty() {
                    out.push(String::new());
                    out.push("  d   Deposit".into());
                    out.push("  w   Withdraw".into());
                }
            }
        }
        Screen::Fund => {
            let f = &model.fund;
            let name = model.token_label(&f.token);
            out.push(format!(
                "  {} {name}",
                if f.withdraw { "Withdraw" } else { "Deposit" }
            ));
            out.push(field("Amount", &f.amount, &name, true));
            let have = if f.withdraw {
                Some(model.spot(f.token.id))
            } else {
                model
                    .balances
                    .iter()
                    .find(|b| b.token.id == f.token.id)
                    .and_then(|b| b.wallet)
            };
            out.push(format!(
                "  {:<12} {}",
                if f.withdraw { "Available" } else { "In wallet" },
                have.map(|h| format!("{} {name}", amount(h, f.token.precision, f.token.precision)))
                    .unwrap_or_else(|| "—".into())
            ));
            out.push(String::new());
            out.push(format!(
                "  Enter   {}",
                if f.withdraw { "Withdraw" } else { "Deposit" }
            ));
        }
        Screen::History => {
            // FIRST the person's orders that rest: of each, what still rests and what is ready to collect,
            // and nothing else (what an order paid before is in its "Order paid out" lines below, which
            // name it by its number). Below, the lines kept, newest first.
            let resting: Vec<(&MarketRow, &OrderRow)> = model
                .orders
                .iter()
                .filter_map(|o| model.row(o.market).map(|m| (m, o)))
                .collect();
            if model.user == 0 {
                out.push("  Sign in".into());
            } else if model.history.is_empty()
                && resting.is_empty()
                && model.history_known
                && !model.history_stale
            {
                // (Said of an answer that had no lines and was current, and of nothing else.)
                out.push("  No history yet".into());
            }
            if !resting.is_empty() {
                let mut rows = Vec::new();
                for (m, o) in &resting {
                    let (left, collect) = order_figures(model, m, o);
                    let cells = vec![
                        format!("{} #{}", model.pair(m), o.id),
                        side_word(&o.side).to_string(),
                        Px::of(m).grid(o.price),
                        left,
                        if o.claimable > 0 {
                            collect
                        } else {
                            "—".into()
                        },
                    ];
                    rows.push((" ", cells));
                }
                let columns = [
                    Column("Open order", false, 0),
                    Column("Side", false, 2),
                    Column("Price", true, 1),
                    Column("Amount left", true, 0),
                    Column("To collect", true, 0),
                ];
                out.extend(table(model.cols, &columns, &rows).0);
                if !model.history.is_empty() {
                    out.push(String::new());
                }
            }
            let mut rows = Vec::new();
            for e in &model.history {
                let token = model.token(e.token);
                let market = e.market.and_then(|id| model.row(id));
                let pair = market.map(|m| model.pair(m)).unwrap_or_default();
                let one = |sign: &str, atoms: u64, token: &Token| {
                    format!(
                        "{sign}{} {}",
                        amount(atoms, token.precision, token.precision),
                        // (A token of the line's market goes by its name there.)
                        market
                            .map_or_else(|| model.token_label(token), |m| model.label_in(m, token))
                    )
                };
                // (A payout, a pool entered or left: what was paid of each token of the market, the second on
                // a line of its own under the first; an entry paid it out of the exchange balance. Any other
                // line: what it moved.)
                let sign = if e.incoming { "+" } else { "−" };
                let paid_back = repaid_alone(e);
                let mut signed = match (paid_back, e.what.as_str(), market) {
                    // (All that the order gave back went to the loan: the line's amount is what was paid
                    // back, of the loan's token, out of the account.)
                    (Some((repaid, loan)), _, _) => vec![one("−", repaid, &model.token(loan))],
                    // (A forced cover: what the exchange sold of the collateral, out of the account. It sold
                    // base where base was sold, and quote where base was bought back.)
                    (None, "FORCED_COVER", Some(m)) => {
                        let (sold, token) = match e.side.as_deref() {
                            Some("SELL") => (e.base, &m.base),
                            _ => (e.quote, &m.quote),
                        };
                        vec![one("−", sold.unwrap_or_default(), token)]
                    }
                    (None, "PAYOUT" | "ENTER" | "EXIT", Some(m)) => {
                        [(e.base, &m.base), (e.quote, &m.quote)]
                            .into_iter()
                            .filter_map(|(paid, token)| paid.map(|atoms| one(sign, atoms, token)))
                            .collect::<Vec<_>>()
                    }
                    _ => vec![one(sign, e.amount, &token)],
                }
                .into_iter();
                // THE PERSON'S PRICE is the average of all the action traded, by the one text function: never
                // the market's last price, never one level's. A line that is no trade has none.
                let price = market
                    .zip(e.avg)
                    .map(|(m, avg)| Px::of(m).text(avg))
                    .unwrap_or_else(|| "—".into());
                let first = signed.next().unwrap_or_default();
                rows.push((
                    " ",
                    vec![short_stamp(e.time), line_word(e), pair, first, price],
                ));
                for more in signed {
                    let empty = String::new;
                    rows.push((" ", vec![empty(), empty(), empty(), more, empty()]));
                }
                // A LINE OF THE MARGIN ACCOUNT says, each on a line of its own under it, what the action
                // borrowed and paid back of the loan, and how much of what it paid was interest, in the loan's
                // token. (A loan's own line has what was borrowed as its amount, and the line of a payment
                // alone what was paid back.)
                if let Some(loan) = e.loan_token.map(|id| model.token(id)) {
                    let borrowed = e.borrowed.filter(|_| e.what != "BORROW");
                    let repaid = e.repaid.filter(|_| paid_back.is_none());
                    for (word, atoms) in [
                        (BORROWED, borrowed),
                        (REPAID, repaid),
                        (INTEREST_IN_IT, e.interest),
                    ] {
                        if let Some(atoms) = atoms.filter(|atoms| *atoms > 0) {
                            let empty = String::new;
                            let figure = one("", atoms, &loan);
                            rows.push((
                                " ",
                                vec![empty(), word.to_string(), empty(), figure, empty()],
                            ));
                        }
                    }
                }
                // A FORCED COVER'S CHARGE, on a line of its own, in the token it was taken in (the one sold).
                // (Only a forced cover's line names the token of its charge.)
                if let Some((charge, of)) = e.fee.zip(e.fee_token) {
                    let empty = String::new;
                    let figure = one("", charge, &model.token(of));
                    rows.push((
                        " ",
                        vec![empty(), CHARGE.to_string(), empty(), figure, empty()],
                    ));
                }
            }
            let columns = [
                Column("Time", false, 1),
                Column("What", false, 0),
                Column("Market", false, 2),
                Column("Amount", true, 0),
                Column("Price", true, 3),
            ];
            if !rows.is_empty() {
                out.extend(table(model.cols, &columns, &rows).0);
            }
        }
        Screen::Market | Screen::Order | Screen::Pool | Screen::Margin => match model.shown() {
            None => out.push(if model.failed {
                String::new()
            } else {
                "  …".into()
            }),
            Some(m) => match model.screen {
                Screen::Market => market_lines(model, m, &mut out),
                Screen::Order => order_lines(model, m, &mut out),
                Screen::Margin => margin_lines(model, m, &mut out),
                _ => pool_lines(model, m, &mut out),
            },
        },
    }
    if let Some((screen, why)) = model
        .unread
        .iter()
        .find(|(screen, _)| *screen == model.screen)
        .filter(|_| model.user != 0)
    {
        out.push(String::new());
        if *screen == Screen::History {
            // THE HISTORY THAT COULD NOT BE READ, whatever failed the read: marked as a picture that is not
            // live is, two words and the key that asks again, and never as an empty one. What the node said
            // is not printed: it is no word of a person's, and the terminal has no place for details. (With
            // "Not live" above, the key is said there.)
            out.push(format!(
                "  {NOT_AVAILABLE}{}",
                if model.not_live.is_empty() && !model.history_stale {
                    "   r   Refresh"
                } else {
                    ""
                }
            ));
        } else if *screen == Screen::Balances {
            unread_lines(why, &mut out);
        } else {
            out.push(format!("  {why}"));
        }
    }
    // (Enter waits for the form's reading: the sign of an answer that is still out.)
    if model.waiting {
        out.push(String::new());
        out.push("  …".into());
    }
    // (Where there is a message it is the screen's last line: the terminal draws it as one.)
    if !model.message.is_empty() {
        out.push(String::new());
        out.push(format!("  {}", model.message));
    }
    out
}

fn market_lines(model: &Model, m: &OpenMarket, out: &mut Vec<String>) {
    let px = Px::of(&m.row);
    let (base, quote) = (
        model.label_in(&m.row, &m.row.base),
        model.label_in(&m.row, &m.row.quote),
    );
    out.push(format!("  {}", model.pair(&m.row)));
    let last = m
        .row
        .last
        .as_ref()
        .map(|p| places(&p.text, px.decimals))
        .unwrap_or_else(|| "—".into());
    let mut top = format!("  Price {last} {quote}");
    if let (Some(high), Some(low), Some(day)) = (&m.high, &m.low, m.row.day) {
        top += &format!(
            "   High {}   Low {}   Volume {} {base}",
            places(high, px.decimals),
            places(low, px.decimals),
            amount(day.0, px.bp, 2)
        );
    }
    out.push(top);
    out.push(String::new());
    out.push(format!("  Order book {:>14} {:>18}", "Price", "Amount"));
    // Sellers above (the best nearest the middle), buyers below. THE PAGE'S UNIT, the base, on both sides: an
    // ask's remaining is base; a bid's is quote, said as what it buys at its price (the page's `levelBase`).
    let asks: Vec<&(String, P, u64)> = m
        .book
        .iter()
        .filter(|l| l.0 == "SELL")
        .take(BOOK_ROWS)
        .collect();
    let bids: Vec<&(String, P, u64)> = m
        .book
        .iter()
        .filter(|l| l.0 == "BUY")
        .take(BOOK_ROWS)
        .collect();
    out.push("  Sellers".into());
    for l in asks.iter().rev() {
        out.push(format!(
            "             {:>14} {:>18}",
            px.grid(l.1),
            format!("{} {base}", amount(l.2, px.bp, px.bp))
        ));
    }
    out.push("  Buyers".into());
    for l in &bids {
        out.push(format!(
            "             {:>14} {:>18}",
            px.grid(l.1),
            format!("{} {base}", amount(base_floor(l.2, l.1), px.bp, px.bp))
        ));
    }
    if m.book.is_empty() {
        out.push("  No orders".into());
    }
    out.push(String::new());
    out.push("  Trades".into());
    if m.trades.is_empty() {
        out.push("  No trades yet".into());
    }
    for (side, b, at, time, cover) in &m.trades {
        let row = format!(
            "    {}  {:<4} {:>14} {:>18}",
            clock(*time),
            side_word(side),
            places(at, px.decimals),
            amount(*b, px.bp, px.bp)
        );
        // (A forced cover is a row of the tape, said in the history's own words for it.)
        out.push(if *cover {
            format!("{row}  {FORCED_COVER}")
        } else {
            row
        });
    }
    out.push(String::new());
    out.push("  b   Buy".into());
    out.push("  s   Sell".into());
    out.push("  p   Pool".into());
    out.push(format!("  m   {MARGIN}"));
}

/// THE PERSON'S MARGIN ACCOUNT OF THE MARKET, the figures a trader watches and no other: what is borrowed, of
/// which token (by its name in this market), what a day of it costs, the collateral, the margin level (with
/// what a loan must have, where the level is under it), and THE FORCED-COVER PRICE: the price at which a
/// first part of the collateral would be sold for the loan, as the plugin says it, and the same a day on.
/// Both are written with "≈": the price is of the market's slow average and moves as others borrow or pay
/// back. Where the plugin says none (no price brings a cover), no line is drawn; nothing here works one out.
/// How the exchange files a loan is not shown.
fn margin_lines(model: &Model, m: &OpenMarket, out: &mut Vec<String>) {
    out.push(format!("  {}   {MARGIN}", model.pair(&m.row)));
    if model.user == 0 {
        out.push("  Sign in".into());
        return;
    }
    // (Another market's account, still held from before, is not this market's.)
    let Some(p) = model.position.as_ref().filter(|p| p.market == m.row.id) else {
        // (An account that could not be read is said so: never nothing, and never an empty one.)
        match model.balances_unread() {
            Some(why) => unread_lines(why, out),
            None => out.push("  …".into()),
        }
        return;
    };
    let said = |atoms: u64, token: &Token| {
        format!(
            "{} {}",
            amount(atoms, token.precision, token.precision),
            model.label_in(&m.row, token)
        )
    };
    let owed = p.owes.as_ref().map(|o| {
        let token = match o.token == m.row.base.id {
            true => &m.row.base,
            false => &m.row.quote,
        };
        (o, token)
    });
    match owed {
        None => out.push(format!("  {NOTHING_BORROWED}")),
        Some((o, token)) => {
            out.push(format!("  {BORROWED:<14} {}", said(o.amount, token)));
            out.push(format!(
                "  {INTEREST:<14} {} {A_DAY}",
                said(o.interest_day, token)
            ));
        }
    }
    let held: Vec<String> = [(p.held.0, &m.row.base), (p.held.1, &m.row.quote)]
        .into_iter()
        .filter(|(atoms, _)| *atoms > 0)
        .map(|(atoms, token)| said(atoms, token))
        .collect();
    out.push(format!(
        "  {COLLATERAL:<14} {}",
        match held.is_empty() {
            true => "—".to_string(),
            false => held.join(" + "),
        }
    ));
    if let Some((o, _)) = owed {
        let under = match o.near {
            true => format!("   {NEAR_LIQ}"),
            false => model
                .needed
                .filter(|_| !o.holds)
                .map(|needed| format!("   {UNDER} {}", times(needed)))
                .unwrap_or_default(),
        };
        out.push(format!("  {MARGIN_LEVEL:<14} {}{under}", times(o.level)));
        if let Some(at) = o.at {
            let px = Px::of(&m.row);
            let later = o
                .in_a_day
                .map(|later| format!("   {ABOUT} {} {IN_A_DAY}", px.text(later)))
                .unwrap_or_default();
            out.push(format!("  {LIQ_PRICE:<14} {ABOUT} {}{later}", px.text(at)));
        }
        match o.profit {
            None => out.push(format!("  {PROFIT_LOSS:<14} —")),
            Some((won, loss, ppm)) => {
                let (shape, sign) = match loss {
                    true => ("▼", "−"),
                    false => ("▲", "+"),
                };
                out.push(format!(
                    "  {PROFIT_LOSS:<14} {shape} {sign}{}   {}",
                    said(won, &m.row.quote),
                    share(ppm, loss)
                ));
                out.push(format!("  {:<14} {PROFIT_COUNTS}", ""));
            }
        }
    }
}

/// Why the order in the form is refused, in a person's words (the page's, components/form.tsx); none: it is
/// not. An amount that is too small is said with WHAT IS ENOUGH: a limit order's minimum at its price (one
/// grid position, in base); a market order's least, which is of what it hands over with its fee, in the
/// token it pays with (a sell: base; a buy: quote).
fn refused_words(model: &Model, m: &OpenMarket, q: &Quoted) -> Option<String> {
    // (A reading that could not be had says nothing of the order: the words for what could not be read.)
    if q.unread.is_some() {
        return Some(NO_BALANCES.to_string());
    }
    let why = q.refused.as_deref()?;
    let (f, px) = (&model.order, Px::of(&m.row));
    Some(match (why, f.market, f.sell) {
        ("order too small", true, true) => format!(
            "Minimum {} {}",
            amount(q.least_take, px.bp, px.bp),
            model.label_in(&m.row, &m.row.base)
        ),
        ("order too small", true, false) => format!(
            "Minimum {} {}",
            amount(q.least_take, px.qp, px.qp),
            model.label_in(&m.row, &m.row.quote)
        ),
        ("order too small", false, _) if q.minimum > 0 => format!(
            "Minimum {} {} at this price",
            amount(q.minimum, px.bp, px.bp),
            model.label_in(&m.row, &m.row.base)
        ),
        _ => words(why),
    })
}

/// THE ONE QUESTION's key; and under it, once an ask from this view was answered no, where the switch is
/// changed (the host may answer every later ask with no question: the key alone would then do nothing a
/// person can see).
fn question_lines(model: &Model, out: &mut Vec<String>) {
    out.push(format!("  b   {SEND_WITHOUT_ASKING}"));
    if model.asked_no {
        out.push(format!("      {CHANGE_WITH}"));
    }
}

/// WHAT A STOP'S ROW SAYS UNDER IT, a line each (the page's `stopSentWords`, then `stopWords`). `asks_now`: it
/// is this device's, it asks and its price is reached; `price`: its trigger, for reading.
/// - It asks and its price is reached: the question, whose key stands under the list; and, where the
///   exchange took its order AS A COLLECTION ONLY, from how many and that the order was not placed (the same
///   key sends it again).
/// - It is SENT: from another device, that and no more (only the device that sent it can say what became of
///   it); in a block and no more known, submitted, or that the result could not be read; no answer came, that
///   it may have gone through. Never a word of a thing sold or bought. Nothing while its order is still out.
/// - It waits: what it does when its price is reached, and while what. ON ANOTHER DEVICE: that, and under it
///   where it is cancelled ([`CANCEL_ON_ITS_DEVICE`]): this device has no key for it.
/// - Done, failed: its state says it all.
fn stop_says(s: &StopRow, asks_now: bool, price: &str) -> Vec<String> {
    if asks_now {
        let collected = s.collected.map(|count| collected_only(count, NOT_PLACED));
        return [Some(reached_words(s.sell()).to_string()), collected]
            .into_iter()
            .flatten()
            .collect();
    }
    if s.state == "SENT" {
        let said = match (s.here, s.sent_in_block, s.unread, s.unknown) {
            (false, ..) => Some(ON_ANOTHER_DEVICE),
            (true, true, true, _) => Some(RESULT_UNREAD),
            (true, true, false, _) => Some(ORDER_SUBMITTED),
            (true, false, _, true) => Some(RESULT_NOT_KNOWN),
            (true, false, _, false) => None,
        };
        return said.map(str::to_string).into_iter().collect();
    }
    let does = stop_words(s.sell(), &s.state, s.here, price).map(|(says, limit)| match limit {
        Some(limit) => format!("{says} {limit}"),
        None => says,
    });
    let there = (s.waits() && !s.here).then(|| CANCEL_ON_ITS_DEVICE.to_string());
    does.into_iter().chain(there).collect()
}

/// A STOP'S WORST PRICE ON THE WRONG SIDE OF ITS TRIGGER: its order goes when the price is at its trigger or
/// past it, and would then never trade. A sell stop's worst price is at or under its trigger, a buy stop's
/// at or over. Each: quote, base.
fn worst_misplaced(sell: bool, trigger: (u64, u64), worst: (u64, u64)) -> Option<&'static str> {
    let (worst, trigger) = (
        worst.0 as u128 * trigger.1 as u128,
        trigger.0 as u128 * worst.1 as u128,
    );
    match sell {
        true if worst > trigger => Some("Worst price above the trigger price"),
        false if worst < trigger => Some("Worst price under the trigger price"),
        _ => None,
    }
}

/// Why the stop in the form is not placed, in a person's words; none: it is. `amount`: base atoms.
fn stop_refused(signed_in: bool, amount: u64, f: &OrderForm) -> Option<&'static str> {
    match (&f.trigger_parsed, &f.parsed) {
        _ if !signed_in => Some("Sign in"),
        _ if amount == 0 => Some("Enter an amount"),
        (None, _) => Some("Enter a trigger price"),
        (_, None) => Some("Enter a worst price"),
        (Some(trigger), Some(worst)) => worst_misplaced(f.sell, trigger.limit, worst.limit),
    }
}

/// WHAT THE STOP IN THE FORM WILL DO, once its trigger price is read: the line its row will say (it sells, or
/// buys, when the price reaches its trigger, while Exchange is open on this device; with the person's switch
/// off, it asks then).
///
/// THE PRICE IS ALREADY PAST THE TRIGGER, in a market whose picture is live: the stop is looked at as soon as
/// it is placed, and the form says so before the press. Switch on: its order goes at once, never worse than
/// the worst price typed. Switch off: its row asks at once, and the form names that row's own words.
fn stop_form_says(model: &Model, m: &OpenMarket, f: &OrderForm) -> Option<String> {
    let trigger = f.trigger_parsed.as_ref()?;
    let px = Px::of(&m.row);
    let on = model.auto_permission == Some(true);
    let does = if f.sell { "sells" } else { "buys" };
    let live = !model.not_live.contains(&Slot::Market);
    if live && stop_reached(m.row.pool, f.sell, trigger.limit) {
        return Some(match (on, &f.parsed) {
            (true, Some(worst)) => format!(
                "{ALREADY_REACHED}: {does} at once, at {} or better",
                px.text(worst.limit)
            ),
            (true, None) => format!("{ALREADY_REACHED}: {does} at once"),
            (false, _) => format!(
                "{ALREADY_REACHED}: {does} when you press Enter on \"{}\"",
                reached_words(f.sell)
            ),
        });
    }
    let state = if on { "ARMED" } else { "ASK" };
    let (says, limit) = stop_words(f.sell, state, true, &px.text(trigger.limit))?;
    Some(match limit {
        Some(limit) => format!("{says} {limit}"),
        None => says,
    })
}

fn order_lines(model: &Model, m: &OpenMarket, out: &mut Vec<String>) {
    let px = Px::of(&m.row);
    let (base, quote) = (
        model.label_in(&m.row, &m.row.base),
        model.label_in(&m.row, &m.row.quote),
    );
    let f = &model.order;
    out.push(format!(
        "  {} {base}   {}   {}",
        if f.sell { "Sell" } else { "Buy" },
        match (f.market, f.stop) {
            (false, false) => "[Limit]  Market   Stop ",
            (true, _) => " Limit  [Market]  Stop ",
            (false, true) => " Limit   Market  [Stop]",
        },
        match (f.market || f.stop, f.post_only) {
            (true, _) => "",
            (false, true) => "Post only",
            (false, false) => "Standard",
        }
    ));
    // (A stop's labels are a letter wider: its lines stand in one column all the same.)
    let wide = if f.stop { 13 } else { 12 };
    out.push(field_at("Amount", &f.amount, &base, f.field == 0, wide));
    if f.stop {
        out.push(field_at(
            "Trigger price",
            &f.trigger,
            &quote,
            f.field == 1,
            wide,
        ));
        out.push(field_at(
            "Worst price",
            &f.price,
            &quote,
            f.field == 2,
            wide,
        ));
    } else {
        out.push(field(
            if f.market { "Worst price" } else { "Price" },
            &f.price,
            &quote,
            f.field == 1,
        ));
    }
    let have = if f.sell {
        model.spot(m.row.base.id)
    } else {
        model.spot(m.row.quote.id)
    };
    // (A balance that could not be read is no figure: said so under it, once, and not again by the reading.)
    let unread = model.balances_unread();
    let have = match (model.user == 0 || unread.is_some(), f.sell) {
        (true, _) => "—".to_string(),
        (_, true) => format!("{} {base}", amount(have, px.bp, px.bp)),
        (_, false) => format!("{} {quote}", amount(have, px.qp, px.qp)),
    };
    out.push(format!("  {:<wide$} {have}", "Available"));
    if let Some(why) = unread {
        unread_lines(why, out);
    }
    if f.stop {
        // What the stop will do, in the words its row will say; and a worst price that could never trade
        // when the stop is reached, said before the press (Enter says it too, and places nothing).
        if let Some(says) = stop_form_says(model, m, f) {
            out.push(format!("  {says}"));
        }
        let (trigger, worst) = (f.trigger_parsed.as_ref(), f.parsed.as_ref());
        let misplaced = trigger
            .zip(worst)
            .and_then(|(trigger, worst)| worst_misplaced(f.sell, trigger.limit, worst.limit));
        if let Some(why) = misplaced {
            out.push(format!("  {why}"));
        }
    }
    if let Some(p) = f.parsed.as_ref().filter(|_| !f.market && !f.stop) {
        out.push(format!("  {:<12} {}", "Rests at", p.shown));
    }
    if !f.market && !f.stop {
        let (seconds, label) = EXPIRES[f.expires];
        out.push(format!("  {:<12} {label}", "Expires"));
        if seconds != 0 {
            // What the app does at that time is the person's switch's to say: it cancels the order with no
            // key pressed (while what), or the order's row asks then.
            let auto = match model.auto_permission {
                Some(true) => "ARMED",
                _ => "ASK",
            };
            let (says, limit) = expiry_words(auto, model.now + seconds);
            let says = match limit {
                Some(limit) => format!("{says} {limit}"),
                None => says,
            };
            out.push(format!("  {:<12} {says}", ""));
        }
    }
    // (A stop has no reading. One that came late for the order typed before is not a stop's.)
    if let Some(q) = f.quoted.as_ref().filter(|q| q.unread.is_none() && !f.stop) {
        // What trades now, and what the part that waits would trade for at its price
        // (the page's sum: a buy pays it rounded up and the fee, a sell gets it rounded down).
        let waits = q.rests_at.map_or(0, |p| at_price(q.rests, p, !f.sell));
        let sum = if f.sell {
            q.quote.saturating_add(waits)
        } else {
            q.quote.saturating_add(q.fee).saturating_add(waits)
        };
        if sum > 0 {
            out.push(format!(
                "  {:<12} {}{} {quote}",
                if f.sell { "You get" } else { "You pay" },
                if f.market { "≈ " } else { "" },
                amount(sum, px.qp, px.qp)
            ));
        }
        if q.fee > 0 {
            out.push(format!(
                "  {:<12} {}",
                "Fee",
                if f.sell {
                    format!("{} {base}", amount(q.fee, px.bp, px.bp))
                } else {
                    format!("{} {quote}", amount(q.fee, px.qp, px.qp))
                }
            ));
        }
        if q.returned > 0 {
            out.push(format!(
                "  {:<12} {} {base}",
                "Returned",
                amount(q.returned, px.bp, px.bp)
            ));
        }
        if let Some(why) = refused_words(model, m, q) {
            out.push(format!("  {why}"));
        }
    }
    out.push(String::new());
    out.push(format!(
        "  Enter   {}",
        match (f.stop, f.sell) {
            (true, _) => "Place stop",
            (false, true) => "Sell",
            (false, false) => "Buy",
        }
    ));
    // (The kind `t` goes to next: a limit order, a market order, a stop, round.)
    out.push(format!(
        "  t   {}",
        match (f.market, f.stop) {
            (false, false) => "Market",
            (true, _) => "Stop",
            (false, true) => "Limit",
        }
    ));
    if !f.market && !f.stop {
        out.push(format!(
            "  k   {}",
            if f.post_only { "Standard" } else { "Post only" }
        ));
        out.push(format!(
            "  e   Expires: {}",
            EXPIRES[(f.expires + 1) % EXPIRES.len()].1
        ));
    }
    // THE ONE QUESTION, beside the stop it is about, while the person's switch is off.
    if f.stop && model.switch_off() {
        question_lines(model, out);
    }
}

fn pool_lines(model: &Model, m: &OpenMarket, out: &mut Vec<String>) {
    let px = Px::of(&m.row);
    let (base, quote) = (
        model.label_in(&m.row, &m.row.base),
        model.label_in(&m.row, &m.row.quote),
    );
    let f = &model.pool;
    out.push(format!("  {}   Pool", model.pair(&m.row)));
    out.push(format!(
        "  {:<12} {} {base} + {} {quote}",
        "Pool size",
        amount(m.row.pool.0 + m.fees.0, px.bp, px.bp),
        amount(m.row.pool.1 + m.fees.1, px.qp, px.qp)
    ));
    let mine = model.spot(m.row.share_token);
    let unread = model.balances_unread();
    out.push(format!(
        "  {:<12} {}",
        "Your shares",
        if model.user == 0 || unread.is_some() {
            "—".to_string()
        } else {
            grouped(&mine.to_string())
        }
    ));
    if let Some(why) = unread {
        unread_lines(why, out);
    }
    if mine > 0 && m.shares > 0 {
        let part = |all: u64| ((all as u128) * (mine as u128) / (m.shares as u128)) as u64;
        out.push(format!(
            "  {:<12} {} {base} + {} {quote}",
            "Your part",
            amount(part(m.row.pool.0 + m.fees.0), px.bp, px.bp),
            amount(part(m.row.pool.1 + m.fees.1), px.qp, px.qp)
        ));
    }
    out.push(String::new());
    if f.entering {
        out.push("  Enter pool".into());
        out.push(field("Amount", &f.base, &base, f.field == 0));
        out.push(field("Amount", &f.quote, &quote, f.field == 1));
        if let Some(e) = f.entered.as_ref().filter(|e| e.unread.is_none()) {
            out.push(format!(
                "  {:<12} {}",
                "Shares",
                grouped(&e.shares.to_string())
            ));
            if e.returned != (0, 0) {
                out.push(format!(
                    "  {:<12} {} {base} + {} {quote}",
                    "Returned",
                    amount(e.returned.0, px.bp, px.bp),
                    amount(e.returned.1, px.qp, px.qp)
                ));
            }
            if let Some(why) = &e.refused {
                out.push(format!("  {}", words(why)));
            }
        }
        out.push(String::new());
        out.push("  Enter   Enter pool".into());
    } else if f.leaving {
        out.push("  Exit pool".into());
        out.push(field("Shares", &f.shares, "", true));
        let shares = atoms(&f.shares, 0);
        if shares > 0 && m.shares > 0 {
            let part = |all: u64| {
                ((all as u128) * (shares.min(m.shares) as u128) / (m.shares as u128)) as u64
            };
            out.push(format!(
                "  {:<12} {} {base} + {} {quote}",
                "You receive",
                amount(part(m.row.pool.0 + m.fees.0), px.bp, px.bp),
                amount(part(m.row.pool.1 + m.fees.1), px.qp, px.qp)
            ));
        }
        out.push(String::new());
        out.push("  Enter   Exit pool".into());
    } else {
        out.push("  e   Enter pool".into());
        out.push("  x   Exit pool".into());
    }
}
