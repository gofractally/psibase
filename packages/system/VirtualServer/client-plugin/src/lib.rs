//! The resource service's client plugin: `vserver`'s `/client/client-plugin.wasm`.
//!
//! The network bills every transaction to the account that sends it, from
//! that account's FUEL: tokens the resource service holds for it
//! (`vserver.<account>`, type 2 at the token service). This plugin says how
//! much fuel the user has, and keeps it up: before a transaction is signed
//! the client's broker asks it `top_up(tx)`, and if billing is on, the user
//! has auto-fill on and the fuel is below the chosen part of the level it is
//! topped up to, it adds a refill to
//! the transaction: a transfer from the user's balance into their fuel,
//! which is the WALLET's action and is added by the wallet's plugin
//! (`tokens.refuel`: at most what is missing, no more than the user has),
//! and this service's own `refresh_res`, which raises the CPU limit of the
//! very transaction the refill travels in to what the fuel then affords.
//!
//! FUEL IS IN TWO PLACES (gofractally/psibase#2408). The account's CREDIT
//! with the resource service is what its transactions are charged to: a
//! figure in the service's own table, lowered by each transaction with no
//! token moved. What is bought arrives in the account's FUEL ESCROW at the
//! token service and waits there until the service takes it, all at once,
//! into the credit. What the user has is both; `fuel()` says each.
//!
//! THE STATEMENT. The service tells an account what each transaction cost
//! it with a UI event, which the network does not keep. This plugin is
//! subscribed to its own service as the user, so it is sent those events
//! while it runs, and writes each down in a table the host keeps for this
//! device (`Charge`): the account's statement, at no cost on the chain.
//! `statement()` reads it back, newest first. What happened while no
//! client of the user's was listening is not in it: an account that needs
//! a complete record has the service keep one (`set_billing_events(1)`,
//! which it pays for), read through the service's `billedHistory`.
//!
//! AUTO-FILL IS THE USER'S OWN SETTING, KEPT ON THE DEVICE (`AutoFill`, a
//! table the host keeps for this device): whether it is on, the percent
//! below which the fuel is filled, and the level it is topped up to.
//! Changing it is no transaction and costs nothing: an account whose fuel
//! ran dry can still turn it on. The chain is asked one thing only, the
//! level the top-up STARTS at: the first fuel the account was given (an
//! invite's fuel, a sign-up's standard buffer), which the token service's
//! history holds and the wallet's plugin reads (`tokens.first_fuel`). With
//! nothing kept on a device: on, below 20 percent, up to that first fuel.
//! The resource service's own `conf_buffer` row (a capacity and a
//! threshold, written by a transaction) is read by nothing here.
//!
//! Nothing here fails the transaction it travels with: whatever cannot be
//! read or afforded adds nothing.

use psibase_client_plugin::{
    self as pcp, envelope, host, interface, method, table, Error, Page, Remote, Result, Table,
};
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use std::cell::RefCell;

pub mod disk;
pub mod live;

pub const SERVICE: &str = "vserver";

/// The memo of the transfer an automatic refill (`top_up`) adds. THIS TEXT
/// IS PINNED where the browser host checks a refill before it is signed:
/// `FUEL_MEMO` in packages/user/Supervisor/ui/src/host/consent.ts, which
/// points back here, and whose test (consent.test.ts) reads this line. A
/// refill with any other memo is refused there: the two change together.
pub const REFILL_MEMO: &str = "Refilling resource buffer";

/// The user's fuel. Amounts are in the billing token's smallest unit, as
/// digits, and as the service writes them (`*_text`).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Fuel {
    /// Whether the network bills at all. Where it does not, the rest is 0.
    pub enabled: bool,
    /// The token fuel is bought with.
    pub token: u32,
    pub balance: String,
    pub balance_text: String,
    /// What a fill brings it to, and what the fuel is a share of: the
    /// TOP-UP LEVEL on this device (the user's own choice here, or the
    /// account's first fuel). 0: neither is known, and nothing is filled.
    pub capacity: String,
    pub capacity_text: String,
    /// Refilled when below this many percent of the top-up level; 0: the
    /// user turned auto-fill off on this device, and nothing is refilled
    /// for them.
    pub threshold_percent: u32,
    /// Of the balance, the credit with the resource service: what
    /// transactions are charged to.
    pub credit: String,
    pub credit_text: String,
    /// Of the balance, what waits in the fuel escrow at the token service
    /// for the resource service to take into the credit.
    pub waiting: String,
    pub waiting_text: String,
    /// The first fuel the account was given, as the chain's history has
    /// it: what the top-up level starts at on every device. "0": the
    /// chain keeps none.
    pub initial: String,
    pub initial_text: String,
    /// The least a top-up level may be chosen as: what the network says
    /// an account needs to act (the service's `newAccountFuel`).
    pub least: String,
    pub least_text: String,
}

/// THE USER'S AUTO-FILL SETTING ON THIS DEVICE: one row, the host's to
/// keep for this user and app. No row: nothing was chosen here, and the
/// defaults stand (`AutoFill::default_setting`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AutoFill {
    /// The row's key: always 0 (one row).
    pub id: u8,
    /// Whether the client fills the fuel for the user at all.
    pub on: bool,
    /// Filled when below this many percent of the top-up level: 1 to 100.
    /// Kept while auto-fill is off: what "on" goes back to.
    pub threshold_percent: u8,
    /// What a fill brings the fuel to, in the billing token's smallest
    /// unit; 0: the account's first fuel (nothing was chosen).
    pub top_up: u64,
    /// When it was last changed here (ms), as the view said it.
    pub at: u64,
}
table!(AutoFill, persistent, u8, |row| row.id);

/// The percent auto-fill starts at where nothing was chosen.
pub const DEFAULT_THRESHOLD_PERCENT: u8 = 20;

impl AutoFill {
    /// With nothing kept on this device: on, below 20 percent, up to the
    /// account's first fuel.
    pub fn default_setting() -> AutoFill {
        AutoFill {
            id: 0,
            on: true,
            threshold_percent: DEFAULT_THRESHOLD_PERCENT,
            top_up: 0,
            at: 0,
        }
    }
    /// What a fill brings the fuel to: the user's own level, or the first
    /// fuel the account was given (`initial`; 0: not known).
    pub fn level(&self, initial: u64) -> u64 {
        if self.top_up > 0 {
            self.top_up
        } else {
            initial
        }
    }
    /// The percent a refill is decided with: 0 while auto-fill is off.
    pub fn threshold(&self) -> u64 {
        if self.on {
            self.threshold_percent as u64
        } else {
            0
        }
    }
}

/// The setting as this app's own views read and write it. Amounts are in
/// the billing token's smallest unit, as digits.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
    GraphqlObject,
)]
pub struct Setting {
    pub on: bool,
    pub threshold_percent: u32,
    /// The user's own top-up level; empty: the account's first fuel.
    pub top_up: String,
    /// When it was changed on this device (ms); 0: nothing is kept here,
    /// and these are the defaults.
    pub at: u64,
}

/// What is wrong with a setting, in words; none: it may be kept.
/// `least`: the least a top-up level may be (the network's
/// `newAccountFuel`), in the smallest unit.
pub fn refused(
    threshold_percent: u32,
    top_up: Option<u64>,
    least: u64,
    least_text: &str,
) -> Option<String> {
    if !(1..=100).contains(&threshold_percent) {
        return Some("fuel is filled when below 1 to 100 percent of the top-up level".to_string());
    }
    match top_up {
        Some(0) => Some("a top-up level is more than nothing".to_string()),
        Some(level) if level < least => Some(format!("a top-up level is at least {least_text}: what the network says an account needs to act")),
        _ => None,
    }
}

