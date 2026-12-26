//! The interface of the exchange's client plugin (`ex`'s
//! `/client/client-plugin.wasm`).
//!
//! ONE-WAY FLOW. A view OPENS A LIVE QUERY ([`live`]: a request prepared
//! against the published schema, answered now and again whenever what it
//! selects changes) and SENDS INTENTS (each answers a [`Receipt`]). THE
//! CONTRACT HAS NO CALL THAT READS: nothing below hands a view data but
//! `live`.
//!
//! Only the exchange's own view may call it. The plugin never signs: every
//! intent is one transaction built here and signed through Home's frame.
//!
//! An intent changes NOTHING in what the queries answer by itself: the
//! service's event does, when the transaction is in a block.

pub mod live;

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "ex";
/// The wallet: the token service's app.
pub const WALLET: &str = "tokens";

/// A field or an intent of this app's own view, asked by another.
pub const NOT_YOURS: &str = "this is for the exchange's own view";

/// The kind of a spot row in the token service (tokens-contract.md A3).
pub const SPOT_KIND: u8 = 16;

pub mod state {
    pub const APPLIED: &str = "APPLIED";
    pub const REFUSED: &str = "REFUSED";
    /// COLLECTED, NOT DONE: in a block, and the action's OWN ANSWER says it
    /// was accepted as a collection only (the service's `Outcome::Collected`).
    /// Nothing of what was asked was done: the intent is to be sent again.
    /// A state of its own, so that no reader takes it for done.
    pub const COLLECTED: &str = "COLLECTED";
}

/// What is KNOWN of what became of an APPLIED intent ([`Receipt::outcome`]).
pub mod outcome {
    /// IT IS KNOWN THAT WHAT WAS ASKED WAS DONE. An action of two shapes
    /// (done, or a collection only: every action that names a market but a
    /// claim): its own answer says so. An action of one shape (a claim, a
    /// market made, a deposit, a withdrawal): its transaction is in a
    /// block, and such an action is in a block only as done. An intent that
    /// sends nothing (a stop, an order's time, the wallet's leave to read):
    /// the plugin did it itself.
    pub const DONE: &str = "DONE";
    /// An answer was handed and could not be read: nothing is said of what
    /// became of the action. Never worded as done, nor as collected.
    pub const UNREAD: &str = "UNREAD";
}

/// What the service answers to every margin action while margin is not open.
pub const MARGIN_NOT_OPEN: &str = "margin not open";
/// The kind of a margin account's row in the token service: one a market
/// (its tag) and token.
pub const MARGIN_KIND: u8 = 17;

/// The kinds of a refusal ([`live::Refusal`], [`Receipt::kind`]).
pub mod refusal {
    pub const NOT_OPEN: &str = "NOT_OPEN";
    pub const NOT_THIS_MARKET: &str = "NOT_THIS_MARKET";
    pub const INSUFFICIENT: &str = "INSUFFICIENT";
    pub const OWES_OTHER: &str = "OWES_OTHER";
    pub const BORROW_TOO_SMALL: &str = "BORROW_TOO_SMALL";
    pub const RISK_GROUPS_IN_USE: &str = "RISK_GROUPS_IN_USE";
    pub const UNDER_OPENING: &str = "UNDER_OPENING";
    pub const COLLATERAL_IN_USE: &str = "COLLATERAL_IN_USE";
    pub const DEBT_LIMIT: &str = "DEBT_LIMIT";
    pub const RISK_GROUP_FULL: &str = "RISK_GROUP_FULL";
    pub const UNDER_MAINTENANCE: &str = "UNDER_MAINTENANCE";
    pub const POOL_LENT_OUT: &str = "POOL_LENT_OUT";
    pub const OFF_GRID: &str = "OFF_GRID";
    /// A market's short name that is no name (`create_market`).
    pub const BAD_NAME: &str = "BAD_NAME";
}
/// A market's short name WHERE IT IS PACKED (`createMarket`'s two last
/// arguments, event 0's two names): a text of at most 8 bytes, as the
/// service declares it. Writer and reader must declare the same bound: the
/// bound is part of the packing.
pub type ShortName = psio::pssz::BoundedString<8>;
/// A short name AS A CALLER GIVES IT to `create_market`: up to 32 bytes
/// (eight characters of any script) reach the plugin, so that a text that
/// is no name is answered by its kind and not by the packing's own words.
/// (A bound keeps the five older arguments readable; no bound would not.)
pub type NameText = psio::pssz::BoundedString<32>;

