//! What the psi view shows and does, apart from the terminal: the answers
//! of its live queries as they come, the clock, the keys, and the lines.
//!
//! EVERYTHING SHOWN COMES FROM THE LIVE QUERIES ([`Model::public`],
//! [`Model::mine`]; and, while an amount stands typed for a pool, what the
//! plugin says it would buy, [`Model::quoted`]). After a payment, a claim
//! or a redemption the view asks nothing again: the plugin answers the
//! open queries anew (first as not yet confirmed, where the chain has yet
//! to say), and that is drawn.
//!
//! THE VIEW HAS THE CLOCK AND DOES NO CALENDAR. The plugin says which
//! closing and which day are open at the time the view names, and when
//! each is over; the view sets those times against its clock, counts down
//! to them, and asks again with a later time when one has passed
//! ([`Model::ask_again`]).

use crate::queries::{btc_quote, mine, public, quote, supply};
use psibase_client_plugin::live::Live;

pub const UPDATED: &str = "psi was updated: open it again.";
/// Said when the wallet has to ask the person before something is sent.
pub const APPROVE_FIRST: &str = "Approve it in your wallet, then send it here again.";
/// Under the title, only while changes made elsewhere do not arrive by
/// themselves.
pub const NOT_FOLLOWED: &str =
    "Not updating by itself right now. It refreshes when you open this view or do something.";
pub const NOT_STARTED: &str = "psi has not been started on this network.";
pub const SIGN_IN: &str = "Sign in to pay in and to see what is yours.";

pub const MOVE: &str = "↑↓ move   Esc leave";
/// How often what the budget lines are due is asked about again, in
/// seconds, while the plugin is sent the chain's events (asking then
/// reads nothing of the node).
pub const DUE_EVERY: u64 = 15;

/// One pool of the open closing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pool {
    pub term: u8,
    pub paid: u64,
    /// The bonds it sells, and how many of them rolled over into it.
    pub bonds: u64,
    pub carried: u64,
    /// Psi a bond, rounded down; 0 with `price_tiny`: something, and
    /// less than the smallest unit.
    pub price: u64,
    pub price_tiny: bool,
    /// What a bond earns a year, in hundredths of a percent; with
    /// `yearly_at_least`: the most the plugin says, and it earns that or more.
    pub yearly: Option<u64>,
    pub yearly_at_least: bool,
    pub matures_at: u64,
}

/// The day's btc pool.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Today {
    pub day: u32,
    pub btc: u64,
    /// The psi it sells, and how much of it rolled over into it.
    pub psi: u64,
    pub carried: u64,
    /// Btc a psi, rounded down; 0 with `price_tiny`: something, and less
    /// than the smallest unit.
    pub price: u64,
    pub price_tiny: bool,
    pub ends_at: u64,
}

/// What is open at the time the view asked about.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Open {
    pub closing: u32,
    pub closes_at: u64,
    pub pools: Vec<Pool>,
    pub today: Option<Today>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub id: u8,
    pub beneficiary: String,
    pub rate: u64,
    pub due: u64,
}

/// What everybody sees, as last answered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Public {
    pub token: u32,
    pub btc: u32,
    /// The seconds from one closing to the next.
    pub period: u64,
    pub precision: u8,
    pub btc_precision: u8,
    pub reserves: u64,
    pub owed: u64,
    pub minted: u64,
    pub open: Option<Open>,
    pub lines: Vec<Line>,
    /// What falls due, as the plugin says it of the time asked about: the
    /// bonds that have matured and are not redeemed, those still to
    /// mature, and of those the first: when, and how many.
    pub matured: u64,
    pub coming: u64,
    pub next: Option<(u64, u64)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bid {
    pub closing: u32,
    pub term: u8,
    pub paid: u64,
    pub bonds: u64,
    pub closes_at: u64,
    pub matures_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BtcBid {
    pub day: u32,
    pub paid: u64,
    pub psi: u64,
    pub ends_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bond {
    pub maturity: u32,
    pub token: u32,
    pub name: String,
    pub matures_at: u64,
    pub amount: u64,
}

/// The person's own, as last answered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mine {
    pub account: String,
    pub bids: Vec<Bid>,
    pub more_bids: bool,
    pub btc_bids: Vec<BtcBid>,
    pub more_btc_bids: bool,
    /// (token, amount); none: the wallet has not said yet.
    pub held: Option<Vec<(u32, u64)>>,
    pub held_failed: String,
    pub bonds: Option<Vec<Bond>>,
    pub more_bonds: bool,
}

/// The payment the view asks the plugin about: the amount typed for the
/// pool pointed at, at the time the public query is open for (so both are
/// of the same closing and the same day).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked {
    /// The term of the bond pool; none: the day's btc pool.
    pub term: Option<u8>,
    pub amount: u64,
    pub at: u64,
}

/// What the plugin says the payment asked about would come to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quote {
    /// Psi into a bond pool of this closing.
    Bonds {
        closing: u32,
        room: u64,
        fits: bool,
        price: u64,
        price_tiny: bool,
        yearly: Option<u64>,
        yearly_at_least: bool,
        bonds: u64,
    },
    /// Btc into this day's pool.
    Psi {
        day: u32,
        price: u64,
        price_tiny: bool,
        psi: u64,
    },
}

/// A line that can be pointed at: what a key then acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The open closing's pool of this term.
    Pool(u8),
    /// The day's btc pool.
    Today,
    /// What the person holds at psi of this token (psi or btc).
    Held(u32),
    /// The person's tokens of the bond that matures at this closing.
    Bond(u32),
    /// The person's payment into the pool of this closing and term.
    Bid(u32, u8),
    /// The person's payment into this day's pool.
    BtcBid(u32),
    /// A budget line.
    Line(u8),
}

/// What the view asks its plugin to do. Amounts are whole numbers of the
/// token's smallest unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Bid { term: u8, amount: u64 },
    BidBtc { amount: u64 },
    Claim { closing: u32, term: u8 },
    Redeem { closing: u32, term: u8 },
    RedeemBonds { maturity: u32, amount: u64 },
    ClaimDay { day: u32 },
    PayLine { id: u8 },
    TakeOut { token: u32, amount: u64 },
    Leave,
}