/// What one transaction cost the user, as the service said it in its
/// billing event (`psibase::services::virtual_server::Billed`), with the
/// block it was said in. Kept by the host, for this device: the statement.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Charge {
    /// The account, as its number.
    pub account: u64,
    /// The key's order: the newest first (`newest_first`).
    pub newest_first: u64,
    pub block: u32,
    /// Charged to one of the account's named reserves, and `credit` is
    /// that reserve's.
    pub reserve: bool,
    pub net_bytes: u64,
    pub cpu_ns: u64,
    /// The net of the objective state it stored, in billed bytes: added
    /// less removed (gofractally/psibase#2437).
    pub disk_bytes: i64,
    /// What each cost, in the billing token's smallest unit; for disk,
    /// the one charge for a net increase, or (negative) the one refund,
    /// after the fee, for a net decrease.
    pub net_cost: u64,
    pub cpu_cost: u64,
    pub disk_cost: i64,
    /// What it cost in all; negative: more was refunded for freed state
    /// than was charged.
    pub cost: i64,
    /// The credit that remained.
    pub credit: u64,
    /// The billed bytes its writes added to objective state, and those
    /// they removed.
    pub disk_added: u64,
    pub disk_removed: u64,
    /// The billed bytes it wrote to the write-only database. Not charged.
    pub write_only_bytes: u64,
    /// What it did to the account's disk, in billed bytes: used from the
    /// reservation (at no cost), used beyond it (bought from the market),
    /// reserved, given back, freed into the reservation, removed beyond
    /// the bytes paid for (to the pool), and made reserved from the pool.
    pub disk_from_reserve: u64,
    pub disk_from_market: u64,
    pub disk_bought: u64,
    pub disk_sold: u64,
    pub disk_freed: u64,
    pub disk_pooled: u64,
    pub disk_redeemed: u64,
    /// The curve's price of what was bought and used from the market, and
    /// the surge fee on it.
    pub disk_curve: u64,
    pub disk_surge: u64,
    /// The account's disk after it: reserved bytes, bytes paid for, the
    /// reservation's cost basis and the cost of the disk in use.
    pub reserved: u64,
    pub paid: u64,
    pub cost_basis: u64,
    pub cost_in_use: u64,
}
table!(Charge, persistent, (u64, u64), |row| (
    row.account,
    row.newest_first
));

/// What the network charges now, as its resource service says it: the same
/// for every account, and nobody's own. Network and CPU are priced per
/// billable unit (so many bytes, so many nanoseconds), in the billing
/// token's smallest unit; storage by a curve, said as the service writes
/// an amount of the token.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Prices {
    /// Bytes in one billable unit of network use, and what one costs.
    pub net_unit: u64,
    pub net_price: u64,
    /// How much of the network's capacity is in use, of late: a percentage as the service writes it.
    pub net_usage_pct: String,
    /// Nanoseconds in one billable unit of CPU time, and what one costs.
    pub cpu_unit: u64,
    pub cpu_price: u64,
    pub cpu_usage_pct: String,
    /// What 1024 bytes of storage cost now, in the billing token.
    pub disk_kib: String,
    /// How much of the storage for sale is taken: a percentage.
    pub disk_usage_pct: String,
}

/// The key's second part for the `n`th billing event of `block`.
pub fn newest_first(block: u32, n: usize) -> u64 {
    u64::MAX - (((block as u64) << 16) | (n as u64).min(0xffff))
}

/// The data of a UI event of the service's event bit `bit` in what a
/// subscriber is sent (a packed body: the service, the type, the data), if
/// that is what the body is: a UI event is the kind bit 56.
pub fn event_data(body: &[u8], bit: u64) -> Option<&[u8]> {
    let u16_at =
        |at: usize| Some(u16::from_le_bytes(body.get(at..at + 2)?.try_into().ok()?) as usize);
    let fixed = u16_at(0)?;
    if fixed < 18 {
        return None;
    }
    let ty = u64::from_le_bytes(body.get(10..18)?.try_into().ok()?);
    if ty != (1 << 56) | bit {
        return None;
    }
    body.get(2 + u16_at(18)?..)
}

/// The service's event bits: a transaction's billing, to its payer; the
/// network's figures, to everybody, once a block.
pub const BILLED: u64 = 1;
pub const SUMMARY: u64 = 2;

/// The billing event in what a subscriber is sent, if that is what it is:
/// 201 bytes, the fields of `Charge` from `account` to `cost_in_use` in
/// little-endian (`psibase::services::virtual_server::Billed::pack`; the
/// test below reads the bytes the service's own test writes).
pub fn billed(body: &[u8], block: u32, n: usize) -> Option<Charge> {
    let data = event_data(body, BILLED)?;
    if data.len() != 201 || data[8] > 1 {
        return None;
    }
    let u = |at: usize| u64::from_le_bytes(data[at..at + 8].try_into().unwrap());
    Some(Charge {
        account: u(0),
        newest_first: newest_first(block, n),
        block,
        reserve: data[8] == 1,
        net_bytes: u(9),
        cpu_ns: u(17),
        disk_bytes: u(25) as i64,
        net_cost: u(33),
        cpu_cost: u(41),
        disk_cost: u(49) as i64,
        cost: u(57) as i64,
        credit: u(65),
        disk_added: u(73),
        disk_removed: u(81),
        write_only_bytes: u(89),
        disk_from_reserve: u(97),
        disk_from_market: u(105),
        disk_bought: u(113),
        disk_sold: u(121),
        disk_freed: u(129),
        disk_pooled: u(137),
        disk_redeemed: u(145),
        disk_curve: u(153),
        disk_surge: u(161),
        reserved: u(169),
        paid: u(177),
        cost_basis: u(185),
        cost_in_use: u(193),
    })
}

/// The disk's part of a charge, at `time` (the event does not say when).
pub fn record_of(charge: &Charge, time: u64) -> disk::Record {
    disk::Record {
        block: charge.block,
        time,
        added: charge.disk_added,
        removed: charge.disk_removed,
        from_reserve: charge.disk_from_reserve,
        from_market: charge.disk_from_market,
        bought: charge.disk_bought,
        sold: charge.disk_sold,
        freed: charge.disk_freed,
        pooled: charge.disk_pooled,
        redeemed: charge.disk_redeemed,
        curve: charge.disk_curve as i128,
        surge: charge.disk_surge as i128,
        cost: charge.disk_cost as i128,
        reserved: charge.reserved,
        paid: charge.paid,
        cost_basis: charge.cost_basis as i128,
        cost_in_use: charge.cost_in_use as i128,
    }
}