/// An expiration that is already past.
pub const EXPIRED: &str = "expired";

/// What became of an intent. APPLIED: in a block (`id`: its transaction).
/// REFUSED: `refused` says why (below). COLLECTED: in a block (`id`), and
/// NOT DONE (below).
///
/// `refused` IS ONE OF TWO THINGS. A SENTENCE WRITTEN FOR A PERSON, alone:
/// what the chain refused, in the service's words, or what a plugin said in
/// its own (this one's, the wallet's). OR ANY OTHER FAILURE AS IT CAME, its
/// kind before its text (`kind: text`, the kinds of the plugin library: no
/// reply came, out of fuel, a replaced key, declined, not sent, ...; no
/// reply in time is that library's two bare words): its text is written
/// for a log, and a view says the kind in its own words.
///
/// APPLIED IS NOT "DONE". An action that reaches the most it may collect
/// from covered borrowers is accepted AS A COLLECTION ONLY, and only its
/// own answer says so. So what became of an applied action is said by
/// `outcome`, from that answer as the host hands it to the plugin:
/// [`outcome::DONE`] (also where no answer is needed to know it: an action
/// that has one shape, an intent that sends nothing); `None`: the host
/// handed no answer of an action that has two, and the receipt says no
/// more than "applied", which a view words as SUBMITTED and never as a
/// thing done; [`outcome::UNREAD`]: an answer was handed that could not be
/// read. And where the answer says a collection only,
/// the receipt's STATE is [`state::COLLECTED`] and `collected` says for how
/// many covered borrowers it handed over (at least one): the view says
/// "Collected, not done: send it again", and nothing is treated as placed,
/// cancelled or moved.
///
/// WHERE THE WALLET MUST ASK THE PERSON FIRST there is no receipt: the
/// intent's call ENDS in the wallet's own failure (`needs-user: tokens
/// <request>: <its sentence>`), as the wallet said it. That is the form a
/// host acts on (`Supervisor/DOCK-APPS.md` 5): where it can show the
/// wallet's view over this one the plugin's call to the wallet simply
/// waits and no failure is seen; where it cannot, the view is handed the
/// failure with the way to the wallet's page, and sends the intent again
/// after.
///
/// `more`: said after an APPLIED `cancel_all` and by nothing else. One call
/// cancels 32 orders at the most: whether orders of the person's are still
/// open in that market after it (the view offers the same press again).
/// `None`: not said (any other intent, a refusal, or the one read after the
/// action could not be had: the orders are cancelled all the same).
///
/// `kind`: of a REFUSED intent whose refusal is one of [`refusal`]'s kinds,
/// that kind (from the service's text; no figures: `quote` and `marginMove`
/// say those before the press). `None`: applied, or refused otherwise.
///
/// `block`: of an APPLIED intent, THE BLOCK ITS ACTION WAS APPLIED IN, as
/// the host said it of the plugin's own transaction. It is the number the
/// answers of a live query are stamped with (`Live.block`): the first
/// answer stamped with it or with a later one is of the chain after the
/// action, and none stamped before it is. `None`: not applied; an intent
/// that made no transaction of the plugin's own; or a host that named no
/// block. It is never the plugin's own reckoning. (A trailing optional,
/// added later.)
///
/// `collected`: of a COLLECTED intent, for how many covered borrowers its
/// action handed over, AT LEAST ONE; `None` in every other state.
/// `outcome`: of an APPLIED intent, what is known of what became of it
/// ([`outcome`]). `None`: IN A BLOCK, AND NOTHING IS KNOWN OF WHAT ITS
/// ACTION DID: an action of two shapes whose own answer the host did not
/// hand. A view says of it that it was submitted, and no word of a thing
/// done. (Two trailing optionals, added later.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    pub state: String,
    pub id: Option<String>,
    pub refused: Option<String>,
    pub more: Option<bool>,
    pub kind: Option<String>,
    pub block: Option<u32>,
    pub collected: Option<u32>,
    pub outcome: Option<String>,
}