/// Why something asked was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The wallet has to ask the person first.
    NeedsUser,
    /// In the plugin's (or the chain's) words.
    Words(String),
}

/// How a piece of a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Head,
    Dim,
    Bold,
    Good,
    Bad,
    /// What a person must not miss and is no fault: the test calendar.
    Warn,
    /// An account's name: the one style kept for names.
    Name,
}

/// A line of the screen: its pieces, and the key that pointing at it
/// presses.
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

/// THE ONE PLACE an account's name is written in this view: `@name`,
/// whole, in the style kept for names. Never applied to text somebody
/// else wrote.
pub fn account(name: &str) -> (Kind, String) {
    (Kind::Name, format!("@{name}"))
}

/// An amount as its token writes it: every decimal place, the whole part
/// in groups of three.
pub fn amount(units: u64, places: u8) -> String {
    let one = 10u64.saturating_pow(u32::from(places));
    let whole = (units / one).to_string();
    let mut text = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    if places > 0 {
        text.push_str(&format!(
            ".{:0width$}",
            units % one,
            width = usize::from(places)
        ));
    }
    text
}

/// A part's share of a whole, to a tenth of a percent, rounded down:
/// `98.5%`. A part that is something and under a tenth says so; "none"
/// where the whole is nothing. (As the page says it.)
pub fn share(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "none".to_string();
    }
    let tenths = u128::from(part) * 1000 / u128::from(whole);
    match (part > 0, tenths) {
        (true, 0) => "<0.1%".to_string(),
        _ => format!("{}.{}%", tenths / 10, tenths % 10),
    }
}

/// What a person typed as an amount of a token with `places` decimal
/// places, in the token's smallest unit. None: not an amount of it
/// (nothing, no digit, a second point, more places than the token has,
/// nothing at all, or more than can be counted).
pub fn typed_amount(text: &str, places: u8) -> Option<u64> {
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty() && part.is_empty()
        || part.len() > usize::from(places)
        || !whole
            .chars()
            .chain(part.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let mut units: u64 = 0;
    for digit in whole
        .chars()
        .chain(part.chars())
        .chain(std::iter::repeat('0').take(usize::from(places) - part.len()))
    {
        units = units
            .checked_mul(10)?
            .checked_add(u64::from(digit as u8 - b'0'))?;
    }
    (units > 0).then_some(units)
}

/// A time as a date and the time of day, UTC: `2026-12-24 01:28`.
pub fn when(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    let of_day = seconds % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        of_day / 3600,
        of_day % 3600 / 60
    )
}

/// How long it is from `now` until `then`, in its two largest parts.
pub fn left(now: u64, then: u64) -> String {
    let s = then.saturating_sub(now);
    match s {
        0 => "now".to_string(),
        1..=59 => format!("in {s}s"),
        60..=3_599 => format!("in {}m {:02}s", s / 60, s % 60),
        3_600..=86_399 => format!("in {}h {:02}m", s / 3_600, s % 3_600 / 60),
        _ => format!("in {}d {}h", s / 86_400, s % 86_400 / 3_600),
    }
}

/// A price as it is said: one that is something and rounds to nothing
/// in the token's places (`tiny`, the plugin's word) as less than the
/// smallest unit, `<0.0001`, the way `share` says `<0.1%`.
pub fn price_said(units: u64, tiny: bool, places: u8) -> String {
    match tiny {
        true => format!("<{}", amount(1, places)),
        false => amount(units, places),
    }
}

/// What a bond earns a year, as it is said: hundredths of a percent, and
/// where the plugin says the figure is the most it says (`at_least`),
/// that it is that or more: `≥` in a column, the words in a sentence.
pub fn yearly_said(hundredths: u64, at_least: bool, words: bool) -> String {
    format!(
        "{}{}%",
        match (at_least, words) {
            (false, _) => "",
            (true, false) => "≥",
            (true, true) => "at least ",
        },
        amount(hundredths, 2)
    )
}

/// The length of a lunar month in seconds: the calendar psi closes its
/// bond pools by where a chain was started with no other (the service's
/// `psi_core::PERIOD`).
pub const MOON: u64 = 2_551_443;

/// A length of time in words: `10 minutes`, `16.67 minutes`, `29.53 days`.
pub fn length_of(seconds: u64) -> String {
    let (per, unit) = match seconds {
        0..=119 => (1, "second"),
        120..=7_199 => (60, "minute"),
        7_200..=172_799 => (3_600, "hour"),
        _ => (86_400, "day"),
    };
    // To two places, without the zeros that say nothing.
    let hundredths = (u128::from(seconds) * 100 + per / 2) / per;
    let (whole, part) = (hundredths / 100, hundredths % 100);
    let figure = match (part, part % 10) {
        (0, _) => whole.to_string(),
        (_, 0) => format!("{whole}.{}", part / 10),
        _ => format!("{whole}.{part:02}"),
    };
    format!(
        "{figure} {unit}{}",
        if hundredths == 100 { "" } else { "s" }
    )
}

/// What the screen says where the chain was started with a calendar
/// that is not the moon's (a test chain that cannot wait a month); none
/// on a network that closes at each full moon.
pub fn test_calendar(period: u64) -> Option<String> {
    (period != MOON).then(|| format!("Test calendar: a closing every {}", length_of(period)))
}

fn moons(term: u8) -> String {
    match term {
        1 => "  1 moon ".to_string(),
        n => format!("{n:>3} moons"),
    }
}

/// Where every psi is, as the plugin says it: the three parts and what
/// they make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Supply {
    pub liquid: u64,
    pub bonds: u64,
    pub retired: u64,
    pub whole: u64,
}