interface! {
    pub trait Api = "vserver" {
        fn login(user: String, service: String, chain: String);
        /// A LIVE QUERY of this app's own view: `query` is a request
        /// prepared against the schema this plugin publishes
        /// (`schema.bin`; [`live::Root`]); it is answered at once and
        /// again whenever its answer changes (the service's billing and
        /// block events, the plugin's own commands, the wallet's word of
        /// the fuel escrow). Nothing is read because time passed. For
        /// this app's own view.
        fn live(query: Vec<u8>) -> pcp::live::Live;
        /// THE PERSON'S "read again": everything the open live queries
        /// select is read anew, the network's billing set-up included,
        /// and each is answered again if its answer differs. An intent of
        /// this app's own view, made on a press; it answers nothing, and
        /// nothing calls it by itself.
        fn read_again();
        /// The signed-in user's fuel, read from the node now.
        fn fuel() -> Fuel;
        /// The landing page's card: the user's fuel in a line.
        fn card() -> pcp::card::Card;
        /// The user's statement on this device: what each of the last
        /// `count` transactions (at most 100) cost, newest first, as the
        /// service said it while this client was listening.
        fn statement(count: u32) -> Vec<Charge>;
        /// What the network charges now for network use, CPU time and
        /// storage. Nobody's own: answered to anybody, signed in or not.
        fn prices() -> Prices;
        /// Fills the user's fuel to its top-up level now, from their balance
        /// of the billing token (as much as they have): one transaction of
        /// the wallet's transfer and this service's `refresh_res`. For
        /// this app's own view. Answers the transaction's id; empty:
        /// nothing was missing, or nothing to buy it with.
        fn fill() -> String;
        /// The user's auto-fill setting on this device: for this app's own
        /// views. `at` 0: nothing is kept here; these are the defaults.
        fn auto_fill() -> Setting;
        /// Keeps the user's auto-fill setting ON THIS DEVICE: whether the
        /// client fills the fuel, below what percent (1 to 100) of the
        /// top-up level, and that level in the billing token's smallest
        /// unit as digits (empty: the account's first fuel). `at`: when
        /// (ms). NO TRANSACTION: nothing is sent and nothing is paid.
        /// For this app's own view.
        fn set_auto_fill(on: bool, threshold_percent: u32, top_up: String, at: u64);
        /// What a transaction that adds `bytes` billed bytes of objective
        /// storage, net, is charged for them now: the amount as the
        /// service writes it, with the billing token's decimals, and the
        /// token's label ("0.0153 psi"). For any plugin or view: a plugin
        /// can query only its own service, and this is how another one
        /// shows a price.
        /// A row's billed bytes are what the node counts it as
        /// (`psibase::storage_cost(key, value)`; the service's query
        /// `rowCost`),
        /// and a transaction is charged once, for the net of the rows it
        /// adds and removes. Empty: the network does not bill.
        fn disk_cost(bytes: u64) -> String;
        /// What every account sees of the network's resources: the price
        /// now of CPU time, network use and disk, the disk surge fee, and
        /// what the network's disk is allocated to. Nobody's own:
        /// answered to anybody, signed in or not. `billing` false: the
        /// network does not bill, and nothing has a price.
        fn overview() -> disk::Overview;
        /// The bars every chart draws over a range of `days` (7, 30, 90 or
        /// 365: 84 bars of 2 hours, 90 of 8 hours, 90 of a day, 92 of 4
        /// days), oldest first, the last one the bar still open: each
        /// price (disk per MB, CPU per ms, network per kB) at the bar's
        /// start and end with its highest and lowest, and the disk's
        /// allocation at its end. One query. Nobody's own.
        fn bars(days: u32) -> Vec<disk::Bar>;
        /// The network's settings, to read: each with its value in plain
        /// words. Nobody's own.
        fn params() -> Vec<disk::Param>;
        /// The signed-in account's disk: what it holds reserved and in
        /// use, what the reservation cost, and what giving it back pays
        /// now. For this app's own view (and the landing page).
        fn holding() -> disk::Holding;
        /// What reserving `bytes` costs now, in its three parts, and what
        /// giving `bytes` back pays now: for the signed-in account, or for
        /// nobody (the market's price alone). An estimate, and it says so.
        fn quote(bytes: u64) -> disk::Quote;
        /// What each of the signed-in account's transactions did to its
        /// disk, newest first: `count` of them (at most 100), older than
        /// `before` (a cursor an earlier answer gave; empty: the newest).
        /// The network keeps these only for an account that asked it to
        /// (`holding().history_on`, `keep_history`): for any other, none.
        fn history(count: u32, before: String) -> disk::History;
        /// The signed-in account's disk at the end of each bar of a range
        /// of `days`, oldest first, from its kept records (the newest
        /// 1,000): empty for an account that keeps no history.
        fn own_bars(days: u32) -> Vec<disk::OwnBar>;
        /// Has the network keep (or stop keeping) a record of what each of
        /// the signed-in account's transactions cost and did to its disk:
        /// the service's `set_billing_events`. Each kept record costs
        /// `holding().history_price_text`. For this app's own view.
        /// Answers the transaction's id.
        fn keep_history(on: bool) -> String;
        /// Reserves `bytes` of disk for the signed-in account, at the
        /// price the curve has when the transaction is applied (`quote`
        /// is the estimate), paid from its fuel. Where the fuel does not
        /// cover the estimate, what is missing is moved from the account's
        /// balance of the billing token in the same transaction. For this
        /// app's own view. Answers the transaction's id.
        fn reserve(bytes: u64) -> String;
        /// Gives `bytes` of the signed-in account's reservation back to
        /// the market: its fuel is credited what `quote` estimates. For
        /// this app's own view. Answers the transaction's id.
        fn give_back(bytes: u64) -> String;
        /// From the client's broker, before a transaction of the user's is
        /// signed: adds a refill, if one is due, to the transaction the
        /// broker opened for it (`host::callers_transaction`).
        /// Answers what it added in words; empty: nothing.
        fn top_up() -> String;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "vserver.events" {
            /// The signed-in account's disk changed by this client's own
            /// command: read `holding`, `history` and the overview again.
            fn disk_changed();
            /// A transaction the signed-in account paid for was applied,
            /// as the service's billing event says it: the account's disk
            /// and fuel after it, to show with no query.
            fn billed(live: disk::AfterBilled);
            /// The network's figures as of a new block, as the service
            /// says them once a block: the overview, to show with no query.
            fn network(overview: disk::Overview);
        }
    }
}

fn emit() -> events::api::Proxy<pcp::Notify> {
    events::api::Proxy(pcp::Notify::views())
}

/// An amount in the smallest unit as the service writes it.
fn written(units: u64, decimals: usize) -> String {
    if decimals == 0 {
        return units.to_string();
    }
    let digits = format!("{units:0>width$}", width = decimals + 1);
    let (whole, fraction) = digits.split_at(digits.len() - decimals);
    format!("{whole}.{fraction}")
}

/// A transaction's id as the view reads it: the 32 bytes in hex, and no
/// text where the host was told no id.
fn id_text(id: Option<[u8; 32]>) -> String {
    id.map(|id| id.iter().map(|b| format!("{b:02x}")).collect())
        .unwrap_or_default()
}

/// The plugin's own write was applied: what it holds changes from what it
/// wrote, as of the block the transaction was applied in. Nothing is read
/// again to learn of it, and an answer of an earlier block no longer
/// replaces it.
fn wrote(applied: &host::Applied, change: impl FnOnce((u64, u64, u64)) -> (u64, u64, u64)) {
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        if let Some((held, _)) = h.resources {
            h.resources = Some((change(held), pcp::now_ms()));
        }
        if applied.block.is_some() {
            h.stamp = applied.block.clone();
        }
    });
}

fn percent(balance: u64, capacity: u64) -> u64 {
    if capacity == 0 {
        return 0;
    }
    (balance as u128 * 100 / capacity as u128).min(999) as u64
}

/// A command is this app's own view's to give.
fn own_view() -> Result<()> {
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("this is for the Resources app's own view"));
    }
    if host::user().is_empty() {
        return Err(Error::of(pcp::kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(())
}

/// The signed-in account, for what is an account's own to see: asked by
/// this app's view (or the landing page).
async fn own_account() -> Result<String> {
    if !pcp::card::for_this_caller() {
        return Err(Error::new("an account's disk is its own to see"));
    }
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(pcp::kind::NOT_SIGNED_IN, "sign in first"));
    }
    let (enabled, token) = billing().await?;
    if token.is_none() || !enabled {
        return Err(Error::new(
            "this network does not bill: no disk is sold or reserved",
        ));
    }
    Ok(user)
}

/// What was read, and when: a transaction does not cost two queries.
#[derive(Default)]
struct Held {
    /// Billing: (enabled, token), read at (ms).
    billing: Option<((bool, Option<u32>), u64)>,
    /// (balance, capacity, threshold percent), read at (ms).
    resources: Option<((u64, u64, u64), u64)>,
    /// Of the balance, what waits in the fuel escrow; the rest is credit.
    waiting: u64,
    /// The least a top-up level may be (`newAccountFuel`), as last read.
    least: u64,
    /// The first fuel `user` was given, once read: it never changes.
    initial: Option<(String, u64)>,
    /// The task that keeps the statement runs.
    listening: bool,
    /// The block what is held of the resources is as of.
    stamp: Option<pcp::stamp::Stamp>,
    /// What the network's figures are said in, and the use of CPU and
    /// network, as the overview was last read: a block's `Summary` is
    /// said with them.
    scale: Option<(disk::Scale, String, String)>,
    /// The billing token and the fee on giving back, as the holding was
    /// last read: a billing event is said with them.
    said_in: Option<(disk::Token, u64)>,
    /// Who what is held here was read for.
    user: String,
    /// The billing token's decimal places, as the fuel was last read.
    decimals: usize,
    /// The wallet's live answer of the fuel escrow it holds for the
    /// account, for as long as this is kept ([`watch_escrow`]).
    escrow: Option<(String, pcp::live::Watch, Option<Vec<u8>>)>,
}

thread_local! {
    static HELD: RefCell<Held> = RefCell::new(Held::default());
}

/// The network's billing is set up once: asked again after five minutes.
const BILLING_FRESH_MS: u64 = 300_000;
/// A transaction uses little fuel next to the threshold's margin: what
/// was read is good for this long, and is forgotten after a refill.
const RESOURCES_FRESH_MS: u64 = 10_000;

fn data(answer: &str) -> Result<serde_json::Value> {
    let value: serde_json::Value = serde_json::from_str(answer)
        .map_err(|e| Error::new(format!("the resource service's answer: {e}")))?;
    if let Some(error) = value["errors"].get(0) {
        return Err(Error::new(format!(
            "the resource service: {}",
            error["message"].as_str().unwrap_or("refused the query")
        )));
    }
    Ok(value["data"].clone())
}

/// An amount as the service writes it ("12.3456", or a record holding
/// that) in the token's smallest unit: its digits.
fn units(value: &serde_json::Value) -> Result<(u64, String)> {
    let text = match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Number(number) => number.to_string(),
        other => return Err(Error::new(format!("not an amount: {other}"))),
    };
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || text.chars().any(|c| !(c.is_ascii_digit() || c == '.')) {
        return Err(Error::new(format!("not an amount: {text}")));
    }
    Ok((
        digits
            .parse()
            .map_err(|_| Error::new(format!("not an amount: {text}")))?,
        text,
    ))
}