impl Receipt {
    pub fn applied(id: impl Into<String>) -> Receipt {
        Receipt {
            state: state::APPLIED.into(),
            id: Some(id.into()),
            ..Receipt::default()
        }
    }
    pub fn refused(text: impl Into<String>) -> Receipt {
        Receipt {
            state: state::REFUSED.into(),
            refused: Some(text.into()),
            ..Receipt::default()
        }
    }
    /// This applied receipt, KNOWN TO BE DONE with no answer read
    /// ([`outcome::DONE`]: an action of one shape in a block, or an intent
    /// the plugin did itself).
    pub fn done(self) -> Receipt {
        Receipt {
            outcome: Some(outcome::DONE.into()),
            ..self
        }
    }
}

/// An exact price: quote atoms per base atom as a fraction.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
)]
pub struct RatioInput {
    pub quote: u64,
    pub base: u64,
}

/// An order as the person enters it. `side`: BUY or SELL. `kind`: STANDARD
/// or POST_ONLY. `mode`: SPOT, or MARGIN (it pays from the person's margin
/// account of the market and BORROWS, AT ITS POSTING, what that lacks).
/// `amount`: base atoms. `expires` and `auto` are the CLIENT's: not sent to
/// the service.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct OrderInput {
    pub market: u32,
    pub mode: String,
    pub side: String,
    pub amount: u64,
    pub limit: RatioInput,
    pub kind: String,
    pub expires: Option<u32>,
    pub auto: bool,
}

/// A stop as the person arms it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StopInput {
    pub market: u32,
    pub side: String,
    pub trigger: RatioInput,
    pub amount: u64,
    pub worst_price: RatioInput,
    pub at_least: u64,
    pub auto: bool,
}