#[derive(Debug, Default)]
pub struct Model {
    /// The view's clock, in seconds since 1970, as last told.
    pub now: u64,
    /// The time the public query that is open was asked about; 0: none is.
    pub asked_at: u64,
    pub public: Option<Public>,
    /// The public query was answered and psi runs nothing yet.
    pub not_started: bool,
    pub mine: Option<Mine>,
    /// Nobody is signed in.
    pub signed_out: bool,
    /// What is shown includes what the chain has not yet said, as the
    /// public query's and the person's own last said.
    pub unconfirmed: (bool, bool),
    /// The chain's events do not reach the plugin now, as the last answer said.
    pub not_followed: bool,
    /// Where every psi is; none: the plugin has not said, or could not.
    pub supply: Option<Supply>,
    /// Why it could not, in the plugin's words; empty: nothing failed, or
    /// nobody is signed in (the view says that once, of the person's own).
    pub supply_failed: String,
    /// The line pointed at, and its place among those that can be.
    pub selected: Option<Target>,
    pub at: usize,
    /// The amount being typed for the line pointed at.
    pub typed: String,
    /// The payment the quote that is open was asked about; none is open.
    pub quote_of: Option<Asked>,
    /// What the plugin said of it; none: nothing yet.
    pub quote: Option<Quote>,
    /// A payment that is not taken back, typed and entered once: the next
    /// Enter sends it.
    pub confirming: Option<Ask>,
    pub message: String,
    pub failed: bool,
}

/// The first error of an answer, or why the answer could not be read.
macro_rules! read {
    ($module:ident, $item:expr) => {
        $item.and_then(|live: Live| match $module::read(&live.answer) {
            Ok($module::Answer::Data { data, errors }) => {
                Ok((live.pending, live.followed, data, errors))
            }
            Ok($module::Answer::Refused(why)) => Err(why),
            Ok($module::Answer::OtherDefinitions) => Err(UPDATED.to_string()),
            Err(why) => Err(why.to_string()),
        })
    };
}

impl Model {
    fn say(&mut self, result: Result<String, String>) {
        (self.message, self.failed) = match result {
            Ok(text) => (text, false),
            Err(text) => (text, true),
        };
    }

    /// The view's clock says `now`.
    pub fn clock(&mut self, now: u64) {
        self.now = now;
    }

    /// The time the public query is to be asked about again, if it is:
    /// none is open; the closing or the day it answered about is over;
    /// or, while the chain's events arrive, what the lines are due is
    /// [`DUE_EVERY`] seconds old. The caller opens it for that time and
    /// says so with [`Model::asked`].
    pub fn ask_again(&self) -> Option<u64> {
        let over = self
            .public
            .as_ref()
            .and_then(|p| p.open.as_ref())
            .is_some_and(|open| {
                // (Asked about a time past it already, the answer is on its way.)
                self.now > open.closes_at && self.asked_at <= open.closes_at
                    || open
                        .today
                        .as_ref()
                        .is_some_and(|t| self.now >= t.ends_at && self.asked_at < t.ends_at)
            });
        let old = !self.not_followed
            && self.public.as_ref().is_some_and(|p| !p.lines.is_empty())
            && self.now >= self.asked_at + DUE_EVERY;
        (self.asked_at == 0 || over || old).then_some(self.now)
    }

    /// The public query is open for the time `at` from now on.
    pub fn asked(&mut self, at: u64) {
        self.asked_at = at;
    }

    /// The payment the view means now: the amount typed for the pool
    /// pointed at. None: no pool is pointed at, or no amount stands typed.
    fn quote_wanted(&self) -> Option<Asked> {
        if self.asked_at == 0 {
            return None;
        }
        let term = match self.selected? {
            Target::Pool(term) => Some(term),
            Target::Today => None,
            _ => return None,
        };
        let (places, _) = self.typing()?;
        Some(Asked {
            term,
            amount: typed_amount(&self.typed, places)?,
            at: self.asked_at,
        })
    }

    /// WHAT THE AMOUNT TYPED WOULD BUY IS THE PLUGIN'S TO SAY. Where the
    /// payment the view means is no longer the one its quote is open
    /// for, this says the one to open a quote for in its place (none:
    /// only let go of the one before), and the caller does so; its
    /// answers come to [`Model::quoted`]. None: what is open stands.
    pub fn ask_quote(&mut self) -> Option<Option<Asked>> {
        let wanted = self.quote_wanted();
        if wanted == self.quote_of {
            return None;
        }
        // (The same payment asked about a later time: what was said of
        // it stands until that is answered.)
        let same = matches!((wanted, self.quote_of), (Some(a), Some(b)) if (a.term, a.amount) == (b.term, b.amount));
        if !same {
            self.quote = None;
        }
        self.quote_of = wanted;
        Some(wanted)
    }

    /// An answer of the quote opened for `asked`. One of a payment the
    /// view no longer means is dropped.
    pub fn quoted(&mut self, asked: Asked, item: Result<Live, String>) {
        if self.quote_of != Some(asked) {
            return;
        }
        // (Where it could not be said, nothing stands under the amount:
        // the payment itself says why, if it is sent.)
        self.quote = match asked.term {
            Some(_) => match read!(quote, item) {
                Ok((_, _, Some(data), _)) => data.quote.map(|q| Quote::Bonds {
                    closing: q.closing,
                    room: q.room,
                    fits: q.fits,
                    price: q.price,
                    price_tiny: q.price_tiny,
                    yearly: q.yearly,
                    yearly_at_least: q.yearly_at_least,
                    bonds: q.bonds,
                }),
                _ => None,
            },
            None => match read!(btc_quote, item) {
                Ok((_, _, Some(data), _)) => data.quote_btc.map(|q| Quote::Psi {
                    day: q.day,
                    price: q.price,
                    price_tiny: q.price_tiny,
                    psi: q.psi,
                }),
                _ => None,
            },
        };
    }