/// The prices in the resource service's answer. A network that does not
/// bill has no pricing: said as that.
pub fn prices_of(data: &serde_json::Value) -> Result<Prices> {
    let (net, cpu, disk) = (
        &data["networkPricing"],
        &data["cpuPricing"],
        &data["diskPricing"],
    );
    if net.is_null() || cpu.is_null() {
        return Err(Error::new("this network has no prices: it does not bill"));
    }
    let number = |value: &serde_json::Value| {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
            .unwrap_or(0)
    };
    let text = |value: &serde_json::Value| match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    };
    Ok(Prices {
        net_unit: number(&net["billableUnit"]),
        net_price: number(&net["pricePerUnit"]),
        net_usage_pct: text(&net["avgUsagePct"]),
        cpu_unit: number(&cpu["billableUnit"]),
        cpu_price: number(&cpu["pricePerUnit"]),
        cpu_usage_pct: text(&cpu["avgUsagePct"]),
        disk_kib: text(&data["diskCost"]),
        disk_usage_pct: text(&disk["utilizationPct"]),
    })
}

async fn billing() -> Result<(bool, Option<u32>)> {
    let now = pcp::now_ms();
    if let Some((held, at)) = HELD.with(|h| h.borrow().billing) {
        if now.saturating_sub(at) < BILLING_FRESH_MS {
            return Ok(held);
        }
    }
    let data = data(&host::query("query { getBillingConfig { enabled token } }").await?)?;
    let config = &data["getBillingConfig"];
    let read = (
        config["enabled"].as_bool().unwrap_or(false),
        config["token"].as_u64().map(|t| t as u32),
    );
    HELD.with(|h| h.borrow_mut().billing = Some((read, now)));
    Ok(read)
}

/// The quote for `bytes`, for whoever is signed in (or nobody).
async fn quote(bytes: u64) -> Result<disk::Quote> {
    let (enabled, token) = billing().await?;
    if token.is_none() || !enabled {
        return Err(Error::new("this network does not bill: disk has no price"));
    }
    // An account's own surge and reservation are its own: named only for
    // its own view. Anyone else is quoted the market's price.
    let user = if pcp::card::for_this_caller() {
        host::user()
    } else {
        String::new()
    };
    disk::quote_of(
        bytes,
        &data(&host::query(disk::quote_query(bytes, &user)).await?)?,
    )
}

/// An amount as the service wrote it, with the billing token's label.
pub fn priced(amount: &str, label: &str) -> String {
    if label.is_empty() {
        amount.to_string()
    } else {
        format!("{amount} {label}")
    }
}

/// `diskCost` of `bytes`, with the billing token's label.
async fn disk_quote(field: &str, bytes: u64) -> Result<String> {
    let (enabled, token) = billing().await?;
    if token.is_none() || !enabled {
        return Ok(String::new());
    }
    let data = data(
        &host::query(&format!(
            "query {{ {field}(bytes: {bytes}) billingToken {{ label }} }}"
        ))
        .await?,
    )?;
    let (_, amount) = units(&data[field])?;
    Ok(priced(
        &amount,
        data["billingToken"]["label"].as_str().unwrap_or(""),
    ))
}

/// The first fuel the user was given, in the smallest unit; 0: the chain
/// keeps none. Asked of the wallet's plugin once (the token service's
/// history holds it, and a plugin queries only its own service), and held:
/// it never changes.
async fn initial(user: &str, token: u32) -> Result<u64> {
    if let Some((_, held)) = HELD
        .with(|h| h.borrow().initial.clone())
        .filter(|(of, _)| of == user)
    {
        return Ok(held);
    }
    let wallet = tokens_client_api::api::Proxy(Remote::new(tokens_client_api::SERVICE));
    let said = wallet.first_fuel(token).await?;
    let units: u64 = if said.is_empty() {
        0
    } else {
        said.parse()
            .map_err(|_| Error::new("the wallet's answer is not an amount"))?
    };
    HELD.with(|h| h.borrow_mut().initial = Some((user.to_string(), units)));
    Ok(units)
}

/// The user's setting on this device, or the defaults.
async fn setting() -> Result<AutoFill> {
    Ok(Table::<AutoFill>::new()
        .get(&0)
        .await?
        .unwrap_or_else(AutoFill::default_setting))
}

/// The user's fuel, what it is topped up to and the percent below which
/// it is (0: auto-fill is off), with the fuel's text. The fuel is the
/// chain's; the other two are the device's setting, read each time (it is
/// the host's own table: no query).
async fn resources(user: &str, token: u32, fresh: bool) -> Result<((u64, u64, u64), String)> {
    let now = pcp::now_ms();
    // Where the first fuel cannot be read (a wallet that does not say it,
    // a history still being indexed) the user's own level still stands;
    // without one there is nothing to fill to.
    let set = setting().await?;
    let level = match set.top_up {
        0 => initial(user, token).await.unwrap_or(0),
        level => level,
    };
    let threshold = set.threshold();
    if !fresh {
        if let Some(((balance, _, _), at)) = HELD.with(|h| h.borrow().resources) {
            if now.saturating_sub(at) < RESOURCES_FRESH_MS {
                return Ok(((balance, level, threshold), String::new()));
            }
        }
    }
    // (The account's name is the host's word: letters, digits and dashes.)
    let query = format!(
        r#"query {{ userResources(account: "{user}") {{ balance escrow }} newAccountFuel }}"#
    );
    // Read with the block the answer is of. (A client without that
    // service: the plain query, whose answer says no block.)
    let answer = match host::read(query.clone()).await {
        Ok(answer) => answer,
        Err(_) => pcp::stamp::Stamped {
            body: host::query(query).await?.into_bytes(),
            block: None,
        },
    };
    let text = String::from_utf8(answer.body)
        .map_err(|_| Error::new("the resource service's answer is not text"))?;
    let data = data(&text)?;
    let row = &data["userResources"];
    let (balance, balance_text) = units(&row["balance"])?;
    let read = (balance, level, threshold);
    let waiting = units(&row["escrow"]).map_or(0, |(waiting, _)| waiting);
    let least = units(&data["newAccountFuel"]).map_or(0, |(least, _)| least);
    // An answer of an earlier block than what is held (the user's own
    // fill, applied since) is dropped: what is held stands.
    let decimals = balance_text
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let kept = HELD.with(|h| {
        let mut h = h.borrow_mut();
        h.least = least;
        h.decimals = decimals;
        // (Fuel is used by every transaction, so an answer is never
        // compared with what was written: one of the write's block or
        // later replaces what is held, one below it is dropped.)
        match (
            pcp::stamp::order(h.stamp.as_ref(), answer.block.as_ref()),
            h.resources,
        ) {
            (pcp::stamp::Order::Older, Some(((held, _, _), _))) => {
                h.resources = Some(((held, level, threshold), now));
                Some(held)
            }
            _ => {
                h.resources = Some((read, now));
                h.waiting = waiting;
                h.stamp = answer.block.clone();
                None
            }
        }
    });
    if let Some(held) = kept {
        return Ok(((held, level, threshold), written(held, decimals)));
    }
    Ok((read, balance_text))
}

/// How much to refill: nothing unless auto-fill is on (`threshold_percent`
/// not 0) and the fuel is below that percent of the top-up level
/// (`capacity`); then what is missing to the level.
pub fn refill(balance: u64, capacity: u64, threshold_percent: u64) -> u64 {
    if threshold_percent == 0
        || (balance as u128) >= (capacity as u128) * (threshold_percent as u128) / 100
    {
        return 0;
    }
    capacity.saturating_sub(balance)
}

/// The user was charged: what is held of their fuel follows, without a
/// read. (A charge to a named reserve is not the main fuel's.)
fn charged(charge: &Charge) {
    if charge.reserve {
        return;
    }
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        let waiting = h.waiting;
        if let Some(((balance, capacity, threshold), at)) = h.resources {
            // The event says the credit that remains; what waited still
            // waits, unless the credit grew by more than was refunded:
            // then the service took it.
            let before = balance.saturating_sub(waiting);
            let taken = charge.cost >= 0 && charge.credit > before;
            let waiting = if taken { 0 } else { waiting };
            h.waiting = waiting;
            h.resources = Some((
                (charge.credit.saturating_add(waiting), capacity, threshold),
                at,
            ));
        }
    });
}