interface! {
    pub trait Api = "ex" {
        fn login(user: String, service: String, chain: String);
        /// THE VIEW'S LIVE QUERY: `query` is a request prepared against the
        /// schema this plugin publishes ([`live::SCHEMA`]); it is answered
        /// now and again whenever what it selects changes. Naming a market
        /// (or a page of history) in it is the navigation that has the
        /// plugin hold it. The exchange's own view only, as everything below.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;
        /// Asks the wallet's plugin for the read grant.
        fn request_read() -> Receipt;
        /// ONE transaction: `ex.open(token)`, the wallet's payment from the
        /// person's balance into their exchange balance, `ex.report(token)`.
        /// `target`: SPOT; or MARGIN, with `market`: the same and then
        /// `ex.toMargin(market, token, amount)`, into the person's margin
        /// account of that market.
        fn deposit(token: u32, amount: u64, target: String, market: Option<u32>, standing: bool) -> Receipt;
        /// The person's own transfer out of the exchange balance, asked of
        /// the wallet's plugin, then `ex.report(token)`.
        fn withdraw(token: u32, amount: u64) -> Receipt;
        /// ONE transaction: a new market of two tokens with its first
        /// liquidity (`ex.createMarket`), paid from the person's exchange
        /// balance; for what that lacks of either token, first
        /// `ex.open(token)` and the wallet's payment of the rest from the
        /// person's balance into their exchange balance (each asked of the
        /// wallet's plugin: the person approves it there). A payment
        /// declined, or the market refused: nothing has moved.
        /// `base_name`, `quote_name`: the short names the creator gives
        /// the two tokens in this market (0 to 8 characters, each a capital
        /// letter or a digit; none or "": no name). A text that is no name
        /// is REFUSED `bad name`, kind BAD_NAME: one of more than 8 bytes
        /// by the plugin (the action cannot pack it: [`ShortName`]), before
        /// anybody is asked to pay; another by the service. The five older
        /// arguments alone are read as before: no names.
        fn create_market(base: u32, quote: u32, base_amount: u64, quote_amount: u64, fee_ppm: u32, base_name: Option<NameText>, quote_name: Option<NameText>) -> Receipt;
        fn place_limit(order: OrderInput) -> Receipt;
        /// `mode`: none or SPOT; MARGIN: from the person's margin account
        /// of the market, borrowing what that lacks.
        fn take(market: u32, side: String, amount: u64, worst_price: RatioInput, at_least: u64, mode: Option<String>) -> Receipt;
        fn cancel(order: u64) -> Receipt;
        fn cancel_all(market: u32) -> Receipt;
        fn claim(order: u64) -> Receipt;
        /// Sets, changes or clears (none) this device's expiration of a
        /// resting order. No transaction.
        fn set_expiry(order: u64, expires: Option<u32>, auto: bool) -> Receipt;
        /// Arms a stop on this device. No transaction of the placing's own.
        /// A stop that is ALREADY PAST ITS PRICE where the device has a live
        /// picture of its market is looked at in this call, as at a change
        /// of the pool: with the person's switch on, its ONE take leaves
        /// here, within its worst price; off, it asks at once.
        fn place_stop(stop: StopInput) -> Receipt;
        fn cancel_stop(id: String) -> Receipt;
        /// THE PERSON'S PRESS ON A STOP THAT ASKS (state ASK, on the stop's
        /// own device, `Stop.here`; any other, and one of another device,
        /// is REFUSED `no stop`): ONE transaction of exactly the take the
        /// stop's record says, and its receipt. The plugin keeps the stop's
        /// record by what the take's own answer says, as it does for a take
        /// it sends by itself; the view keeps no book of it. DONE: the
        /// stop is DONE with this transaction. COLLECTED: nothing was sold
        /// or bought; the stop still asks, `Stop.collected` says for how
        /// many, and the same press sends it again. Applied with no word of
        /// done (`outcome` none or UNREAD): the stop is SENT with this
        /// transaction, never shown as done and not sent again. REFUSED:
        /// the stop still asks; BUT WHERE NO REPLY CAME (the host's
        /// unknown-outcome kind: the take left this device and may be in
        /// a block all the same) the stop is SENT, its result not known
        /// (`Stop.unknown`), and no press sends it again.
        fn send_stop(id: String) -> Receipt;
        /// THE PERSON PUTS AWAY A STOP WHOSE RESULT IS NOT KNOWN
        /// (`Stop.unknown`; any other is REFUSED `no stop`). No
        /// transaction. The stop ends as what it is, state DISMISSED:
        /// sent, result not known; never DONE, and never CANCELLED, which
        /// is of a stop that was not sent. Its record leaves the device
        /// as every ended stop's does.
        fn dismiss_stop(id: String) -> Receipt;
        /// The one wake-up: does what is due. Reads nothing from the node.
        fn tick() -> bool;
        /// THE ONE QUESTION: the host asks the person, in the host's own
        /// sentences, whether the exchange may send by itself (the host's
        /// "Background transactions"), with the exchange's purposes set
        /// apart as the exchange's own. Asked for by this call alone,
        /// which the person's press in the exchange's own view makes:
        /// never at a view's opening, never by the plugin itself. True: it
        /// is on now (it was already, or the person allowed it):
        /// `autoPermission` says true, and WHAT IS ALREADY DUE GOES IN THIS
        /// CALL, as it would by itself: an order past its time is
        /// cancelled, and a stop whose price the pool of a live market has
        /// reached is sent. False: it is not, and nothing is sent. The
        /// person said no, now or earlier (after a no the host asks nobody
        /// again: only its own settings turn it on); or closed the
        /// question; or the host could not ask.
        fn allow_auto() -> bool;
        fn enter_pool(market: u32, base: u64, quote: u64, at_least: u64) -> Receipt;
        fn exit_pool(market: u32, shares: u64, at_least_base: u64, at_least_quote: u64) -> Receipt;
        /// Erases the device's cached history, trades, candles and pool points.
        fn forget_history() -> bool;
        /// THE PERSON ASKS for the picture to be read again (the button of
        /// a view that is not live). It answers nothing to draw.
        fn refresh() -> bool;
        /// From the person's exchange balance into their margin account of
        /// `market` (`ex.toMargin`). Funds of the token owed pay the loan
        /// back first.
        fn to_margin(market: u32, token: u32, amount: u64) -> Receipt;
        /// Out of the margin account into the exchange balance
        /// (`ex.toSpot`). What a loan needs as collateral cannot leave.
        fn to_spot(market: u32, token: u32, amount: u64) -> Receipt;
        /// Out of the margin account into the person's own balance, in ONE
        /// transaction: `ex.toSpot`, then the person's own transfer out of
        /// the exchange balance, which the wallet's plugin adds and the
        /// person approves in the wallet's view, as a withdrawal. It is in
        /// their balance when it is applied; declined or refused, nothing
        /// has moved.
        fn withdraw_margin(market: u32, token: u32, amount: u64) -> Receipt;
    }
}