    /// The line under the amount typed, and whether the pool takes the
    /// payment: the plugin's answer about the very payment that stands
    /// typed, where it is of the closing (or the day) that is open.
    pub fn quote_said(&self) -> Option<(String, bool)> {
        let (wanted, of) = (self.quote_wanted()?, self.quote_of?);
        if (wanted.term, wanted.amount) != (of.term, of.amount) {
            return None;
        }
        let p = self.public.as_ref()?;
        let open = p.open.as_ref()?;
        let psi = |units: u64| amount(units, p.precision);
        match self.quote.as_ref()? {
            Quote::Bonds {
                closing,
                room,
                fits,
                price,
                price_tiny,
                yearly,
                yearly_at_least,
                bonds,
            } if *closing == open.closing => Some(match (*fits, *room) {
                (false, 0) => ("The pool is full.".to_string(), false),
                (false, room) => (format!("The pool has room for {} psi.", psi(room)), false),
                (true, _) => (
                    format!(
                        "As the pool stands: ≈ {} bonds at {} psi a bond{}.",
                        psi(*bonds),
                        price_said(*price, *price_tiny, p.precision),
                        yearly
                            .map(|hundredths| format!(
                                ", {} a year",
                                yearly_said(hundredths, *yearly_at_least, true)
                            ))
                            .unwrap_or_default()
                    ),
                    true,
                ),
            }),
            Quote::Psi {
                day,
                price,
                price_tiny,
                psi: buys,
            } if open.today.as_ref().is_some_and(|t| t.day == *day) => Some((
                format!(
                    "As the pool stands: ≈ {} psi at {} btc a psi.",
                    psi(*buys),
                    price_said(*price, *price_tiny, p.btc_precision)
                ),
                true,
            )),
            _ => None,
        }
    }

    /// How long until the view wants its clock told again, in
    /// milliseconds: a second while something on screen counts seconds
    /// down, half a minute otherwise.
    pub fn wake_in(&self) -> u32 {
        let soon = |then: u64| then.saturating_sub(self.now) < 3_600;
        let counting = self
            .public
            .as_ref()
            .and_then(|p| p.open.as_ref())
            .is_some_and(|open| {
                soon(open.closes_at) || open.today.as_ref().is_some_and(|t| soon(t.ends_at))
            });
        match counting {
            true => 1_000,
            false => 30_000,
        }
    }

    /// An answer of the live query of what everybody sees.
    pub fn public(&mut self, item: Result<Live, String>) {
        match read!(public, item) {
            Ok((pending, followed, Some(data), _)) => {
                self.unconfirmed.0 = pending;
                self.not_followed = !followed;
                let Some(config) = data.config else {
                    self.public = None;
                    self.not_started = true;
                    return;
                };
                self.not_started = false;
                let totals = data.totals;
                self.public = Some(Public {
                    token: config.token,
                    btc: config.btc,
                    period: u64::from(config.period),
                    precision: config.precision,
                    btc_precision: config.btc_precision,
                    reserves: totals.reserves,
                    owed: totals.owed,
                    minted: totals.minted,
                    open: data.open.map(|open| Open {
                        closing: open.closing,
                        closes_at: open.closes_at,
                        pools: open
                            .pools
                            .into_iter()
                            .map(|p| Pool {
                                term: p.term,
                                paid: p.paid,
                                bonds: p.bonds,
                                carried: p.carried,
                                price: p.price,
                                price_tiny: p.price_tiny,
                                yearly: p.yearly,
                                yearly_at_least: p.yearly_at_least,
                                matures_at: p.matures_at,
                            })
                            .collect(),
                        today: open.today.map(|t| Today {
                            day: t.day,
                            btc: t.btc,
                            psi: t.psi,
                            carried: t.carried,
                            price: t.price,
                            price_tiny: t.price_tiny,
                            ends_at: t.ends_at,
                        }),
                    }),
                    lines: data
                        .lines
                        .into_iter()
                        .map(|l| Line {
                            id: l.id,
                            beneficiary: l.beneficiary,
                            rate: l.rate,
                            due: l.due,
                        })
                        .collect(),
                    matured: data.maturing.as_ref().map_or(0, |m| m.matured),
                    coming: data.maturing.as_ref().map_or(0, |m| m.coming),
                    next: data
                        .maturing
                        .as_ref()
                        .and_then(|m| m.closings.first())
                        .map(|due| (due.matures_at, due.bonds)),
                });
                self.keep_selection();
            }
            Ok((_, _, None, errors)) => self.say(Err(errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_default())),
            Err(why) => self.say(Err(why)),
        }
    }

    /// An answer of the live query of where every psi is.
    pub fn supply(&mut self, item: Result<Live, String>) {
        let (said, why) = match read!(supply, item) {
            // (Null twice over: a field that may fail, of a value that may not be there yet.)
            Ok((
                _,
                _,
                Some(supply::Data {
                    supply: Some(Some(s)),
                }),
                _,
            )) => (
                Some(Supply {
                    liquid: s.liquid,
                    bonds: s.bonds,
                    retired: s.retired,
                    whole: s.whole,
                }),
                String::new(),
            ),
            // The field is null: the wallet has not said yet, or could not (its words are the first error).
            Ok((_, _, _, errors)) => (
                None,
                errors
                    .first()
                    .map(|e| e.message.clone())
                    .unwrap_or_default(),
            ),
            Err(why) => (None, why),
        };
        self.supply = said;
        self.supply_failed = match why == psi_client_api::live::NOT_SIGNED_IN {
            true => String::new(),
            false => why,
        };
    }

    /// An answer of the live query of the person's own.
    pub fn mine(&mut self, item: Result<Live, String>) {
        match read!(mine, item) {
            Ok((pending, _, Some(mine::Data { me: Some(me) }), _)) => {
                self.unconfirmed.1 = pending;
                self.signed_out = false;
                self.mine = Some(Mine {
                    account: me.account,
                    bids: me
                        .bids
                        .into_iter()
                        .map(|b| Bid {
                            closing: b.closing,
                            term: b.term,
                            paid: b.paid,
                            bonds: b.bonds,
                            closes_at: b.closes_at,
                            matures_at: b.matures_at,
                        })
                        .collect(),
                    more_bids: me.more_bids,
                    btc_bids: me
                        .btc_bids
                        .into_iter()
                        .map(|b| BtcBid {
                            day: b.day,
                            paid: b.paid,
                            psi: b.psi,
                            ends_at: b.ends_at,
                        })
                        .collect(),
                    more_btc_bids: me.more_btc_bids,
                    held: me
                        .held
                        .map(|rows| rows.into_iter().map(|h| (h.token, h.amount)).collect()),
                    held_failed: me.held_failed,
                    bonds: me.bonds.map(|rows| {
                        rows.into_iter()
                            .map(|b| Bond {
                                maturity: b.maturity,
                                token: b.token,
                                name: b.name,
                                matures_at: b.matures_at,
                                amount: b.amount,
                            })
                            .collect()
                    }),
                    more_bonds: me.more_bonds,
                });
                self.keep_selection();
            }
            // The person's own failed as a field: nobody is signed in, or
            // the node took the session for nobody's.
            Ok((_, _, _, errors)) => {
                self.mine = None;
                self.unconfirmed.1 = false;
                let why = errors
                    .first()
                    .map(|e| e.message.clone())
                    .unwrap_or_default();
                self.signed_out = why == psi_client_api::live::NOT_SIGNED_IN;
                if !self.signed_out {
                    self.say(Err(why));
                }
                self.keep_selection();
            }
            Err(why) => self.say(Err(why)),
        }
    }