/// The user's fuel as the plugin holds it now (after a billing event was
/// taken: [`charged`]), with no read; none: nothing is held of it.
fn fuel_held() -> Option<Fuel> {
    HELD.with(|h| {
        let h = h.borrow();
        let ((enabled, token), _) = h.billing?;
        let ((balance, capacity, threshold), _) = h.resources?;
        let token = token.filter(|_| enabled)?;
        let waiting = h.waiting.min(balance);
        let credit = balance - waiting;
        let first = h.initial.as_ref().map_or(0, |(_, units)| *units);
        let text = |units: u64| written(units, h.decimals);
        Some(Fuel {
            enabled,
            token,
            balance: balance.to_string(),
            balance_text: text(balance),
            capacity: capacity.to_string(),
            capacity_text: text(capacity),
            threshold_percent: threshold as u32,
            credit: credit.to_string(),
            credit_text: text(credit),
            waiting: waiting.to_string(),
            waiting_text: text(waiting),
            initial: first.to_string(),
            initial_text: text(first),
            least: h.least.to_string(),
            least_text: text(h.least),
        })
    })
}

/// The wallet's prepared query of what THIS app holds for the signed-in
/// account in the billing token: the fuel escrow's row.
mod escrow {
    psio_pql_macros::pql_query! {
        pub mod held,
        schema = "../../../user/Tokens/client-plugin/api/schema.bin",
        query = "query($tokens: [Int!]!) { heldBy(tokens: $tokens) { rows { tokenId kind tag amount } more } }",
    }
}

/// KEEPS THE WALLET'S LIVE ANSWER OF THE FUEL ESCROW OPEN for `user`
/// (once): the escrow is a row of the token service, whose events the
/// wallet's plugin follows; this service says nothing when somebody
/// refills an account's fuel. An answer that differs from the one before
/// says the escrow changed: what is held of the fuel is void, and the
/// queries that select it read it again. If the wallet ends the query it
/// stays ended (nothing retries on a clock); it is opened again with the
/// next session.
fn watch_escrow(user: &str, token: u32) {
    if HELD.with(|h| {
        h.borrow()
            .escrow
            .as_ref()
            .is_some_and(|(of, _, _)| of == user)
    }) {
        return;
    }
    let Ok(request) = (escrow::held::Variables {
        tokens: vec![token],
    })
    .request() else {
        return;
    };
    let watch = pcp::live::watch(tokens_client_api::SERVICE, request, |item| {
        let Ok(item) = item else {
            return;
        };
        let changed = HELD.with(|h| {
            let mut h = h.borrow_mut();
            let Some((_, _, last)) = h.escrow.as_mut() else {
                return false;
            };
            let changed = last.as_ref().is_some_and(|was| *was != item.answer);
            *last = Some(item.answer);
            if changed {
                h.resources = None;
            }
            changed
        });
        if changed {
            live::own_changed();
        }
    });
    HELD.with(|h| h.borrow_mut().escrow = Some((user.to_string(), watch, None)));
}

/// One subscription to the service as the user: every billing event it is
/// sent is written into the statement and told to the views, and each
/// block's figures of the network are told to the views. Returns when the
/// stream ends.
async fn listen(user: &str, again: bool) -> Result<()> {
    // (The query is what a subscription starts with; its answer is the
    // fuel as of the block the events follow.)
    let mut updates = host::subscribe(format!(
        r#"query {{ userResources(account: "{user}") {{ balanceUnits }} }}"#
    ));
    let mut first = true;
    while let Some(update) = updates.next().await {
        let update = update?;
        live::at_block(update.block);
        if std::mem::take(&mut first) {
            // FOLLOWED from here on. After a subscription that was lost,
            // events may have been missed: everything is read again.
            live::followed(true);
            if again {
                HELD.with(|h| h.borrow_mut().resources = None);
                live::all_changed();
            }
        }
        let mut n = 0;
        for body in &update.events {
            if let Some(figures) = event_data(body, SUMMARY).and_then(disk::summary) {
                if let Some((scale, cpu_usage, net_usage)) = HELD.with(|h| h.borrow().scale.clone())
                {
                    let overview = disk::overview_from(&figures, &scale, &cpu_usage, &net_usage);
                    // (What an open query selects of the network follows, with no read.)
                    live::network(overview.clone());
                    emit().network(overview);
                }
                continue;
            }
            let Some(charge) = billed(body, update.block, n) else {
                continue;
            };
            n += 1;
            charged(&charge);
            Table::<Charge>::new().put(&charge).await?;
            if charge.reserve {
                continue;
            }
            // The account's disk and fuel after it, as the event says
            // them: what an open query selects follows with no read, and
            // the views that still listen are told.
            let said = HELD
                .with(|h| h.borrow().said_in.clone())
                .map(|(token, fee_ppm)| {
                    disk::live_of(
                        &record_of(&charge, pcp::now_ms() / 1000),
                        charge.credit,
                        fee_ppm,
                        &token,
                    )
                });
            live::billed(update.block, said.as_ref(), fuel_held());
            if let Some(said) = said {
                emit().billed(said);
            }
        }
    }
    Ok(())
}

/// Keeps the statement for as long as the instance lives and somebody is
/// signed in: subscribe, listen, and when the stream ends subscribe again
/// (the host holds the next subscription until the node can be asked).
async fn keep_statement() -> Result<()> {
    let mut again = false;
    loop {
        let user = host::user();
        if user.is_empty() {
            HELD.with(|h| h.borrow_mut().listening = false);
            live::followed(false);
            return Ok(());
        }
        let heard = listen(&user, again).await;
        // (The stream ended: nothing is sent until it is made again.)
        live::followed(false);
        again = true;
        if let Err(error) = heard {
            pcp::log(&format!("the billing events are not being heard: {error}"));
            // Refused (billing is not set up, or the query is not this
            // node's): nothing to listen to until the next sign-in.
            if error.kind() == pcp::kind::REFUSED {
                HELD.with(|h| h.borrow_mut().listening = false);
                return Ok(());
            }
        }
    }
}

/// From `login`, and from any call made for a signed-in user: starts the
/// task that keeps the statement. Once.
fn start() {
    if host::user().is_empty() {
        return;
    }
    let first = HELD.with(|h| !std::mem::replace(&mut h.borrow_mut().listening, true));
    if first {
        pcp::spawn(keep_statement());
    }
}

pub struct Vserver;