    /// What the person holds at psi of `token`; none: nothing is known of it.
    fn held(&self, token: u32) -> Option<u64> {
        self.mine
            .as_ref()?
            .held
            .as_ref()?
            .iter()
            .find(|(t, _)| *t == token)
            .map(|(_, amount)| *amount)
    }

    /// The lines that can be pointed at, in the order they are drawn.
    pub fn targets(&self) -> Vec<Target> {
        let mut targets = Vec::new();
        let public = self.public.as_ref();
        if let Some(open) = public.and_then(|p| p.open.as_ref()) {
            targets.extend(open.pools.iter().map(|pool| Target::Pool(pool.term)));
            if open.today.is_some() {
                targets.push(Target::Today);
            }
        }
        if let (Some(p), Some(mine)) = (public, &self.mine) {
            for token in [p.token, p.btc] {
                if token != 0 && self.held(token).is_some_and(|amount| amount > 0) {
                    targets.push(Target::Held(token));
                }
            }
            let bonds = mine.bonds.iter().flatten();
            targets.extend(bonds.map(|bond| Target::Bond(bond.maturity)));
            targets.extend(mine.bids.iter().map(|b| Target::Bid(b.closing, b.term)));
            targets.extend(mine.btc_bids.iter().map(|b| Target::BtcBid(b.day)));
        }
        targets.extend(
            public
                .iter()
                .flat_map(|p| &p.lines)
                .map(|l| Target::Line(l.id)),
        );
        targets
    }

    /// The line pointed at stays the one it was where it is still there;
    /// otherwise the line now at its place is.
    fn keep_selection(&mut self) {
        let targets = self.targets();
        let at = self
            .selected
            .and_then(|target| targets.iter().position(|t| *t == target))
            .unwrap_or(self.at.min(targets.len().saturating_sub(1)));
        self.point_at(&targets, at);
    }

    fn point_at(&mut self, targets: &[Target], at: usize) {
        let before = self.selected;
        self.at = at.min(targets.len().saturating_sub(1));
        self.selected = targets.get(self.at).copied();
        if self.selected != before {
            self.typed.clear();
            self.confirming = None;
        }
    }

    /// The token an amount typed for the line pointed at is of, with its
    /// decimal places and how it is called; none: the line takes no amount.
    fn typing(&self) -> Option<(u8, String)> {
        let p = self.public.as_ref()?;
        match self.selected? {
            Target::Pool(_) => Some((p.precision, "psi".to_string())),
            Target::Today => Some((p.btc_precision, "btc".to_string())),
            Target::Held(token) if token == p.btc => Some((p.btc_precision, "btc".to_string())),
            Target::Held(_) => Some((p.precision, "psi".to_string())),
            Target::Bond(maturity) => {
                let bonds = self.mine.as_ref()?.bonds.as_ref()?;
                let bond = bonds.iter().find(|b| b.maturity == maturity)?;
                Some((p.precision, bond.name.clone()))
            }
            Target::Bid(..) | Target::BtcBid(_) | Target::Line(_) => None,
        }
    }

    fn bid(&self, closing: u32, term: u8) -> Option<&Bid> {
        let bids = &self.mine.as_ref()?.bids;
        bids.iter().find(|b| (b.closing, b.term) == (closing, term))
    }

    fn bond(&self, maturity: u32) -> Option<&Bond> {
        let bonds = self.mine.as_ref()?.bonds.as_ref()?;
        bonds.iter().find(|b| b.maturity == maturity)
    }

    /// The keys that do something where the view points now.
    pub fn hint(&self) -> String {
        if self.confirming.is_some() {
            return "Enter pay it in: it is not taken back   Esc cancel".to_string();
        }
        let does = match self.selected {
            None => return "Esc leave".to_string(),
            Some(Target::Pool(_)) => "type an amount of psi, Enter pays it into this pool",
            Some(Target::Today) => "type an amount of btc, Enter pays it into today's pool",
            Some(Target::Held(_)) => "t take it out to your balance (type an amount for less)",
            Some(Target::Bond(maturity)) => {
                match self
                    .bond(maturity)
                    .is_some_and(|b| self.now >= b.matures_at)
                {
                    true => {
                        "r redeem for psi, to your balance   t take out to your balance (type an amount for less)"
                    }
                    false => "t take out to your balance (type an amount for less)",
                }
            }
            Some(Target::Bid(closing, term)) => match self.bid(closing, term) {
                Some(bid) if self.now >= bid.matures_at => {
                    "r redeem for psi, to your balance   c take the bonds as tokens"
                }
                Some(bid) if self.now > bid.closes_at => "c take the bonds as tokens",
                _ => "nothing to do until the pool closes",
            },
            Some(Target::BtcBid(day)) => {
                let over = self
                    .mine
                    .iter()
                    .flat_map(|m| &m.btc_bids)
                    .any(|b| b.day == day && self.now >= b.ends_at);
                match over {
                    true => "c take the psi",
                    false => "nothing to do until the day is over",
                }
            }
            Some(Target::Line(_)) => "p pay the line what it is due",
        };
        format!("{does}   {MOVE}")
    }

    /// The amount typed, or all of `whole` where nothing is typed. A
    /// refusal in words where what is typed is no amount, or more.
    fn typed_or_all(&self, whole: u64) -> Result<u64, String> {
        let Some((places, name)) = self.typing() else {
            return Ok(whole);
        };
        if self.typed.is_empty() {
            return Ok(whole);
        }
        match typed_amount(&self.typed, places) {
            Some(amount) if amount <= whole => Ok(amount),
            Some(_) => Err(format!(
                "That is more than the {} {name} there.",
                amount(whole, places)
            )),
            None => Err(format!("\"{}\" is not an amount of {name}.", self.typed)),
        }
    }