impl ApiHandler for Vserver {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Another account: what is held of the one before is nobody's
        // now, and every open query is answered for who is signed in.
        let user = host::user();
        HELD.with(|h| {
            let mut h = h.borrow_mut();
            if h.user != user {
                h.user = user;
                h.resources = None;
                h.waiting = 0;
                h.stamp = None;
                h.said_in = None;
                h.escrow = None;
            }
        });
        live::all_changed();
        start();
        Ok(())
    }

    async fn read_again(&self) -> Result<()> {
        if !live::own_view() {
            return Err(Error::new("this is for the Resources app's own view"));
        }
        HELD.with(|h| {
            let mut h = h.borrow_mut();
            h.billing = None;
            h.resources = None;
        });
        live::all_changed();
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<pcp::live::Live> {
        start();
        live::serve(query).await
    }

    async fn statement(&self, count: u32) -> Result<Vec<Charge>> {
        // The user's own: for this app's view (and the landing page).
        if !pcp::card::for_this_caller() {
            return Err(Error::new("an account's statement is its own to see"));
        }
        if host::user().is_empty() {
            return Err(Error::of(pcp::kind::NOT_SIGNED_IN, "sign in first"));
        }
        start();
        // The table is this user's on this device, newest first.
        let rows = Table::<Charge>::new()
            .range(Page::first(count.min(pcp::page::MAX_PAGE)))
            .await?;
        Ok(rows.nodes().cloned().collect())
    }

    async fn prices(&self) -> Result<Prices> {
        let answer = host::query(
            "query { networkPricing { billableUnit pricePerUnit avgUsagePct } cpuPricing { billableUnit pricePerUnit avgUsagePct } diskPricing { utilizationPct } diskCost(bytes: 1024) }",
        )
        .await?;
        prices_of(&data(&answer)?)
    }

    async fn fuel(&self) -> Result<Fuel> {
        // The user's own: for this app's view (and the landing page).
        if !pcp::card::for_this_caller() {
            return Err(Error::new("an account's fuel is its own to see"));
        }
        let user = host::user();
        if user.is_empty() {
            return Err(Error::of(pcp::kind::NOT_SIGNED_IN, "sign in first"));
        }
        let (enabled, token) = billing().await?;
        let Some(token) = token.filter(|_| enabled) else {
            return Ok(Fuel::default());
        };
        start();
        // (Before the fuel is read: a refill after this read changes the
        // wallet's answer, and the fuel is read again.)
        watch_escrow(&user, token);
        let ((balance, capacity, threshold), balance_text) = resources(&user, token, true).await?;
        let decimals = balance_text
            .split_once('.')
            .map_or(0, |(_, fraction)| fraction.len());
        let (waiting, least) = HELD.with(|h| (h.borrow().waiting.min(balance), h.borrow().least));
        let credit = balance - waiting;
        // (Asked once and held; where it cannot be read, it is not known.)
        let first = initial(&user, token).await.unwrap_or(0);
        Ok(Fuel {
            enabled,
            token,
            balance: balance.to_string(),
            balance_text,
            capacity: capacity.to_string(),
            capacity_text: written(capacity, decimals),
            threshold_percent: threshold as u32,
            credit: credit.to_string(),
            credit_text: written(credit, decimals),
            waiting: waiting.to_string(),
            waiting_text: written(waiting, decimals),
            initial: first.to_string(),
            initial_text: written(first, decimals),
            least: least.to_string(),
            least_text: written(least, decimals),
        })
    }

    async fn card(&self) -> Result<pcp::card::Card> {
        let mut card = pcp::card::Card {
            title: "Resources".to_string(),
            ..Default::default()
        };
        if host::user().is_empty() {
            card.lines.push("Sign in to see your fuel".to_string());
            return Ok(card);
        }
        let fuel = self.fuel().await?;
        if !fuel.enabled {
            card.lines.push("This network does not bill".to_string());
            return Ok(card);
        }
        let (balance, capacity): (u64, u64) = (
            fuel.balance.parse().unwrap_or(0),
            fuel.capacity.parse().unwrap_or(0),
        );
        card.lines.push(match capacity {
            0 => format!("Fuel {}", fuel.balance_text),
            _ => format!(
                "Fuel {} of {} ({}%)",
                fuel.balance_text,
                fuel.capacity_text,
                percent(balance, capacity)
            ),
        });
        if fuel.waiting != "0" {
            card.lines.push(format!(
                "{} is credit, {} waits to be taken into it",
                fuel.credit_text, fuel.waiting_text
            ));
        }
        match fuel.threshold_percent {
            0 => {
                card.lines
                    .push("not refilled for you on this device".to_string());
                if percent(balance, capacity) < 10 {
                    card.notice = "fuel is low".to_string();
                }
            }
            threshold => card.lines.push(format!("refilled when below {threshold}%")),
        }
        Ok(card)
    }

    async fn disk_cost(&self, bytes: u64) -> Result<String> {
        disk_quote("diskCost", bytes).await
    }

    async fn overview(&self) -> Result<disk::Overview> {
        let (enabled, token) = billing().await?;
        if token.is_none() || !enabled {
            return Ok(disk::Overview::default());
        }
        start();
        let (overview, scale) =
            disk::overview_of(&data(&host::query(disk::OVERVIEW_QUERY).await?)?)?;
        HELD.with(|h| {
            h.borrow_mut().scale = Some((
                scale,
                overview.cpu_usage_pct.clone(),
                overview.net_usage_pct.clone(),
            ))
        });
        Ok(overview)
    }

    async fn bars(&self, days: u32) -> Result<Vec<disk::Bar>> {
        let (enabled, token) = billing().await?;
        if token.is_none() || !enabled {
            return Ok(Vec::new());
        }
        disk::bars_of(&data(&host::query(disk::bars_query(days)).await?)?)
    }

    async fn params(&self) -> Result<Vec<disk::Param>> {
        Ok(disk::params_of(&data(
            &host::query(disk::PARAMS_QUERY).await?,
        )?))
    }

    async fn holding(&self) -> Result<disk::Holding> {
        let user = own_account().await?;
        start();
        let data = data(&host::query(disk::holding_query(&user)).await?)?;
        HELD.with(|h| {
            h.borrow_mut().said_in = Some((
                disk::Token::of(&data),
                disk::number(&data["diskParams"]["giveBackFeePpm"]),
            ))
        });
        disk::holding_of(&user, &data)
    }

    async fn quote(&self, bytes: u64) -> Result<disk::Quote> {
        quote(bytes).await
    }

    async fn history(&self, count: u32, before: String) -> Result<disk::History> {
        let user = own_account().await?;
        disk::history_of(&data(
            &host::query(disk::history_query(
                &user,
                count.clamp(1, pcp::page::MAX_PAGE),
                &before,
            ))
            .await?,
        )?)
    }

    async fn own_bars(&self, days: u32) -> Result<Vec<disk::OwnBar>> {
        let user = own_account().await?;
        // The newest kept records, in one query, and the times of the
        // range's bars.
        let history = disk::history_of(&data(
            &host::query(disk::history_query(&user, 1000, "")).await?,
        )?)?;
        if history.rows.is_empty() {
            return Ok(Vec::new());
        }
        let bars = disk::bars_of(&data(&host::query(disk::bars_query(days)).await?)?)?;
        let times: Vec<u32> = bars.iter().map(|bar| bar.time).collect();
        Ok(disk::own_bars(
            &history.rows,
            &times,
            disk::range_of(days).0,
            !history.more,
        ))
    }

    async fn keep_history(&self, on: bool) -> Result<String> {
        own_view()?;
        // The service's `set_billing_events(events: u8)`: 1, the record of
        // each transaction is kept in the history as well; 0, it is not.
        let mut transaction = host::transaction();
        transaction.add(method!("set_billing_events"), psio::to_pssz(&(on as u8,)));
        let applied = transaction.submit().await?;
        live::own_changed();
        emit().disk_changed();
        Ok(id_text(applied.id))
    }

    async fn reserve(&self, bytes: u64) -> Result<String> {
        own_view()?;
        if bytes == 0 {
            return Err(Error::new("say how much disk to reserve"));
        }
        let user = host::user();
        let (enabled, token) = billing().await?;
        let Some(token) = token.filter(|_| enabled) else {
            return Err(Error::new("this network does not bill: disk is not sold"));
        };
        let estimate: u64 = quote(bytes).await?.total.parse().unwrap_or(0);
        let ((fuel, _, _), _) = resources(&user, token, true).await?;
        // What the fuel lacks for it, with a fiftieth of the estimate more:
        // the price is the curve's when the transaction is applied.
        let missing = (estimate.saturating_add(estimate / 50)).saturating_sub(fuel);
        let applied = if missing == 0 {
            let mut transaction = host::transaction();
            transaction.add(method!("buy_disk"), psio::to_pssz(&(bytes,)));
            transaction.submit().await?
        } else {
            // One transaction, opened here: the wallet's plugin adds the
            // transfer into the fuel, this one its own service's actions.
            // It crosses apps, so the client shows it to the user before
            // it is signed.
            let tx = host::open_transaction().await?;
            let wallet = tokens_client_api::api::Proxy(Remote::new(tokens_client_api::SERVICE));
            let added: u64 = wallet
                .refuel(
                    token,
                    missing.to_string(),
                    "Fuel to reserve disk".to_string(),
                )
                .await?
                .parse()
                .unwrap_or(0);
            if fuel.saturating_add(added) < estimate {
                tx.drop().await?;
                return Err(Error::new(
                    "Your fuel and your balance together do not cover this reservation.",
                ));
            }
            tx.add(method!("refresh_res"), psio::to_pssz(&())).await?;
            tx.add(method!("buy_disk"), psio::to_pssz(&(bytes,)))
                .await?;
            tx.submit().await?
        };
        // What was read of the fuel is no longer what is there.
        HELD.with(|h| h.borrow_mut().resources = None);
        live::all_changed();
        emit().disk_changed();
        Ok(id_text(applied.id))
    }

    async fn give_back(&self, bytes: u64) -> Result<String> {
        own_view()?;
        if bytes == 0 {
            return Err(Error::new("say how much disk to give back"));
        }
        let mut transaction = host::transaction();
        transaction.add(method!("sell_disk"), psio::to_pssz(&(bytes,)));
        let applied = transaction.submit().await?;
        HELD.with(|h| h.borrow_mut().resources = None);
        live::all_changed();
        emit().disk_changed();
        Ok(id_text(applied.id))
    }

    async fn fill(&self) -> Result<String> {
        own_view()?;
        let user = host::user();
        let (enabled, token) = billing().await?;
        let Some(token) = token.filter(|_| enabled) else {
            return Err(Error::new(
                "this network does not bill: there is no fuel to buy",
            ));
        };
        let ((balance, capacity, _), _) = resources(&user, token, true).await?;
        if capacity == 0 {
            return Err(Error::new("There is no level to fill to: the network keeps no first fuel for this account, and none is chosen on this device. Choose what to top up to."));
        }
        let missing = capacity.saturating_sub(balance);
        if missing == 0 {
            return Ok(String::new());
        }
        // One transaction, opened here: the wallet's plugin adds the
        // transfer (at most what is missing, no more than the user has),
        // this one its own service's action. It crosses apps, so the
        // client shows it to the user before it is signed.
        let tx = host::open_transaction().await?;
        let wallet = tokens_client_api::api::Proxy(Remote::new(tokens_client_api::SERVICE));
        let added = wallet
            .refuel(
                token,
                missing.to_string(),
                "Filling the resource buffer".to_string(),
            )
            .await?;
        if added == "0" {
            return Ok(String::new());
        }
        tx.add(method!("refresh_res"), psio::to_pssz(&())).await?;
        let applied = tx.submit().await?;
        let added: u64 = added.parse().unwrap_or(0);
        // (`refresh_res` took what was bought, and all that waited, into
        // the credit.)
        HELD.with(|h| h.borrow_mut().waiting = 0);
        wrote(&applied, |(balance, capacity, threshold)| {
            (balance.saturating_add(added), capacity, threshold)
        });
        live::own_changed();
        Ok(id_text(applied.id))
    }

    async fn auto_fill(&self) -> Result<Setting> {
        own_view()?;
        let kept = setting().await?;
        Ok(Setting {
            on: kept.on,
            threshold_percent: kept.threshold_percent as u32,
            top_up: if kept.top_up == 0 {
                String::new()
            } else {
                kept.top_up.to_string()
            },
            at: kept.at,
        })
    }

    async fn set_auto_fill(
        &self,
        on: bool,
        threshold_percent: u32,
        top_up: String,
        at: u64,
    ) -> Result<()> {
        own_view()?;
        let user = host::user();
        let (enabled, token) = billing().await?;
        let Some(token) = token.filter(|_| enabled) else {
            return Err(Error::new(
                "this network does not bill: there is no fuel to keep filled",
            ));
        };
        let text = top_up.trim();
        let level: Option<u64> = match text {
            "" => None,
            digits if digits.bytes().all(|b| b.is_ascii_digit()) => Some(
                digits
                    .parse()
                    .map_err(|_| Error::new("that top-up level is too large"))?,
            ),
            _ => {
                return Err(Error::new(
                    "a top-up level is a whole number of the billing token's smallest unit",
                ))
            }
        };
        // The least a level may be, as the network says it now.
        let (_, balance_text) = resources(&user, token, true).await?;
        let decimals = balance_text
            .split_once('.')
            .map_or(0, |(_, fraction)| fraction.len());
        let least = HELD.with(|h| h.borrow().least);
        if let Some(why) = refused(threshold_percent, level, least, &written(least, decimals)) {
            return Err(Error::new(why));
        }
        // ON THIS DEVICE: one row of the host's own table. Nothing is sent.
        Table::<AutoFill>::new()
            .put(&AutoFill {
                id: 0,
                on,
                threshold_percent: threshold_percent as u8,
                top_up: level.unwrap_or(0),
                at: at.max(1),
            })
            .await?;
        // (The level and the percent are part of what `fuel` says.)
        live::own_changed();
        Ok(())
    }

    async fn top_up(&self) -> Result<String> {
        // Only the client itself asks this, for a transaction it is about
        // to have signed: no app's plugin, no view.
        if host::sender() != envelope::HOST {
            return Err(Error::new(
                "the client asks this before it signs a transaction",
            ));
        }
        let user = host::user();
        if user.is_empty() {
            return Ok(String::new());
        }
        let (enabled, token) = billing().await?;
        let Some(token) = token.filter(|_| enabled) else {
            return Ok(String::new());
        };
        let ((balance, capacity, threshold), _) = resources(&user, token, false).await?;
        let missing = refill(balance, capacity, threshold);
        if missing == 0 {
            return Ok(String::new());
        }
        // The transfer is the wallet's action: its plugin adds it, at most
        // what is missing and no more than the user has.
        let wallet = tokens_client_api::api::Proxy(Remote::new(tokens_client_api::SERVICE));
        let added = wallet
            .refuel(token, missing.to_string(), REFILL_MEMO.to_string())
            .await?;
        if added == "0" {
            return Ok(String::new());
        }
        // This service's own: the CPU limit of the transaction the refill
        // travels in becomes what the fuel then affords. It has no arguments.
        host::join_callers_transaction()
            .await?
            .add(method!("refresh_res"), psio::to_pssz(&()))
            .await?;
        // What was read is no longer what is there.
        HELD.with(|h| h.borrow_mut().resources = None);
        Ok(format!("refilled {added} units of token {token} of fuel"))
    }
}

psibase_client_plugin::export! {
    // (It answers live queries: a request answered more than once.)
    contract: 4,
    interfaces: [api::Tag, events::api::Tag],
    tables: [Charge, AutoFill],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api_dispatch(&Vserver, &m.method, &m.body).await },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refill_is_due_below_the_threshold_and_never_without_auto_fill() {
        // Capacity 1000, refilled below 20 %.
        assert_eq!(refill(200, 1000, 20), 0);
        assert_eq!(refill(199, 1000, 20), 801);
        assert_eq!(refill(0, 1000, 20), 1000);
        // Auto-fill off.
        assert_eq!(refill(0, 1000, 0), 0);
        // Over capacity (it was lowered): nothing, and no underflow.
        assert_eq!(refill(5000, 1000, 100), 0);
        assert_eq!(refill(u64::MAX - 1, u64::MAX, 100), 1);
    }

    #[test]
    fn with_nothing_kept_auto_fill_is_on_below_twenty_percent_up_to_the_first_fuel() {
        let nothing = AutoFill::default_setting();
        assert_eq!(
            (
                nothing.on,
                nothing.threshold_percent,
                nothing.top_up,
                nothing.at
            ),
            (true, 20, 0, 0)
        );
        // An invited account's first fuel (100.0000) and a signed-up one's (13.7500): each is its own level.
        assert_eq!(nothing.level(1_000_000), 1_000_000);
        assert_eq!(nothing.level(137_500), 137_500);
        assert_eq!(
            refill(199_999, nothing.level(1_000_000), nothing.threshold()),
            800_001
        );
        assert_eq!(
            refill(200_000, nothing.level(1_000_000), nothing.threshold()),
            0
        );
        assert_eq!(
            refill(27_499, nothing.level(137_500), nothing.threshold()),
            110_001
        );
        // The chain keeps no first fuel and nothing is chosen: there is no level, and nothing is filled.
        assert_eq!(nothing.level(0), 0);
        assert_eq!(refill(0, nothing.level(0), nothing.threshold()), 0);
    }

    #[test]
    fn the_devices_setting_decides_a_refill() {
        // The user's own level overrides the first fuel, and a fill is to exactly that level.
        let chosen = AutoFill {
            id: 0,
            on: true,
            threshold_percent: 50,
            top_up: 400_000,
            at: 7,
        };
        assert_eq!(chosen.level(1_000_000), 400_000);
        assert_eq!(
            refill(199_999, chosen.level(1_000_000), chosen.threshold()),
            200_001
        );
        assert_eq!(
            199_999 + refill(199_999, chosen.level(1_000_000), chosen.threshold()),
            400_000
        );
        assert_eq!(
            refill(200_000, chosen.level(1_000_000), chosen.threshold()),
            0
        );
        // Off: never, however low the fuel; the percent is kept for when it is turned on again.
        let off = AutoFill {
            on: false,
            ..chosen.clone()
        };
        assert_eq!((off.threshold(), off.threshold_percent), (0, 50));
        assert_eq!(refill(0, off.level(1_000_000), off.threshold()), 0);
        // (What is added is at most what is missing and no more than the balance has: the wallet's `refuel`.)
    }

    #[test]
    fn a_setting_is_refused_in_words() {
        let least = 27_500;
        assert_eq!(refused(20, None, least, "2.7500"), None);
        assert_eq!(refused(1, Some(27_500), least, "2.7500"), None);
        assert_eq!(refused(100, Some(u64::MAX), least, "2.7500"), None);
        assert!(refused(0, None, least, "2.7500")
            .unwrap()
            .contains("1 to 100 percent"));
        assert!(refused(101, None, least, "2.7500")
            .unwrap()
            .contains("1 to 100 percent"));
        assert!(refused(20, Some(0), least, "2.7500")
            .unwrap()
            .contains("more than nothing"));
        assert!(refused(20, Some(27_499), least, "2.7500")
            .unwrap()
            .contains("at least 2.7500"));
    }

    // THE ROW AS THE HOST KEEPS IT, which the browser's host reads to bound a
    // refill before it is signed (packages/user/Supervisor/ui/src/host/
    // transaction.ts `autoFillRowOf`; its test reads these two lines).
    const AUTO_FILL_ROW: &str = "13000123082e0600000000007bf2ec40a2010000";
    const AUTO_FILL_KEY: &str = "00";

    #[test]
    fn the_devices_row_is_these_bytes_under_this_key() {
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let row = AutoFill {
            id: 0,
            on: true,
            threshold_percent: 35,
            top_up: 405_000,
            at: 1_796_385_600_123,
        };
        assert_eq!(hex(&psio::to_pssz(&row)), AUTO_FILL_ROW);
        assert_eq!(
            hex(&psio::to_key(&<AutoFill as pcp::Row>::key(&row))),
            AUTO_FILL_KEY
        );
        assert_eq!(<AutoFill as pcp::Row>::NAME, "AutoFill");
        assert_eq!(
            psio::from_pssz::<AutoFill>(&psio::to_pssz(&row)).unwrap(),
            row
        );
    }

    const BILLED_BYTES: &str = "00000000008f170901710000000000000060e3160000000000a4ffffffffffffffe2000000000000000f0000000000000008fffffffffffffff9ffffffffffffff010000000000000000010000000000005c010000000000002c0100000000000064000000000000009c00000000000000001000000000000000020000000000005c0000000000000007000000000000004000000000000000d20400000000000038000000000000008813000000000000701700000000000070110100000000008038010000000000";

    /// A body as a subscriber is sent it: the service, the type, the data.
    fn body(ty: u64, data: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&18u16.to_le_bytes());
        body.extend_from_slice(&0x1234u64.to_le_bytes());
        body.extend_from_slice(&ty.to_le_bytes());
        body.extend_from_slice(&18u16.to_le_bytes());
        body.extend_from_slice(data);
        body
    }

    // The bytes are those the service's own test packs
    // (rust/psibase/src/services/virtual_server.rs,
    // `a_billing_event_is_these_bytes`), in the body a subscriber is sent.
    #[test]
    fn a_billing_event_is_read_from_what_a_subscriber_is_sent() {
        let data = BILLED_BYTES;
        let data: Vec<u8> = (0..data.len() / 2)
            .map(|i| u8::from_str_radix(&data[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        assert_eq!(data.len(), 201);
        let ui = (1u64 << 56) | 1;
        let charge = billed(&body(ui, &data), 77, 2).expect("a billing event");
        assert_eq!(
            (
                charge.account,
                charge.newest_first,
                charge.block,
                charge.reserve
            ),
            (0x09178f0000000000, u64::MAX - ((77 << 16) | 2), 77, true)
        );
        assert_eq!(
            (charge.net_bytes, charge.cpu_ns, charge.disk_bytes),
            (113, 1_500_000, -92)
        );
        assert_eq!(
            (
                charge.net_cost,
                charge.cpu_cost,
                charge.disk_cost,
                charge.cost,
                charge.credit
            ),
            (226, 15, -248, -7, 1)
        );
        assert_eq!(
            (
                charge.disk_added,
                charge.disk_removed,
                charge.write_only_bytes
            ),
            (256, 348, 300)
        );
        // The disk's part, which the event carries since reservations: in the order of the service's record.
        let tail: Vec<u64> = (0..13)
            .map(|i| u64::from_le_bytes(data[97 + 8 * i..105 + 8 * i].try_into().unwrap()))
            .collect();
        assert_eq!(
            [
                charge.disk_from_reserve,
                charge.disk_from_market,
                charge.disk_bought,
                charge.disk_sold,
                charge.disk_freed,
                charge.disk_pooled,
                charge.disk_redeemed,
                charge.disk_curve,
                charge.disk_surge,
                charge.reserved,
                charge.paid,
                charge.cost_basis,
                charge.cost_in_use
            ]
            .to_vec(),
            tail
        );
        assert_eq!(
            tail,
            [100, 156, 4096, 512, 92, 7, 64, 1234, 56, 5000, 6000, 70_000, 80_000]
        );
        let record = record_of(&charge, 9);
        assert_eq!(
            (
                record.from_reserve,
                record.reserved,
                record.paid,
                record.cost,
                record.time
            ),
            (tail[0], tail[9], tail[10], -248, 9)
        );
        // The event as it was before reservations (97 bytes) is not one: nothing is read as half a record.
        assert_eq!(billed(&body(ui, &data[..97]), 77, 0), None);
        // A history event with the same bit, another UI event, a body cut
        // short, data of another size: not one.
        assert_eq!(billed(&body((1 << 57) | 1, &data), 77, 0), None);
        assert_eq!(billed(&body((1 << 56) | 2, &data), 77, 0), None);
        assert_eq!(billed(&body(ui, &data[..200]), 77, 0), None);
        let whole = body(ui, &data);
        for cut in 0..whole.len() {
            assert_eq!(billed(&whole[..cut], 77, 0), None);
        }
        // Newer sorts first: a later block, and a later event of a block.
        assert!(newest_first(78, 0) < newest_first(77, 5));
        assert!(newest_first(77, 1) < newest_first(77, 0));
    }

    #[test]
    fn the_networks_figures_of_a_block_are_read_from_what_a_subscriber_is_sent() {
        let mut data = Vec::new();
        data.extend_from_slice(&1235u32.to_le_bytes());
        data.extend_from_slice(&1_796_385_600u32.to_le_bytes());
        for figure in [
            170_000u64,
            21_250,
            125_000,
            9_900_000_000,
            1_500_000_000,
            950_000_000,
            1_100_000_000,
            19_000_000_000,
            164_500,
            82_000,
            72,
        ] {
            data.extend_from_slice(&figure.to_le_bytes());
        }
        let ui = (1u64 << 56) | SUMMARY;
        let figures = event_data(&body(ui, &data), SUMMARY)
            .and_then(disk::summary)
            .expect("a summary");
        assert_eq!(
            (
                figures.block,
                figures.spot,
                figures.surge_ppm,
                figures.pool,
                figures.cpu_price,
                figures.net_price
            ),
            (1235, 170_000, 125_000, 950_000_000, 82_000, 72)
        );
        // It is not a billing event, and a billing event is not one.
        assert_eq!(billed(&body(ui, &data), 77, 0), None);
        assert_eq!(event_data(&body((1 << 56) | BILLED, &data), SUMMARY), None);
        assert_eq!(
            event_data(&body(ui, &data[..95]), SUMMARY).and_then(disk::summary),
            None
        );
    }

    #[test]
    fn an_amount_is_written_as_the_service_writes_it() {
        assert_eq!(written(1223500, 4), "122.3500");
        assert_eq!(written(5, 4), "0.0005");
        assert_eq!(written(0, 4), "0.0000");
        assert_eq!(written(42, 0), "42");
    }

    #[test]
    fn a_price_is_the_amount_with_the_tokens_label_as_it_is_given() {
        assert_eq!(priced("0.0153", "psi"), "0.0153 psi");
        assert_eq!(priced("0.0153", "alice.GOLD"), "0.0153 alice.GOLD");
        assert_eq!(priced("12", ""), "12");
    }

    #[test]
    fn the_prices_are_read_from_the_services_answer_and_a_network_that_does_not_bill_has_none() {
        let data: serde_json::Value = serde_json::from_str(
            r#"{"networkPricing":{"billableUnit":8,"pricePerUnit":3,"avgUsagePct":"1.2500"},"cpuPricing":{"billableUnit":1000000,"pricePerUnit":"42","avgUsagePct":"0.0000"},"diskPricing":{"utilizationPct":"7.5000"},"diskCost":"0.0153"}"#,
        )
        .unwrap();
        let prices = prices_of(&data).unwrap();
        assert_eq!(
            (
                prices.net_unit,
                prices.net_price,
                prices.net_usage_pct.as_str()
            ),
            (8, 3, "1.2500")
        );
        assert_eq!(
            (
                prices.cpu_unit,
                prices.cpu_price,
                prices.cpu_usage_pct.as_str()
            ),
            (1_000_000, 42, "0.0000")
        );
        assert_eq!(
            (prices.disk_kib.as_str(), prices.disk_usage_pct.as_str()),
            ("0.0153", "7.5000")
        );
        let none: serde_json::Value = serde_json::from_str(
            r#"{"networkPricing":null,"cpuPricing":null,"diskPricing":null,"diskCost":"0"}"#,
        )
        .unwrap();
        assert!(prices_of(&none)
            .unwrap_err()
            .text()
            .contains("does not bill"));
    }

    #[test]
    fn an_amount_is_read_as_its_digits() {
        assert_eq!(
            units(&serde_json::json!("12.3456")).unwrap(),
            (123456, "12.3456".to_string())
        );
        assert_eq!(units(&serde_json::json!("0.0000")).unwrap().0, 0);
        assert!(units(&serde_json::json!("1e9")).is_err());
        assert!(units(&serde_json::json!(null)).is_err());
    }
}