    /// What a key means for the line pointed at.
    fn act(&mut self, code: &str) -> Result<Option<Ask>, String> {
        let Some(target) = self.selected else {
            return Ok(None);
        };
        let now = self.now;
        Ok(match (target, code) {
            (Target::Pool(_) | Target::Today, "Enter") => {
                let Some((places, name)) = self.typing() else {
                    return Ok(None);
                };
                if self.typed.is_empty() {
                    return Err(format!("Type an amount of {name} first."));
                }
                let amount = typed_amount(&self.typed, places)
                    .ok_or_else(|| format!("\"{}\" is not an amount of {name}.", self.typed))?;
                // (The plugin said the pool has no room for it: said, not sent.)
                if let Some((why, false)) = self.quote_said() {
                    return Err(why);
                }
                Some(match target {
                    Target::Pool(term) => Ask::Bid { term, amount },
                    _ => Ask::BidBtc { amount },
                })
            }
            (Target::Held(token), "t" | "Enter") => {
                let whole = self.held(token).unwrap_or(0);
                Some(Ask::TakeOut {
                    token,
                    amount: self.typed_or_all(whole)?,
                })
            }
            (Target::Bond(maturity), "t" | "r" | "Enter") => {
                let Some(bond) = self.bond(maturity).cloned() else {
                    return Ok(None);
                };
                let matured = now >= bond.matures_at;
                let amount = self.typed_or_all(bond.amount)?;
                match (code, matured) {
                    ("t", _) | ("Enter", false) => Some(Ask::TakeOut {
                        token: bond.token,
                        amount,
                    }),
                    (_, true) => Some(Ask::RedeemBonds { maturity, amount }),
                    (_, false) => {
                        return Err(format!(
                            "{} matures {} UTC.",
                            bond.name,
                            when(bond.matures_at)
                        ))
                    }
                }
            }
            (Target::Bid(closing, term), "c" | "r" | "Enter") => {
                let Some(bid) = self.bid(closing, term).cloned() else {
                    return Ok(None);
                };
                let (closed, matured) = (now > bid.closes_at, now >= bid.matures_at);
                match (code, closed, matured) {
                    (_, false, _) => {
                        return Err(format!("This pool closes {} UTC.", when(bid.closes_at)))
                    }
                    ("c", ..) | ("Enter", _, false) => Some(Ask::Claim { closing, term }),
                    (_, _, true) => Some(Ask::Redeem { closing, term }),
                    (_, _, false) => {
                        return Err(format!("These bonds mature {} UTC.", when(bid.matures_at)))
                    }
                }
            }
            (Target::BtcBid(day), "c" | "Enter") => {
                let Some(ends_at) = self
                    .mine
                    .iter()
                    .flat_map(|m| &m.btc_bids)
                    .find(|b| b.day == day)
                    .map(|b| b.ends_at)
                else {
                    return Ok(None);
                };
                if now < ends_at {
                    return Err(format!("This day ends {} UTC.", when(ends_at)));
                }
                Some(Ask::ClaimDay { day })
            }
            (Target::Line(id), "p" | "Enter") => Some(Ask::PayLine { id }),
            _ => None,
        })
    }

    pub fn press(&mut self, code: &str, ctrl: bool) -> Vec<Ask> {
        // A payment entered once: Enter sends it, anything else lets go of it.
        if let Some(ask) = self.confirming.take() {
            if code == "Enter" {
                // (The pool filled meanwhile, as the plugin says: said, not sent.)
                if let Some((why, false)) = self.quote_said() {
                    self.say(Err(why));
                    return Vec::new();
                }
                self.say(Ok("Sending…".to_string()));
                return vec![ask];
            }
            self.say(Ok("Not paid in.".to_string()));
            return Vec::new();
        }
        let targets = self.targets();
        match code {
            "Esc" if !self.typed.is_empty() => self.typed.clear(),
            "Esc" | "q" => return vec![Ask::Leave],
            "Up" | "k" => self.point_at(&targets, self.at.saturating_sub(1)),
            "Down" | "j" => self.point_at(&targets, self.at + 1),
            // A line pointed at with the mouse.
            line if line.starts_with("row:") => {
                if let Ok(at) = line[4..].parse::<usize>() {
                    self.point_at(&targets, at);
                }
            }
            "Backspace" => {
                self.typed.pop();
            }
            c if !ctrl
                && c.len() == 1
                && (c.as_bytes()[0].is_ascii_digit() || c == ".")
                && self.typing().is_some() =>
            {
                if self.typed.len() < 24 {
                    self.typed.push_str(c);
                }
                self.message.clear();
                self.failed = false;
            }
            code => match self.act(code) {
                Ok(None) => {}
                Err(why) => self.say(Err(why)),
                // What is paid into a pool is not taken back: it is said
                // back first, and sent at the next Enter.
                Ok(Some(ask @ (Ask::Bid { .. } | Ask::BidBtc { .. }))) => {
                    let text = match (&ask, self.public.as_ref()) {
                        (Ask::Bid { term, amount: paid }, Some(p)) => format!(
                            "Pay {} psi into the pool of {}? It is not taken back. Enter pays, any other key cancels.",
                            amount(*paid, p.precision),
                            moons(*term).trim()
                        ),
                        (Ask::BidBtc { amount: paid }, Some(p)) => format!(
                            "Pay {} btc into today's pool? It is not taken back. Enter pays, any other key cancels.",
                            amount(*paid, p.btc_precision)
                        ),
                        _ => return Vec::new(),
                    };
                    self.confirming = Some(ask);
                    self.say(Ok(text));
                }
                Ok(Some(ask)) => {
                    self.say(Ok("Sending…".to_string()));
                    return vec![ask];
                }
            },
        }
        Vec::new()
    }

    /// What became of something asked. What is shown does not change by
    /// this: the live queries say. An amount typed for it is let go of
    /// once it is done; refused (the wallet asking the person first, say),
    /// it stays to be sent again.
    pub fn heard(&mut self, ask: Ask, result: Result<(), Refusal>) {
        if result.is_ok() {
            self.typed.clear();
        }
        let said = match result {
            Err(Refusal::NeedsUser) => Err(APPROVE_FIRST.to_string()),
            Err(Refusal::Words(why)) => Err(why),
            Ok(()) => Ok(match ask {
                Ask::Bid { .. } | Ask::BidBtc { .. } => "Paid in.",
                Ask::Claim { .. } => "The bonds are yours, as tokens held at psi.",
                // (Into the person's own balance where their wallet lets it or
                // they said yes there; otherwise held at psi. True of both.)
                Ask::Redeem { .. } | Ask::RedeemBonds { .. } => {
                    "Redeemed. The psi is in your balance, or held at psi if you said no."
                }
                Ask::ClaimDay { .. } => {
                    "The day's psi is yours: in your balance, or held at psi if you said no."
                }
                Ask::PayLine { .. } => "The line was paid what it was due.",
                Ask::TakeOut { .. } => "Moved to your balance.",
                Ask::Leave => "",
            }
            .to_string()),
        };
        self.say(said);
    }
}

/// The screen, line by line; and where the cursor is, while an amount is typed.
pub fn lines(model: &Model) -> (Vec<Row>, Option<(u16, u16)>) {
    let now = model.now;
    let sending = model.unconfirmed.0 || model.unconfirmed.1;
    let mut rows = vec![row(
        Kind::Head,
        match sending {
            true => "psi   (sending…)",
            false => "psi",
        },
    )];
    if model.not_followed {
        rows.push(row(Kind::Dim, format!("  {NOT_FOLLOWED}")));
    }
    let Some(public) = &model.public else {
        rows.push(row(
            Kind::Dim,
            match model.not_started {
                true => format!("  {NOT_STARTED}"),
                false => "  …".to_string(),
            },
        ));
        rows.push(row(Kind::Plain, ""));
        rows.push(row(
            if model.failed { Kind::Bad } else { Kind::Good },
            format!("  {}", model.message),
        ));
        return (rows, None);
    };
    let (places, btc_places) = (public.precision, public.btc_precision);
    let psi = |units: u64| amount(units, places);
    let btc = |units: u64| amount(units, btc_places);
    // A line that can be pointed at: marked where it is, and it says its
    // place to the mouse.
    let mut at = 0usize;
    let mut pointed = |rows: &mut Vec<Row>, target: Target, mut parts: Vec<(Kind, String)>| {
        let chosen = model.selected == Some(target);
        if chosen {
            for part in &mut parts {
                if part.0 == Kind::Plain {
                    part.0 = Kind::Bold;
                }
            }
        }
        parts.insert(
            0,
            (
                if chosen { Kind::Bold } else { Kind::Plain },
                if chosen { " ▸ " } else { "   " }.to_string(),
            ),
        );
        rows.push(Row {
            parts,
            hit: Some(format!("row:{at}")),
        });
        at += 1;
    };
    let plain = |text: String| (Kind::Plain, text);

    if let Some(open) = &public.open {
        rows.push(row(Kind::Plain, ""));
        let mut closes = row(
            Kind::Head,
            format!(
                "Bond pools   close {} UTC, {}",
                when(open.closes_at),
                left(now, open.closes_at)
            ),
        );
        // (A chain started with a calendar of its own: said where the closing is, so that "in 4m" beside a
        // full moon a week away is not read as the network's.)
        if let Some(words) = test_calendar(public.period) {
            closes.parts.push((Kind::Warn, format!("   {words}")));
        }
        rows.push(closes);
        rows.push(row(
            Kind::Dim,
            format!(
                "   {:<10}{:>18}{:>20}{:>12}{:>17}{:>20}",
                "term", "bonds for sale", "psi paid in", "price", "a year", "yours"
            ),
        ));
        for pool in &open.pools {
            let mine = model.bid(open.closing, pool.term).map(|bid| bid.paid);
            pointed(
                &mut rows,
                Target::Pool(pool.term),
                vec![plain(format!(
                    "{:<10}{:>18}{:>20}{:>12}{:>17}{:>20}",
                    moons(pool.term),
                    psi(pool.bonds),
                    psi(pool.paid),
                    match (pool.price, pool.price_tiny) {
                        (0, false) => "-".to_string(),
                        (price, tiny) => price_said(price, tiny, places),
                    },
                    match pool.yearly {
                        None => "-".to_string(),
                        Some(hundredths) => yearly_said(hundredths, pool.yearly_at_least, false),
                    },
                    mine.map(psi).unwrap_or_default()
                ))],
            );
        }
        // (A pool nobody paid into sold nothing: what it had for sale is in the next one of its term.)
        let carried = open.pools.iter().filter(|pool| pool.carried > 0).count();
        if carried > 0 {
            rows.push(row(
                Kind::Dim,
                format!(
                    "   {} more than {} for sale: what earlier closings did not sell rolled over",
                    match carried {
                        1 => "1 pool has".to_string(),
                        n => format!("{n} pools have"),
                    },
                    psi(open
                        .pools
                        .iter()
                        .map(|pool| pool.bonds - pool.carried)
                        .min()
                        .unwrap_or(0)),
                ),
            ));
        }
        if let Some(today) = &open.today {
            let mine = model
                .mine
                .iter()
                .flat_map(|m| &m.btc_bids)
                .find(|b| b.day == today.day)
                .map(|b| b.paid);
            rows.push(row(Kind::Plain, ""));
            rows.push(row(
                Kind::Head,
                format!(
                    "Btc today   ends {} UTC, {}",
                    when(today.ends_at),
                    left(now, today.ends_at)
                ),
            ));
            let mut text = format!(
                "{} psi{} for {} btc paid in",
                psi(today.psi),
                match today.carried {
                    0 => String::new(),
                    carried => format!(" ({} rolled over)", psi(carried)),
                },
                btc(today.btc)
            );
            if today.price != 0 || today.price_tiny {
                text.push_str(&format!(
                    "   {} btc a psi",
                    price_said(today.price, today.price_tiny, btc_places)
                ));
            }
            if let Some(mine) = mine {
                text.push_str(&format!("   yours {}", btc(mine)));
            }
            pointed(&mut rows, Target::Today, vec![plain(text)]);
        }
    }

    rows.push(row(Kind::Plain, ""));
    match &model.mine {
        None => {
            rows.push(row(Kind::Head, "Yours"));
            rows.push(row(
                Kind::Dim,
                match model.signed_out {
                    true => format!("   {SIGN_IN}"),
                    false => "   …".to_string(),
                },
            ));
        }
        Some(mine) => {
            rows.push(Row {
                parts: vec![(Kind::Head, "Yours   ".to_string()), account(&mine.account)],
                hit: None,
            });
            let before = rows.len();
            for (token, name, token_places) in [
                (public.token, "psi", places),
                (public.btc, "btc", btc_places),
            ] {
                match model.held(token) {
                    Some(held) if token != 0 && held > 0 => pointed(
                        &mut rows,
                        Target::Held(token),
                        vec![plain(format!(
                            "{} {name}   held at psi",
                            amount(held, token_places)
                        ))],
                    ),
                    _ => {}
                }
            }
            for bond in mine.bonds.iter().flatten() {
                let matured = now >= bond.matures_at;
                pointed(
                    &mut rows,
                    Target::Bond(bond.maturity),
                    vec![
                        plain(format!("{} {}   ", psi(bond.amount), bond.name)),
                        match matured {
                            true => (Kind::Good, "matured: r redeems".to_string()),
                            false => (Kind::Dim, format!("matures {} UTC", when(bond.matures_at))),
                        },
                    ],
                );
            }
            for bid in &mine.bids {
                let (closed, matured) = (now > bid.closes_at, now >= bid.matures_at);
                pointed(
                    &mut rows,
                    Target::Bid(bid.closing, bid.term),
                    vec![
                        plain(format!(
                            "{} psi in the pool of {} closing {}   {} bonds   ",
                            psi(bid.paid),
                            moons(bid.term).trim(),
                            when(bid.closes_at),
                            psi(bid.bonds)
                        )),
                        match (closed, matured) {
                            (_, true) => (Kind::Good, "matured: r redeems".to_string()),
                            (true, false) => (Kind::Good, "closed: c takes them".to_string()),
                            (false, _) => (Kind::Dim, "open".to_string()),
                        },
                    ],
                );
            }
            for bid in &mine.btc_bids {
                pointed(
                    &mut rows,
                    Target::BtcBid(bid.day),
                    vec![
                        plain(format!(
                            "{} btc in the day ending {}   {} psi   ",
                            btc(bid.paid),
                            when(bid.ends_at),
                            psi(bid.psi)
                        )),
                        match now >= bid.ends_at {
                            true => (Kind::Good, "over: c takes it".to_string()),
                            false => (Kind::Dim, "open".to_string()),
                        },
                    ],
                );
            }
            if !mine.held_failed.is_empty() {
                rows.push(row(
                    Kind::Bad,
                    format!(
                        "   Your wallet could not say what you hold at psi: {}",
                        mine.held_failed
                    ),
                ));
            } else if mine.held.is_none() {
                rows.push(row(Kind::Dim, "   …"));
            } else if rows.len() == before {
                rows.push(row(Kind::Dim, "   Nothing yet."));
            }
            if mine.more_bids || mine.more_btc_bids || mine.more_bonds {
                rows.push(row(Kind::Dim, "   There are more than are listed here."));
            }
        }
    }

    if !public.lines.is_empty() {
        rows.push(row(Kind::Plain, ""));
        rows.push(row(Kind::Head, "Budget"));
        for line in &public.lines {
            pointed(
                &mut rows,
                Target::Line(line.id),
                vec![
                    plain(format!("{:<3}", line.id)),
                    account(&line.beneficiary),
                    plain(format!(
                        "   {} psi a day   due {}",
                        psi(line.rate),
                        psi(line.due)
                    )),
                ],
            );
        }
    }

    rows.push(row(Kind::Plain, ""));
    rows.push(row(
        Kind::Dim,
        format!(
            "Reserves {}   owed on bonds {}   newly issued {}",
            psi(public.reserves),
            psi(public.owed),
            psi(public.minted)
        ),
    ));
    // What falls due: the plugin's figures, of the time the view asked about.
    if public.matured > 0 || public.coming > 0 {
        let mut parts = Vec::new();
        if public.matured > 0 {
            parts.push(format!("matured {}", psi(public.matured)));
        }
        if let Some((at, bonds)) = public.next {
            parts.push(format!("next {} UTC {}", when(at), psi(bonds)));
        }
        if public.coming > 0 {
            parts.push(format!("to come in all {}", psi(public.coming)));
        }
        rows.push(row(Kind::Dim, format!("Falls due: {}", parts.join("   "))));
    }
    // Where every psi is: the plugin's three parts of all that was issued or promised.
    if let Some(s) = &model.supply {
        rows.push(row(
            Kind::Dim,
            format!(
                "Liquid {} {}   in bonds {} {}   retired {} {}",
                psi(s.liquid),
                share(s.liquid, s.whole),
                psi(s.bonds),
                share(s.bonds, s.whole),
                psi(s.retired),
                share(s.retired, s.whole)
            ),
        ));
    } else if !model.supply_failed.is_empty() {
        rows.push(row(
            Kind::Dim,
            format!("Where every psi is: {}", model.supply_failed),
        ));
    }
    rows.push(row(Kind::Plain, ""));
    let mut cursor = None;
    if let (false, Some((_, name))) = (model.typed.is_empty(), model.typing()) {
        let text = format!("  Amount: {}", model.typed);
        cursor = Some((text.chars().count() as u16, rows.len() as u16));
        rows.push(Row {
            parts: vec![(Kind::Bold, text), (Kind::Dim, format!(" {name}"))],
            hit: None,
        });
        // What the plugin says it would buy, or that the pool has no room for it.
        if let Some((words, fits)) = model.quote_said() {
            rows.push(row(
                if fits { Kind::Dim } else { Kind::Bad },
                format!("  {words}"),
            ));
        }
    }
    rows.push(row(
        if model.failed { Kind::Bad } else { Kind::Good },
        format!("  {}", model.message),
    ));
    (rows, cursor)
}
