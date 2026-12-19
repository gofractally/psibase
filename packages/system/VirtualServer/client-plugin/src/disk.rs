//! Disk, as the resource service sells it (gofractally/psibase#2445): what
//! the network's disk is allocated to, what a megabyte costs now, an
//! account's reservation and what giving it back pays, a quote, and the
//! account's history. The service's answers (`../../INTERFACE.md`,
//! "Queries") are read here and said as a view shows them: disk in MB or
//! GB, never bytes; an amount with the billing token's label
//! ("1,076.7300 psi"); a price per MB of 1,000,000 bytes.
//!
//! Everything here is a function of an answer: no call of the host. The
//! plugin (`lib.rs`) asks, and hands the answer to these.

use psibase_client_plugin::{Error, Result};
use psio::{GraphqlObject, JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::Value;

/// A megabyte of disk: what a price of disk is for.
pub const MB: u64 = 1_000_000;

// ---------------------------------------------------------------------
// Words

/// Disk in MB or GB, never bytes: "109.8 MB", "8.8 GB"; an amount under a
/// tenth of a megabyte with three decimals ("0.004 MB"), and one under a
/// thousandth to the last digit ("0.000512 MB").
pub fn disk(bytes: u64) -> String {
    if bytes >= 1000 * MB {
        let tenths = (bytes as u128 + 50 * MB as u128) / (100 * MB as u128);
        format!("{}.{} GB", group(&(tenths / 10).to_string()), tenths % 10)
    } else if bytes == 0 || bytes >= MB / 10 {
        let tenths = (bytes + MB / 20) / (MB / 10);
        format!("{}.{} MB", tenths / 10, tenths % 10)
    } else if bytes >= 1000 {
        format!("0.{:03} MB", ((bytes + 500) / 1000).min(999))
    } else {
        format!("0.{bytes:06} MB")
    }
}

/// A small amount of disk as a row of the history says what one transaction
/// stored and removed: in bytes ("1,870 B") under a tenth of a megabyte,
/// where megabytes would hide the sum the row is; as `disk` says it above.
pub fn small(bytes: u64) -> String {
    match bytes < MB / 10 {
        true => format!("{} B", group(&bytes.to_string())),
        false => disk(bytes),
    }
}

/// A change of disk with its sign: "+40.0 MB", "-23.4 MB".
pub fn disk_change(bytes: u64, grows: bool) -> String {
    format!("{}{}", if grows { "+" } else { "-" }, disk(bytes))
}

/// A number's whole part in groups of three: "1076.7300" is "1,076.7300".
pub fn group(text: &str) -> String {
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (whole, fraction) = rest
        .split_once('.')
        .map_or((rest, None), |(w, f)| (w, Some(f)));
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    match fraction {
        Some(fraction) => format!("{sign}{grouped}.{fraction}"),
        None => format!("{sign}{grouped}"),
    }
}

/// An amount of the smallest unit written with the token's decimals.
pub fn decimal(units: i128, decimals: u32) -> String {
    let sign = if units < 0 { "-" } else { "" };
    let digits = format!(
        "{:0>width$}",
        units.unsigned_abs(),
        width = decimals as usize + 1
    );
    let (whole, fraction) = digits.split_at(digits.len() - decimals as usize);
    match decimals {
        0 => format!("{sign}{whole}"),
        _ => format!("{sign}{whole}.{fraction}"),
    }
}

/// The token an amount is of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Token {
    pub decimals: u32,
    /// What the token is called, as the service's `billingToken` says
    /// it; empty: no token is known (the network does not bill).
    pub label: String,
}

impl Token {
    /// "1,076.7300 psi"; the amount alone where no token is known.
    pub fn amount(&self, units: i128) -> String {
        let written = group(&decimal(units, self.decimals));
        match self.label.is_empty() {
            true => written,
            false => format!("{written} {}", self.label),
        }
    }
    /// An amount the account is paid ("+753.2200 psi") or pays ("-2,191.9900 psi").
    pub fn signed(&self, units: i128) -> String {
        match units > 0 {
            true => format!("+{}", self.amount(units)),
            false => self.amount(units),
        }
    }
    /// "16.8200 psi / MB".
    pub fn per(&self, units: i128, of: &str) -> String {
        format!("{} / {of}", self.amount(units))
    }
    pub fn of(data: &Value) -> Token {
        let token = &data["billingToken"];
        Token {
            decimals: number(&token["precision"]) as u32,
            label: token["label"].as_str().unwrap_or("").to_string(),
        }
    }
}

/// Megabytes as a person types them ("64", "0.5") in bytes; none: not an
/// amount of disk. For a view that takes an amount.
pub fn bytes_of(typed: &str) -> Option<u64> {
    let text = typed.trim();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if (whole.is_empty() && fraction.is_empty())
        || fraction.len() > 6
        || !whole
            .chars()
            .chain(fraction.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let whole: u64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let fraction: u64 = format!("{fraction:0<6}").parse().ok()?;
    whole
        .checked_mul(MB)?
        .checked_add(fraction)
        .filter(|bytes| *bytes > 0)
}

/// Parts per million as a percentage: 100,000 is "10%", 125,000 "12.5%".
pub fn percent(ppm: u64) -> String {
    let hundredths = ppm / 100;
    match hundredths % 100 {
        0 => format!("{}%", group(&(hundredths / 100).to_string())),
        f if f % 10 == 0 => format!("{}.{}%", hundredths / 100, f / 10),
        f => format!("{}.{f:02}%", hundredths / 100),
    }
}

/// A count of blocks (one a second) as a time: "1 day", "1 hour", "60 seconds".
pub fn blocks_as_time(blocks: u64) -> String {
    let say = |n: u64, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    match blocks {
        b if b >= 86_400 && b % 86_400 == 0 => say(b / 86_400, "day"),
        b if b >= 3_600 && b % 3_600 == 0 => say(b / 3_600, "hour"),
        b if b >= 60 && b % 60 == 0 => say(b / 60, "minute"),
        b => say(b, "second"),
    }
}

// ---------------------------------------------------------------------
// Reading an answer

/// A whole number, written as one or as text.
pub fn number(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or(0)
}

/// A decimal of the billing token ("12.3400", "-0.5", or a whole number)
/// in the token's smallest unit.
pub fn units(value: &Value, decimals: u32) -> Result<i128> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        other => return Err(Error::new(format!("not an amount: {other}"))),
    };
    let not = || Error::new(format!("not an amount: {text}"));
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.as_str()),
    };
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    if whole.is_empty()
        || !whole
            .chars()
            .chain(fraction.chars())
            .all(|c| c.is_ascii_digit())
    {
        return Err(not());
    }
    let fraction: String = fraction
        .chars()
        .chain(std::iter::repeat('0'))
        .take(decimals as usize)
        .collect();
    let value: i128 = format!("{whole}{fraction}").parse().map_err(|_| not())?;
    Ok(if negative { -value } else { value })
}

fn present<'a>(data: &'a Value, field: &str) -> Result<&'a Value> {
    match &data[field] {
        Value::Null => Err(Error::new(format!(
            "the resource service did not answer `{field}`"
        ))),
        value => Ok(value),
    }
}

// ---------------------------------------------------------------------
// The network: what each resource costs now, and its disk

/// What every account sees: the price now of CPU time, network use and
/// disk, and what the network's disk is allocated to. Nobody's own.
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
pub struct Overview {
    /// Whether the network bills. Where it does not, the rest is empty:
    /// nothing has a price.
    pub billing: bool,
    /// What the billing token is called; empty: the network does not
    /// bill.
    pub token_label: String,
    /// CPU time: the price of a millisecond ("8.1000 psi / ms"), and how
    /// much of the network's CPU is in use of late, a percentage.
    pub cpu_text: String,
    pub cpu_usage_pct: String,
    /// Network use: the price of a kilobyte (1,000 bytes).
    pub net_text: String,
    pub net_usage_pct: String,
    /// The two prices as decimals ("8.1000", per ms; "0.9000", per kB).
    pub cpu: String,
    pub net: String,
    /// The network's disk, in bytes: all there is; what is stored and paid
    /// for by an account; what accounts hold reserved and unused; what is
    /// stored that nobody paid for (the system's); what was freed and waits
    /// in the pool every account shares; what is left.
    pub capacity: u64,
    pub in_use: u64,
    pub reserved: u64,
    pub system: u64,
    pub pool: u64,
    pub left: u64,
    /// The same, as a view says them ("19.0 GB").
    pub capacity_text: String,
    pub in_use_text: String,
    pub reserved_text: String,
    pub system_text: String,
    pub pool_text: String,
    pub left_text: String,
    /// How much of the capacity is stored, reserved or in the pool: a whole percentage.
    pub allocated_pct: u32,
    /// The curve's price of a megabyte now, as a decimal ("16.8200") and
    /// as a view says it ("16.8200 psi / MB").
    pub spot: String,
    pub spot_text: String,
    /// The network's surge fee on a megabyte now: on top of the curve's
    /// price, and never returned. `surge_on` false: there is none now.
    pub surge: String,
    pub surge_text: String,
    pub surge_on: bool,
    /// The surge as a share of the curve's price ("12.5%").
    pub surge_pct: String,
    /// The index: the spot price averaged over `index_window` ("1 day").
    pub index: String,
    pub index_text: String,
    pub index_window: String,
    /// The block these are as of.
    pub block: u32,
}

/// The price of `per` units of a rate-limited resource whose billable unit
/// is `unit` of them and costs `price`: with two more decimals than the
/// token has, since one unit can cost less than the token's smallest.
fn rate(price: u64, unit: u64, per: u64, token: &Token, of: &str) -> String {
    let written = group(&rate_decimal(
        price as u128 * 100,
        unit,
        per,
        token.decimals,
    ));
    match token.label.is_empty() {
        true => format!("{written} / {of}"),
        false => format!("{written} {} / {of}", token.label),
    }
}

/// `price` hundredths of the token's smallest unit for `unit` of
/// something, as the price of `per` of it: a decimal with up to two more
/// places than the token has, shown only where they say something.
fn rate_decimal(price_hundredths: u128, unit: u64, per: u64, decimals: u32) -> String {
    let scaled = price_hundredths * per as u128 / unit.max(1) as u128;
    let mut written = decimal(scaled as i128, decimals + 2);
    for _ in 0..2 {
        if written.ends_with('0') && written.contains('.') {
            written.pop();
        }
    }
    written.trim_end_matches('.').to_string()
}

/// Nanoseconds in a millisecond, and bits in a kilobyte (1,000 bytes):
/// what the two prices are said for. The network's billable unit is bits.
pub const MS: u64 = 1_000_000;
pub const KB: u64 = 8_000;

pub const OVERVIEW_QUERY: &str = "query { billingToken { precision label } networkPricing { billableUnit pricePerUnit avgUsagePct } cpuPricing { billableUnit pricePerUnit avgUsagePct } diskState { capacity used reserved poolBytes unpaid left spotPrice surgeFee surgePpm index indexWindowBlocks block } }";

/// What the network's figures are said in: the billing token, the billable
/// units of CPU (ns) and network (bits), and the index's window in words.
/// Read with the overview, and kept to say each block's `Summary` the same way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scale {
    pub token: Token,
    pub cpu_unit: u64,
    pub net_unit: u64,
    pub index_window: String,
}

/// The network's figures at one moment, in the token's smallest unit and in bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Figures {
    pub block: u32,
    pub spot: i128,
    pub surge: i128,
    pub surge_ppm: u64,
    pub used: u64,
    pub reserved: u64,
    pub pool: u64,
    pub unpaid: u64,
    pub capacity: u64,
    pub index: i128,
    /// The price of one billable unit of CPU and of network.
    pub cpu_price: u64,
    pub net_price: u64,
}

/// The overview of `figures`. The use of CPU and network is not among a
/// block's figures: what was last read is kept.
pub fn overview_from(
    figures: &Figures,
    scale: &Scale,
    cpu_usage_pct: &str,
    net_usage_pct: &str,
) -> Overview {
    let token = &scale.token;
    let f = figures;
    let in_use = f.used.saturating_sub(f.unpaid);
    let left = f
        .capacity
        .saturating_sub(f.used)
        .saturating_sub(f.reserved)
        .saturating_sub(f.pool);
    Overview {
        billing: true,
        token_label: token.label.clone(),
        cpu_text: rate(f.cpu_price, scale.cpu_unit, MS, token, "ms"),
        cpu_usage_pct: cpu_usage_pct.to_string(),
        net_text: rate(f.net_price, scale.net_unit, KB, token, "kB"),
        net_usage_pct: net_usage_pct.to_string(),
        cpu: rate_decimal(
            f.cpu_price as u128 * 100,
            scale.cpu_unit,
            MS,
            token.decimals,
        ),
        net: rate_decimal(
            f.net_price as u128 * 100,
            scale.net_unit,
            KB,
            token.decimals,
        ),
        capacity: f.capacity,
        in_use,
        reserved: f.reserved,
        system: f.unpaid,
        pool: f.pool,
        left,
        capacity_text: disk(f.capacity),
        in_use_text: disk(in_use),
        reserved_text: disk(f.reserved),
        system_text: disk(f.unpaid),
        pool_text: disk(f.pool),
        left_text: disk(left),
        allocated_pct: if f.capacity == 0 {
            0
        } else {
            ((f.used as u128 + f.reserved as u128 + f.pool as u128) * 100 / f.capacity as u128)
                .min(100) as u32
        },
        spot: decimal(f.spot, token.decimals),
        spot_text: token.per(f.spot, "MB"),
        surge: decimal(f.surge, token.decimals),
        surge_text: token.per(f.surge, "MB"),
        surge_on: f.surge > 0,
        surge_pct: percent(f.surge_ppm),
        index: decimal(f.index, token.decimals),
        index_text: token.per(f.index, "MB"),
        index_window: scale.index_window.clone(),
        block: f.block,
    }
}

pub fn overview_of(data: &Value) -> Result<(Overview, Scale)> {
    let token = Token::of(data);
    let (net, cpu, state) = (
        present(data, "networkPricing")?,
        present(data, "cpuPricing")?,
        present(data, "diskState")?,
    );
    let text = |value: &Value| match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let figures = Figures {
        block: number(&state["block"]) as u32,
        spot: units(&state["spotPrice"], token.decimals)?,
        surge: units(&state["surgeFee"], token.decimals)?,
        surge_ppm: number(&state["surgePpm"]),
        used: number(&state["used"]),
        reserved: number(&state["reserved"]),
        pool: number(&state["poolBytes"]),
        unpaid: number(&state["unpaid"]),
        capacity: number(&state["capacity"]),
        index: units(&state["index"], token.decimals)?,
        cpu_price: number(&cpu["pricePerUnit"]),
        net_price: number(&net["pricePerUnit"]),
    };
    let scale = Scale {
        token,
        cpu_unit: number(&cpu["billableUnit"]),
        net_unit: number(&net["billableUnit"]),
        index_window: blocks_as_time(number(&state["indexWindowBlocks"])),
    };
    Ok((
        overview_from(
            &figures,
            &scale,
            &text(&cpu["avgUsagePct"]),
            &text(&net["avgUsagePct"]),
        ),
        scale,
    ))
}

/// The network's figures as the service says them once a block, to
/// everybody (its UI event `Summary`): 96 bytes, little-endian
/// (`psibase::services::virtual_server::Summary`). None: not that.
pub fn summary(data: &[u8]) -> Option<Figures> {
    if data.len() != 96 {
        return None;
    }
    let u = |at: usize| u64::from_le_bytes(data[at..at + 8].try_into().unwrap());
    Some(Figures {
        block: u32::from_le_bytes(data[0..4].try_into().unwrap()),
        spot: u(8) as i128,
        surge: u(16) as i128,
        surge_ppm: u(24),
        used: u(32),
        reserved: u(40),
        pool: u(48),
        unpaid: u(56),
        capacity: u(64),
        index: u(72) as i128,
        cpu_price: u(80),
        net_price: u(88),
    })
}
// ---------------------------------------------------------------------
// The bars: what the charts draw

/// One bar of the network's resources, as the service keeps them: each
/// price at the bar's start and end with
/// its highest and lowest, and the disk's allocation at its end. Prices
/// are decimals of the billing token: disk per MB, CPU per ms, network per kB.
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
pub struct Bar {
    /// The second the bar starts at, since 1970.
    pub time: u32,
    /// False: the bar is still open (the newest one).
    pub complete: bool,
    pub spot_open: String,
    pub spot_high: String,
    pub spot_low: String,
    pub spot_close: String,
    pub surge_open: String,
    pub surge_high: String,
    pub surge_low: String,
    pub surge_close: String,
    pub cpu_open: String,
    pub cpu_high: String,
    pub cpu_low: String,
    pub cpu_close: String,
    pub net_open: String,
    pub net_high: String,
    pub net_low: String,
    pub net_close: String,
    pub in_use: u64,
    pub reserved: u64,
    pub system: u64,
    /// Freed bytes waiting in the pool every account shares.
    pub pool: u64,
    pub capacity: u64,
    pub index: String,
}

/// The bars of a range of days: their length in seconds, and how many. A
/// week is 84 bars of 2 hours, a month 90 of 8 hours, a quarter 90 of a
/// day, a year 92 of 4 days: the service's four resolutions, each read in
/// one query.
pub fn range_of(days: u32) -> (u32, u32) {
    match days {
        0..=7 => (7_200, 84),
        8..=30 => (28_800, 90),
        31..=90 => (86_400, 90),
        _ => (345_600, 92),
    }
}

const BAR_FIELDS: &str = "time complete spotOpen spotHigh spotLow spotClose surgeOpen surgeHigh surgeLow surgeClose cpuOpen cpuHigh cpuLow cpuClose netOpen netHigh netLow netClose used reserved pool unpaid capacity index";

pub fn bars_query(days: u32) -> String {
    let (interval, first) = range_of(days);
    format!("query {{ billingToken {{ precision label }} cpuPricing {{ billableUnit }} networkPricing {{ billableUnit }} candles(interval: {interval}, first: {first}) {{ edges {{ node {{ {BAR_FIELDS} }} }} }} }}")
}

/// The bars of the answer, oldest first (the service answers newest first).
pub fn bars_of(data: &Value) -> Result<Vec<Bar>> {
    let token = Token::of(data);
    let (cpu_unit, net_unit) = (
        number(&data["cpuPricing"]["billableUnit"]),
        number(&data["networkPricing"]["billableUnit"]),
    );
    let edges = present(data, "candles")?["edges"]
        .as_array()
        .ok_or_else(|| Error::new("the resource service's bars are not a list"))?;
    let mut bars = edges
        .iter()
        .map(|edge| {
            let row = &edge["node"];
            let price = |field: &str| {
                Ok::<_, Error>(decimal(units(&row[field], token.decimals)?, token.decimals))
            };
            let of = |field: &str, unit: u64, per: u64| {
                Ok::<_, Error>(rate_decimal(
                    units(&row[field], token.decimals)?.max(0) as u128 * 100,
                    unit,
                    per,
                    token.decimals,
                ))
            };
            let (used, unpaid) = (number(&row["used"]), number(&row["unpaid"]));
            Ok(Bar {
                time: number(&row["time"]) as u32,
                complete: row["complete"].as_bool().unwrap_or(true),
                spot_open: price("spotOpen")?,
                spot_high: price("spotHigh")?,
                spot_low: price("spotLow")?,
                spot_close: price("spotClose")?,
                surge_open: price("surgeOpen")?,
                surge_high: price("surgeHigh")?,
                surge_low: price("surgeLow")?,
                surge_close: price("surgeClose")?,
                cpu_open: of("cpuOpen", cpu_unit, MS)?,
                cpu_high: of("cpuHigh", cpu_unit, MS)?,
                cpu_low: of("cpuLow", cpu_unit, MS)?,
                cpu_close: of("cpuClose", cpu_unit, MS)?,
                net_open: of("netOpen", net_unit, KB)?,
                net_high: of("netHigh", net_unit, KB)?,
                net_low: of("netLow", net_unit, KB)?,
                net_close: of("netClose", net_unit, KB)?,
                in_use: used.saturating_sub(unpaid),
                reserved: number(&row["reserved"]),
                system: unpaid,
                pool: number(&row["pool"]),
                capacity: number(&row["capacity"]),
                index: price("index")?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    bars.reverse();
    Ok(bars)
}
// ---------------------------------------------------------------------
// The account

/// The signed-in account's disk.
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
pub struct Holding {
    pub account: String,
    /// Bytes paid for and not used, and bytes of stored rows the account
    /// paid for.
    pub reserved: u64,
    pub in_use: u64,
    pub reserved_text: String,
    pub in_use_text: String,
    /// The account's share of the pool of freed bytes that its next
    /// transaction makes reserved, by itself; 0: none waits.
    pub waiting: u64,
    pub waiting_text: String,
    /// What the reservation cost, on average, per MB ("8.3700 psi / MB");
    /// empty: nothing is reserved.
    pub avg_cost_text: String,
    /// What giving all of the reservation back pays now: its value. Never
    /// the bytes at the market's price.
    pub give_back_text: String,
    /// The same per MB; empty: nothing is reserved.
    pub give_back_per_mb_text: String,
    /// The network's fee on giving back ("10%").
    pub give_back_fee_pct: String,
    /// What the account's disk in use cost it, and that per MB ("8.5600
    /// psi / MB"; empty: none is in use): what a megabyte it frees returns
    /// to its reservation at.
    pub cost_in_use_text: String,
    pub cost_in_use_per_mb_text: String,
    /// The curve's price of a megabyte now.
    pub spot_text: String,
    /// The account's own surge on its next byte from the market, as a
    /// share of the curve's price ("25%"); `surge_on` false: none.
    pub surge_on: bool,
    pub surge_pct: String,
    /// What the account took from the market of late, and how much it may
    /// take before it pays a surge of its own.
    pub taken_text: String,
    pub allowance_text: String,
    /// Whether the network keeps a record of what each of the account's
    /// transactions cost and did to its disk: the account's own choice.
    /// Without it there is no history to show.
    pub history_on: bool,
    /// What each kept record costs ("0.0100 psi"); empty: nothing.
    pub history_price_text: String,
}

pub fn holding_query(account: &str) -> String {
    format!(
        r#"query {{ billingToken {{ precision label }} diskAccount(account: "{account}") {{ reserved paid redeemable costBasis costInUse avgCost taken allowance surgePpm giveBackValue }} diskState {{ spotPrice }} diskParams {{ giveBackFeePpm }} userResources(account: "{account}") {{ billingEvents }} getBillingConfig {{ historyPrice }} }}"#
    )
}

pub fn holding_of(account: &str, data: &Value) -> Result<Holding> {
    let token = Token::of(data);
    let (row, state, params) = (
        present(data, "diskAccount")?,
        present(data, "diskState")?,
        present(data, "diskParams")?,
    );
    let (reserved, in_use) = (number(&row["reserved"]), number(&row["paid"]));
    let spot = units(&state["spotPrice"], token.decimals)?;
    let give_back = units(&row["giveBackValue"], token.decimals)?;
    let cost_in_use = units(&row["costInUse"], token.decimals)?;
    let surge_ppm = number(&row["surgePpm"]);
    let held = reserved > 0;
    let waiting = number(&row["redeemable"]);
    Ok(Holding {
        account: account.to_string(),
        reserved,
        in_use,
        reserved_text: disk(reserved),
        in_use_text: disk(in_use),
        waiting,
        waiting_text: disk(waiting),
        avg_cost_text: if held {
            token.per(units(&row["avgCost"], token.decimals)?, "MB")
        } else {
            String::new()
        },
        give_back_text: token.amount(give_back),
        give_back_per_mb_text: if held {
            token.per(give_back * MB as i128 / reserved as i128, "MB")
        } else {
            String::new()
        },
        give_back_fee_pct: percent(number(&params["giveBackFeePpm"])),
        cost_in_use_text: token.amount(cost_in_use),
        cost_in_use_per_mb_text: if in_use > 0 {
            token.per(cost_in_use * MB as i128 / in_use as i128, "MB")
        } else {
            String::new()
        },
        spot_text: token.per(spot, "MB"),
        surge_on: surge_ppm > 0,
        surge_pct: percent(surge_ppm),
        taken_text: disk(number(&row["taken"])),
        allowance_text: disk(number(&row["allowance"])),
        // (1: `BILLING_HISTORY`.)
        history_on: number(&data["userResources"]["billingEvents"]) == 1,
        history_price_text: match number(&data["getBillingConfig"]["historyPrice"]) {
            0 => String::new(),
            price => token.amount(price as i128),
        },
    })
}

// ---------------------------------------------------------------------
// A quote

/// What reserving `bytes` costs now and what giving `bytes` back pays now,
/// for the signed-in account (for nobody: the market's price, with no
/// account surge and nothing to give back). ESTIMATES: the price is the
/// curve's when the transaction is applied, and every reservation and
/// give-back before it moves the curve.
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
pub struct Quote {
    pub bytes: u64,
    pub disk_text: String,
    /// Reserving: the three parts of the price and their total. The two
    /// surge fees are never returned.
    pub curve_text: String,
    pub network_surge_text: String,
    pub account_surge_text: String,
    pub total_text: String,
    /// The total in the billing token's smallest unit, in digits.
    pub total: String,
    /// What giving these bytes back straight after reserving them would
    /// pay, as far as can be said now; empty: nobody is signed in.
    pub back_text: String,
    /// Giving back: how many of `bytes` the account holds reserved, what
    /// giving them back pays, and the fee kept from it.
    pub give_back_bytes: u64,
    pub give_back_disk_text: String,
    pub give_back_text: String,
    pub give_back_fee_text: String,
    /// The same in the smallest unit, in digits.
    pub give_back: String,
    /// How this is to be read: an estimate, and why.
    pub estimate: String,
}

pub const ESTIMATE: &str = "An estimate: the price is the curve's when your transaction is applied, and it moves with every reservation made before yours.";

pub fn quote_query(bytes: u64, account: &str) -> String {
    let (who, own) = match account.is_empty() {
        true => (String::new(), String::new()),
        false => (
            format!(r#", account: "{account}""#),
            format!(
                r#" diskAccount(account: "{account}") {{ reserved costBasis }} diskParams {{ giveBackFeePpm }}"#
            ),
        ),
    };
    format!("query {{ billingToken {{ precision label }} diskQuote(bytes: {bytes}{who}) {{ reserve {{ curve networkSurge accountSurge total }} giveBackBytes giveBack giveBackFee }}{own} }}")
}

/// What giving `bytes` back straight after reserving them for `curve`
/// would pay an account holding `reserved` bytes at `basis`: their share
/// of the cost basis after the reservation, less the fee. (The curve
/// releases what it was just paid, so the share is the lesser.)
pub fn back_after(bytes: u64, curve: i128, reserved: u64, basis: i128, fee_ppm: u64) -> i128 {
    let total = reserved as i128 + bytes as i128;
    if total == 0 {
        return 0;
    }
    let share = (bytes as i128 * (basis + curve) + total - 1) / total;
    (share * (1_000_000 - fee_ppm.min(1_000_000) as i128) / 1_000_000).min(curve)
}

pub fn quote_of(bytes: u64, data: &Value) -> Result<Quote> {
    let token = Token::of(data);
    let quote = present(data, "diskQuote")?;
    let reserve = &quote["reserve"];
    let part = |field: &str| units(&reserve[field], token.decimals);
    let (curve, total) = (part("curve")?, part("total")?);
    let give_back = units(&quote["giveBack"], token.decimals)?;
    let give_back_bytes = number(&quote["giveBackBytes"]);
    let back_text = match &data["diskAccount"] {
        Value::Null => String::new(),
        own => token.amount(back_after(
            bytes,
            curve,
            number(&own["reserved"]),
            units(&own["costBasis"], token.decimals)?,
            number(&data["diskParams"]["giveBackFeePpm"]),
        )),
    };
    Ok(Quote {
        bytes,
        disk_text: disk(bytes),
        curve_text: token.amount(curve),
        network_surge_text: token.amount(part("networkSurge")?),
        account_surge_text: token.amount(part("accountSurge")?),
        total_text: token.amount(total),
        total: total.to_string(),
        back_text,
        give_back_bytes,
        give_back_disk_text: disk(give_back_bytes),
        give_back_text: token.amount(give_back),
        give_back_fee_text: token.amount(units(&quote["giveBackFee"], token.decimals)?),
        give_back: give_back.to_string(),
        estimate: ESTIMATE.to_string(),
    })
}

// ---------------------------------------------------------------------
// History

/// What one transaction did to its payer's disk, in bytes and in the
/// token's smallest unit: the disk's part of the transaction's billing
/// record, as the history keeps it and as the payer's billing event says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    pub block: u32,
    pub time: u64,
    /// The billed bytes the transaction's writes added, and removed.
    pub added: u64,
    pub removed: u64,
    pub from_reserve: u64,
    pub from_market: u64,
    pub bought: u64,
    pub sold: u64,
    pub freed: u64,
    pub pooled: u64,
    pub redeemed: u64,
    pub curve: i128,
    pub surge: i128,
    /// What disk cost the account in the transaction; negative: what a give-back paid it.
    pub cost: i128,
    /// The account's disk after it.
    pub reserved: u64,
    pub paid: u64,
    pub cost_basis: i128,
    pub cost_in_use: i128,
}

impl Record {
    /// Whether the transaction moved the account's disk at all.
    pub fn moved(&self) -> bool {
        self.from_reserve
            + self.from_market
            + self.bought
            + self.sold
            + self.freed
            + self.pooled
            + self.redeemed
            > 0
    }
    /// Whether it wrote and removed billed bytes and left the account's
    /// disk as it was: as many removed as written.
    pub fn same(&self) -> bool {
        !self.moved() && self.added > 0 && self.added == self.removed
    }
}

/// One transaction's effect on the account's disk, as a view lists it.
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
pub struct Move {
    pub block: u32,
    /// Seconds since 1970; 0: the service did not say.
    pub time: u64,
    /// What it did, each of `reserve`, `giveBack`, `useReserved`,
    /// `useMarket`, `free`, `pooled`, `redeemed` that applies, with a space
    /// between; `same`: it wrote and removed as much, and the disk is as it
    /// was; empty: it touched no disk.
    pub kinds: String,
    /// The same in a view's words: "Reserve", "Use, Free".
    pub action: String,
    /// The reservation's change ("+256.0 MB", "-23.4 MB"); where it did
    /// not change, the bytes used from the market or put in the pool.
    pub disk_text: String,
    /// What the account paid for disk ("-2,191.9900 psi") or was paid
    /// ("+753.2200 psi"); empty: no tokens moved for disk.
    pub tokens_text: String,
    /// The reservation, the disk in use and the reservation's average cost
    /// per MB after it; the cost is empty where nothing is reserved.
    pub reserved_text: String,
    pub in_use_text: String,
    pub avg_cost_text: String,
    /// What a view says beside it.
    pub detail: String,
    /// The account's bytes after it: reserved, and stored and paid for.
    pub reserved: u64,
    pub in_use: u64,
}

/// A page of the history, newest first.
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
pub struct History {
    pub rows: Vec<Move>,
    /// There are older ones: ask again with `before` set to `cursor`.
    pub more: bool,
    pub cursor: String,
}

pub fn history_query(account: &str, count: u32, before: &str) -> String {
    let before = match before.is_empty() {
        true => String::new(),
        false => format!(r#", before: "{}""#, before.replace(['"', '\\'], "")),
    };
    format!(
        r#"query {{ billingToken {{ precision label }} diskHistory(account: "{account}", last: {count}{before}) {{ pageInfo {{ hasPreviousPage startCursor }} edges {{ cursor node {{ block time diskAdded diskRemoved diskFromReserve diskFromMarket diskBought diskSold diskFreed diskPooled diskRedeemed diskCurve diskSurge diskCost reserved paid costBasis costInUse }} }} }} }}"#
    )
}

/// A time as the service writes it: seconds since 1970, as a number or as
/// text, or an RFC 3339 date in UTC.
pub fn seconds_of(value: &Value) -> u64 {
    if let Some(seconds) = value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    {
        return seconds;
    }
    let Some(text) = value.as_str() else { return 0 };
    let field =
        |from: usize, to: usize| text.get(from..to).and_then(|part| part.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d), Some(h), Some(min), Some(s)) = (
        field(0, 4),
        field(5, 7),
        field(8, 10),
        field(11, 13),
        field(14, 16),
        field(17, 19),
    ) else {
        return 0;
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    (days * 86_400 + h * 3_600 + min * 60 + s).max(0) as u64
}

/// What the transaction did, in a sentence: what it stored and removed,
/// then what became of it. "Stored 1,870 B, removed 256 B: 1,614 B bought,
/// 0.2023 psi"; "Stored 1,024 B, removed 1,614 B: 590 B returned to your
/// reserved disk". The surge is said apart from the curve's price.
pub fn sentence(r: &Record, token: &Token) -> String {
    // It removed as many billed bytes as it wrote: the account's disk is as it was.
    if r.same() {
        return format!(
            "Wrote {}, removed {}: no change to your disk",
            small(r.added),
            small(r.removed)
        );
    }
    let mut did = Vec::new();
    if r.added > 0 {
        did.push(format!("stored {}", small(r.added)));
    }
    if r.removed > 0 {
        did.push(format!("removed {}", small(r.removed)));
    }
    if r.bought > 0 {
        did.push(format!("reserved {}", small(r.bought)));
    }
    if r.sold > 0 {
        did.push(format!("gave back {}", small(r.sold)));
    }
    let mut came = Vec::new();
    if r.from_reserve > 0 {
        came.push(format!("{} from your reserved disk", small(r.from_reserve)));
    }
    if r.from_market > 0 {
        came.push(format!("{} bought", small(r.from_market)));
    }
    if r.freed > 0 {
        came.push(format!("{} returned to your reserved disk", small(r.freed)));
    }
    if r.redeemed > 0 {
        came.push(format!(
            "{} of your share of freed disk became reserved",
            small(r.redeemed)
        ));
    }
    match r.cost {
        0 => {}
        cost if cost > 0 && (r.curve > 0 || r.surge > 0) => came.push(format!(
            "{} (curve {} + surge {})",
            token.amount(cost),
            token.amount(r.curve),
            token.amount(r.surge)
        )),
        cost if cost > 0 => came.push(token.amount(cost)),
        cost => came.push(format!("{} paid into your fuel", token.amount(-cost))),
    }
    let mut said = did.join(", ");
    if !came.is_empty() {
        said = match said.is_empty() {
            true => came.join(", "),
            false => format!("{said}: {}", came.join(", ")),
        };
    }
    if r.pooled > 0 {
        let were = if r.pooled == 1 { "was" } else { "were" };
        said = format!(
            "{said}{}{} {were} not yours: shared among accounts that paid for disk",
            if said.is_empty() { "" } else { ". " },
            small(r.pooled)
        );
    }
    // (A sentence starts with a capital.)
    let mut letters = said.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => said,
    }
}

/// The record as a view lists it.
pub fn move_of(r: &Record, token: &Token) -> Move {
    // Each thing the transaction did to the account's disk: its kind and its name.
    let parts: Vec<(&str, &str)> = [
        ("reserve", "Reserve", r.bought),
        ("giveBack", "Give back", r.sold),
        ("useReserved", "Use", r.from_reserve),
        ("useMarket", "Use", r.from_market),
        ("free", "Free", r.freed),
        ("pooled", "To the pool", r.pooled),
        ("redeemed", "From the pool", r.redeemed),
    ]
    .into_iter()
    .filter(|part| part.2 > 0)
    .map(|part| (part.0, part.1))
    .collect();
    let mut action: Vec<&str> = Vec::new();
    for part in &parts {
        if !action.contains(&part.1) {
            action.push(part.1);
        }
    }
    let grew = r.bought as i128 + r.freed as i128 + r.redeemed as i128
        - r.sold as i128
        - r.from_reserve as i128;
    let disk_text = match grew {
        0 => match r.from_market + r.pooled {
            0 => String::new(),
            bytes => disk(bytes),
        },
        change => disk_change(change.unsigned_abs() as u64, change > 0),
    };
    Move {
        block: r.block,
        time: r.time,
        kinds: if r.same() {
            "same".to_string()
        } else {
            parts
                .iter()
                .map(|part| part.0)
                .collect::<Vec<_>>()
                .join(" ")
        },
        action: if r.same() {
            "No change".to_string()
        } else {
            action.join(", ")
        },
        disk_text,
        tokens_text: if r.cost == 0 {
            String::new()
        } else {
            token.signed(-r.cost)
        },
        reserved_text: disk(r.reserved),
        in_use_text: disk(r.paid),
        avg_cost_text: if r.reserved == 0 {
            String::new()
        } else {
            token.per(r.cost_basis * MB as i128 / r.reserved as i128, "MB")
        },
        detail: sentence(r, token),
        reserved: r.reserved,
        in_use: r.paid,
    }
}

fn record_of(node: &Value, token: &Token) -> Result<Record> {
    let amount = |field: &str| units(&node[field], token.decimals);
    Ok(Record {
        block: number(&node["block"]) as u32,
        time: seconds_of(&node["time"]),
        added: number(&node["diskAdded"]),
        removed: number(&node["diskRemoved"]),
        from_reserve: number(&node["diskFromReserve"]),
        from_market: number(&node["diskFromMarket"]),
        bought: number(&node["diskBought"]),
        sold: number(&node["diskSold"]),
        freed: number(&node["diskFreed"]),
        pooled: number(&node["diskPooled"]),
        redeemed: number(&node["diskRedeemed"]),
        curve: amount("diskCurve")?,
        surge: amount("diskSurge")?,
        cost: amount("diskCost")?,
        reserved: number(&node["reserved"]),
        paid: number(&node["paid"]),
        cost_basis: amount("costBasis")?,
        cost_in_use: amount("costInUse")?,
    })
}

pub fn history_of(data: &Value) -> Result<History> {
    let token = Token::of(data);
    let history = present(data, "diskHistory")?;
    let mut rows = history["edges"]
        .as_array()
        .map(|edges| {
            edges
                .iter()
                .map(|edge| Ok(move_of(&record_of(&edge["node"], &token)?, &token)))
                .collect::<Result<Vec<_>>>()
        })
        .transpose()?
        .unwrap_or_default();
    // The service answers oldest first; a view lists the newest first.
    rows.reverse();
    let cursor = history["pageInfo"]["startCursor"]
        .as_str()
        .map(str::to_string)
        .or_else(|| history["edges"][0]["cursor"].as_str().map(str::to_string))
        .unwrap_or_default();
    Ok(History {
        more: history["pageInfo"]["hasPreviousPage"]
            .as_bool()
            .unwrap_or(false),
        cursor,
        rows,
    })
}

/// The account's disk at the end of one bar, in bytes.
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
pub struct OwnBar {
    pub time: u32,
    pub in_use: u64,
    pub reserved: u64,
}

/// The account's disk over the bars that start at `times` (oldest first,
/// each `interval` seconds), from its kept records (newest first, as
/// `history_of` gives them): at each bar's end, as the last transaction up
/// to then left it. `exhausted`: there are no older records than these;
/// without that, the bars before the oldest record read are not known and
/// are left out.
pub fn own_bars(moves: &[Move], times: &[u32], interval: u32, exhausted: bool) -> Vec<OwnBar> {
    times
        .iter()
        .filter_map(|time| {
            let end = *time as u64 + interval as u64;
            match moves.iter().find(|m| m.time < end) {
                Some(m) => Some(OwnBar {
                    time: *time,
                    in_use: m.in_use,
                    reserved: m.reserved,
                }),
                // Nothing older exists: the account held nothing then.
                None if exhausted => Some(OwnBar {
                    time: *time,
                    in_use: 0,
                    reserved: 0,
                }),
                None => None,
            }
        })
        .collect()
}

/// The account's disk after a transaction of its own, as its billing event
/// says it while a view is open: the row for the history, and the figures
/// that replace what the view shows, with no query.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AfterBilled {
    /// What the transaction did to the disk; `kinds` empty: nothing (it
    /// only spent fuel).
    pub row: Move,
    pub reserved: u64,
    pub in_use: u64,
    pub reserved_text: String,
    pub in_use_text: String,
    pub avg_cost_text: String,
    pub cost_in_use_text: String,
    pub cost_in_use_per_mb_text: String,
    /// What giving all of the reservation back pays, as far as the event
    /// says: the cost basis less the network's fee (never more than the
    /// curve releases, which only a query says).
    pub give_back_text: String,
    pub give_back_per_mb_text: String,
    /// The fuel that remains, as a decimal ("92595.0155").
    pub fuel_text: String,
}

pub fn live_of(r: &Record, fuel: u64, fee_ppm: u64, token: &Token) -> AfterBilled {
    let give_back = r.cost_basis * (1_000_000 - fee_ppm.min(1_000_000) as i128) / 1_000_000;
    AfterBilled {
        row: move_of(r, token),
        reserved: r.reserved,
        in_use: r.paid,
        reserved_text: disk(r.reserved),
        in_use_text: disk(r.paid),
        avg_cost_text: if r.reserved > 0 {
            token.per(r.cost_basis * MB as i128 / r.reserved as i128, "MB")
        } else {
            String::new()
        },
        cost_in_use_text: token.amount(r.cost_in_use),
        cost_in_use_per_mb_text: if r.paid > 0 {
            token.per(r.cost_in_use * MB as i128 / r.paid as i128, "MB")
        } else {
            String::new()
        },
        give_back_text: token.amount(give_back),
        give_back_per_mb_text: if r.reserved > 0 {
            token.per(give_back * MB as i128 / r.reserved as i128, "MB")
        } else {
            String::new()
        },
        fuel_text: decimal(fuel as i128, token.decimals),
    }
}

// ---------------------------------------------------------------------
// The parameters, to read

/// A setting of the network, as a view lists it.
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
pub struct Param {
    pub name: String,
    pub value: String,
}

pub const PARAMS_QUERY: &str = "query { billingToken { precision label } getBillingConfig { historyPrice quietDiscountPpm } getNetworkVariables { blockReplayFactor perBlockSysCpuNs objStorageBytes } storageCost { base divisor cap } cpuPricing { doublingTimeSec halvingTimeSec thresholds { idlePct congestedPct } } networkPricing { doublingTimeSec halvingTimeSec thresholds { idlePct congestedPct } } diskParams { giveBackFeePpm surgeTargetRate surgeBlocksAvg surgeIdlePpm surgeCongestedPpm surgeDoublingSec surgeHalvingSec acctWindowBlocks acctAllowance acctFactorPpm indexWindowBlocks } }";

pub fn params_of(data: &Value) -> Vec<Param> {
    let mut out = Vec::new();
    let mut say = |name: &str, value: String| {
        out.push(Param {
            name: name.to_string(),
            value,
        })
    };
    let seconds = |value: &Value| format!("{} s", group(&number(value).to_string()));
    let trimmed = |value: &Value| {
        let text = value.as_str().unwrap_or("0");
        let text = if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.')
        } else {
            text
        };
        format!("{text}%")
    };
    let vars = &data["getNetworkVariables"];
    if !vars.is_null() {
        say(
            "Replay factor",
            number(&vars["blockReplayFactor"]).to_string(),
        );
        say(
            "System CPU per block",
            format!("{} ms", number(&vars["perBlockSysCpuNs"]) / 1_000_000),
        );
        say("Objective storage", disk(number(&vars["objStorageBytes"])));
    }
    for (name, field) in [("CPU", "cpuPricing"), ("Network", "networkPricing")] {
        let pricing = &data[field];
        if pricing.is_null() {
            continue;
        }
        say(
            &format!("{name}: idle and congested thresholds"),
            format!(
                "{} · {}",
                trimmed(&pricing["thresholds"]["idlePct"]),
                trimmed(&pricing["thresholds"]["congestedPct"])
            ),
        );
        say(
            &format!("{name}: doubling and halving time"),
            format!(
                "{} · {}",
                seconds(&pricing["doublingTimeSec"]),
                seconds(&pricing["halvingTimeSec"])
            ),
        );
    }
    let disk_params = &data["diskParams"];
    if !disk_params.is_null() {
        let n = |field: &str| number(&disk_params[field]);
        say("Disk: fee on giving back", percent(n("giveBackFeePpm")));
        say(
            "Disk surge: target growth",
            format!(
                "{} a day",
                disk(n("surgeTargetRate").saturating_mul(86_400))
            ),
        );
        say(
            "Disk surge: growth averaged over",
            blocks_as_time(n("surgeBlocksAvg")),
        );
        say(
            "Disk surge: falls below and rises above",
            format!(
                "{} · {} of target",
                percent(n("surgeIdlePpm")),
                percent(n("surgeCongestedPpm"))
            ),
        );
        say(
            "Disk surge: doubling and halving time",
            format!(
                "{} · {}",
                seconds(&disk_params["surgeDoublingSec"]),
                seconds(&disk_params["surgeHalvingSec"])
            ),
        );
        say("Disk surge: account allowance", disk(n("acctAllowance")));
        say(
            "Disk surge: an account's use fades over",
            blocks_as_time(n("acctWindowBlocks")),
        );
        say("Disk surge: account factor", percent(n("acctFactorPpm")));
        say(
            "Disk index: averaged over",
            blocks_as_time(n("indexWindowBlocks")),
        );
    }
    let billing = &data["getBillingConfig"];
    if !billing.is_null() {
        say(
            "Billing: a kept record of a transaction",
            Token::of(data).amount(number(&billing["historyPrice"]) as i128),
        );
        say(
            "Billing: discount for an account sent no billing event",
            percent(number(&billing["quietDiscountPpm"])),
        );
    }
    let cost = &data["storageCost"];
    if !cost.is_null() {
        // The curve of gofractally/psibase#2509, in its own numbers.
        say(
            "Row cost: a row of n bytes",
            format!(
                "n + {} + n²/{} bytes, at most n + {}",
                number(&cost["base"]),
                number(&cost["divisor"]),
                number(&cost["cap"])
            ),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn psi() -> Value {
        json!({ "precision": 4, "label": "psi" })
    }

    #[test]
    fn disk_is_said_in_mb_or_gb_and_never_in_bytes() {
        assert_eq!(disk(0), "0.0 MB");
        assert_eq!(disk(109_800_000), "109.8 MB");
        assert_eq!(disk(64 * MB), "64.0 MB");
        assert_eq!(disk(8_800_000_000), "8.8 GB");
        assert_eq!(disk(19_000_000_000), "19.0 GB");
        assert_eq!(disk(1_234_000_000_000), "1,234.0 GB");
        assert_eq!(disk(4_096), "0.004 MB");
        assert_eq!(disk(100), "0.000100 MB");
        assert_eq!(disk(99_999), "0.100 MB");
        assert_eq!(disk_change(40 * MB, true), "+40.0 MB");
        assert_eq!(disk_change(23_400_000, false), "-23.4 MB");
    }

    #[test]
    fn megabytes_as_typed_are_read_in_bytes() {
        assert_eq!(bytes_of("64"), Some(64 * MB));
        assert_eq!(bytes_of(" 0.5 "), Some(500_000));
        assert_eq!(bytes_of(".25"), Some(250_000));
        assert_eq!(bytes_of("1.000001"), Some(1_000_001));
        for not in [
            "",
            ".",
            "0",
            "0.0",
            "-4",
            "1.0000001",
            "12 MB",
            "1e3",
            "99999999999999999999",
        ] {
            assert_eq!(bytes_of(not), None, "{not}");
        }
    }

    #[test]
    fn an_amount_is_grouped_and_carries_the_tokens_label() {
        let token = Token {
            decimals: 4,
            label: "psi".to_string(),
        };
        assert_eq!(token.amount(10_767_300), "1,076.7300 psi");
        assert_eq!(token.amount(153), "0.0153 psi");
        assert_eq!(token.signed(7_532_200), "+753.2200 psi");
        assert_eq!(token.signed(-21_919_900), "-2,191.9900 psi");
        assert_eq!(token.per(168_200, "MB"), "16.8200 psi / MB");
        assert_eq!(Token::default().amount(1_234_567), "1,234,567");
        assert_eq!(group("-1234567.5"), "-1,234,567.5");
        assert_eq!(percent(100_000), "10%");
        assert_eq!(percent(125_000), "12.5%");
        assert_eq!(percent(1_234), "0.12%");
        assert_eq!(blocks_as_time(86_400), "1 day");
        assert_eq!(blocks_as_time(3_600), "1 hour");
        assert_eq!(blocks_as_time(60), "1 minute");
        assert_eq!(blocks_as_time(90), "90 seconds");
    }

    #[test]
    fn a_decimal_is_read_in_the_smallest_unit() {
        assert_eq!(units(&json!("12.3400"), 4).unwrap(), 123_400);
        assert_eq!(units(&json!("-753.22"), 4).unwrap(), -7_532_200);
        assert_eq!(units(&json!("7"), 4).unwrap(), 70_000);
        assert_eq!(units(&json!(7), 0).unwrap(), 7);
        assert!(units(&json!("1e9"), 4).is_err());
        assert!(units(&json!(null), 4).is_err());
    }

    fn state() -> Value {
        json!({ "capacity": "19000000000", "used": 9_900_000_000u64, "reserved": 1_500_000_000u64, "poolBytes": 0, "unpaid": 1_100_000_000u64, "left": 7_600_000_000u64,
            "spotPrice": "16.8200", "surgeFee": "0.0000", "surgePpm": 0, "index": "16.4400", "indexWindowBlocks": 86_400, "block": 1234 })
    }

    #[test]
    fn the_overview_says_each_price_and_what_the_disk_is_allocated_to() {
        let data = json!({ "billingToken": psi(),
            "networkPricing": { "billableUnit": 64, "pricePerUnit": 72, "avgUsagePct": "1.2500" },
            "cpuPricing": { "billableUnit": 1_000_000, "pricePerUnit": 81_000, "avgUsagePct": "42.0000" },
            "diskState": state() });
        let o = overview_of(&data).unwrap().0;
        assert!(o.billing);
        assert_eq!(o.cpu_text, "8.1000 psi / ms");
        assert_eq!(o.net_text, "0.9000 psi / kB");
        assert_eq!(
            (
                o.in_use_text.as_str(),
                o.reserved_text.as_str(),
                o.system_text.as_str(),
                o.capacity_text.as_str()
            ),
            ("8.8 GB", "1.5 GB", "1.1 GB", "19.0 GB")
        );
        assert_eq!(o.allocated_pct, 60);
        assert_eq!(
            (o.spot.as_str(), o.spot_text.as_str()),
            ("16.8200", "16.8200 psi / MB")
        );
        assert!(!o.surge_on);
        assert_eq!(
            (o.index_text.as_str(), o.index_window.as_str(), o.block),
            ("16.4400 psi / MB", "1 day", 1234)
        );
        // A surge in progress.
        let mut surging = data.clone();
        surging["diskState"]["surgeFee"] = json!("2.1025");
        surging["diskState"]["surgePpm"] = json!(125_000);
        let o = overview_of(&surging).unwrap().0;
        assert!(o.surge_on);
        assert_eq!(
            (o.surge_text.as_str(), o.surge_pct.as_str()),
            ("2.1025 psi / MB", "12.5%")
        );
        // Freed disk waiting in the pool is allocated too.
        let mut pooled = data.clone();
        pooled["diskState"]["poolBytes"] = json!(950_000_000u64);
        let o = overview_of(&pooled).unwrap().0;
        assert_eq!((o.pool_text.as_str(), o.allocated_pct), ("950.0 MB", 65));
        // A price under the token's smallest unit still says something.
        let mut cheap = data.clone();
        cheap["cpuPricing"] =
            json!({ "billableUnit": 100_000_000u64, "pricePerUnit": 5, "avgUsagePct": "0" });
        assert_eq!(overview_of(&cheap).unwrap().0.cpu_text, "0.000005 psi / ms");
        // A service that does not answer the disk's state is not read as zeros.
        let mut none = data.clone();
        none["diskState"] = Value::Null;
        assert!(overview_of(&none).unwrap_err().text().contains("diskState"));
    }

    #[test]
    fn a_blocks_summary_is_said_as_the_overview_read_before_it() {
        let data = json!({ "billingToken": psi(),
            "networkPricing": { "billableUnit": 64, "pricePerUnit": 72, "avgUsagePct": "1.2500" },
            "cpuPricing": { "billableUnit": 1_000_000, "pricePerUnit": 81_000, "avgUsagePct": "42.0000" },
            "diskState": state() });
        let (read, scale) = overview_of(&data).unwrap();
        assert_eq!((read.cpu.as_str(), read.net.as_str()), ("8.1000", "0.9000"));
        // The service's event, 96 bytes: block, time, then eleven figures.
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1235u32.to_le_bytes());
        bytes.extend_from_slice(&1_796_385_600u32.to_le_bytes());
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
            bytes.extend_from_slice(&figure.to_le_bytes());
        }
        assert_eq!(bytes.len(), 96);
        let figures = summary(&bytes).unwrap();
        let now = overview_from(&figures, &scale, &read.cpu_usage_pct, &read.net_usage_pct);
        assert_eq!(
            (
                now.block,
                now.spot_text.as_str(),
                now.surge_text.as_str(),
                now.surge_pct.as_str()
            ),
            (1235, "17.0000 psi / MB", "2.1250 psi / MB", "12.5%")
        );
        assert!(now.surge_on);
        assert_eq!(
            (
                now.cpu_text.as_str(),
                now.net_text.as_str(),
                now.cpu_usage_pct.as_str()
            ),
            ("8.2000 psi / ms", "0.9000 psi / kB", "42.0000")
        );
        assert_eq!(
            (
                now.in_use_text.as_str(),
                now.pool_text.as_str(),
                now.left_text.as_str(),
                now.allocated_pct
            ),
            ("8.8 GB", "950.0 MB", "6.7 GB", 65)
        );
        assert_eq!(
            (now.index_text.as_str(), now.index_window.as_str()),
            ("16.4500 psi / MB", "1 day")
        );
        // Anything of another size is not one.
        assert_eq!(summary(&bytes[..95]), None);
        assert_eq!(summary(&[]), None);
    }

    #[test]
    fn a_range_is_read_as_the_services_bars_in_one_query() {
        assert_eq!(
            (range_of(7), range_of(30), range_of(90), range_of(365)),
            ((7_200, 84), (28_800, 90), (86_400, 90), (345_600, 92))
        );
        assert!(bars_query(7).contains("candles(interval: 7200, first: 84)"));
        assert!(bars_query(365).contains("candles(interval: 345600, first: 92)"));
        let bar = |time: u32, complete: bool, close: &str| {
            json!({ "cursor": if complete { time.to_string() } else { "open".to_string() }, "node": { "time": time, "complete": complete,
                "spotOpen": "16.0", "spotHigh": "17.1", "spotLow": "15.9", "spotClose": close, "surgeOpen": "0", "surgeHigh": "0.75", "surgeLow": "0", "surgeClose": "0.1",
                "cpuOpen": "4.3800", "cpuHigh": "8.5000", "cpuLow": "4.2000", "cpuClose": "8.1000", "netOpen": "0.0076", "netHigh": "0.0080", "netLow": "0.0070", "netClose": "0.0072",
                "used": 9_900_000_000u64, "reserved": 1_500_000_000u64, "pool": 950_000_000u64, "unpaid": 1_100_000_000u64, "capacity": 19_000_000_000u64, "index": "16.44" } })
        };
        // Newest first, the open bar at the head: a billable unit of a millisecond, and of 64 bits.
        let data = json!({ "billingToken": psi(), "cpuPricing": { "billableUnit": 1_000_000 }, "networkPricing": { "billableUnit": 64 },
            "candles": { "edges": [bar(1_796_428_800, false, "16.82"), bar(1_796_342_400, true, "16.50")] } });
        let bars = bars_of(&data).unwrap();
        // Oldest first for a chart; the open one last.
        assert_eq!(
            bars.iter()
                .map(|b| (b.time, b.complete, b.spot_close.as_str()))
                .collect::<Vec<_>>(),
            [
                (1_796_342_400, true, "16.5000"),
                (1_796_428_800, false, "16.8200")
            ]
        );
        let b = &bars[1];
        assert_eq!(
            (b.surge_high.as_str(), b.index.as_str()),
            ("0.7500", "16.4400")
        );
        assert_eq!(
            (
                b.cpu_open.as_str(),
                b.cpu_close.as_str(),
                b.net_open.as_str(),
                b.net_close.as_str()
            ),
            ("4.3800", "8.1000", "0.9500", "0.9000")
        );
        assert_eq!(
            (b.in_use, b.system, b.reserved, b.pool, b.capacity),
            (
                8_800_000_000,
                1_100_000_000,
                1_500_000_000,
                950_000_000,
                19_000_000_000
            )
        );
        // A node with no bars yet: none, not an error.
        let none = json!({ "billingToken": psi(), "cpuPricing": { "billableUnit": 1 }, "networkPricing": { "billableUnit": 1 }, "candles": { "edges": [] } });
        assert!(bars_of(&none).unwrap().is_empty());
        assert!(bars_of(&json!({ "candles": null })).is_err());
    }

    #[test]
    fn a_reservations_value_is_what_giving_it_back_pays() {
        let data = json!({ "billingToken": psi(),
            "diskAccount": { "reserved": 109_800_000, "paid": 277_900_000, "accrued": 12_000_000, "redeemable": 12_000_000, "costBasis": "919.0260", "costInUse": "2378.8240", "avgCost": "8.3700", "taken": 1_200_000, "allowance": 4_194_304, "surgePpm": 0, "giveBackValue": "827.1234" },
            "diskState": { "spotPrice": "16.8200" }, "diskParams": { "giveBackFeePpm": 100_000 }, "userResources": { "billingEvents": 1 }, "getBillingConfig": { "historyPrice": 100 } });
        let h = holding_of("alice", &data).unwrap();
        assert!(h.history_on);
        assert_eq!(h.history_price_text, "0.0100 psi");
        assert_eq!(
            (h.reserved_text.as_str(), h.in_use_text.as_str()),
            ("109.8 MB", "277.9 MB")
        );
        assert_eq!(
            (h.waiting, h.waiting_text.as_str()),
            (12_000_000, "12.0 MB")
        );
        assert_eq!(h.avg_cost_text, "8.3700 psi / MB");
        // Not 109.8 MB at 16.82.
        assert_eq!(h.give_back_text, "827.1234 psi");
        assert_eq!(h.give_back_per_mb_text, "7.5330 psi / MB");
        assert_eq!(h.give_back_fee_pct, "10%");
        // What the 277.9 MB in use cost: what a megabyte of it returns to the reservation at when freed.
        assert_eq!(
            (
                h.cost_in_use_text.as_str(),
                h.cost_in_use_per_mb_text.as_str()
            ),
            ("2,378.8240 psi", "8.5600 psi / MB")
        );
        assert!(!h.surge_on);
        assert_eq!(
            (h.taken_text.as_str(), h.allowance_text.as_str()),
            ("1.2 MB", "4.2 MB")
        );
        // An account with none.
        let mut none = data.clone();
        none["diskAccount"] = json!({ "reserved": 0, "paid": 0, "redeemable": 0, "costBasis": "0", "costInUse": "0", "avgCost": "0", "taken": 0, "allowance": 4_194_304, "surgePpm": 250_000, "giveBackValue": "0" });
        none["userResources"] = json!({ "billingEvents": 0 });
        none["getBillingConfig"] = json!({ "historyPrice": "0" });
        let h = holding_of("bob", &none).unwrap();
        assert!(!h.history_on);
        assert_eq!(h.history_price_text, "");
        assert_eq!(
            (
                h.avg_cost_text.as_str(),
                h.give_back_per_mb_text.as_str(),
                h.give_back_text.as_str(),
                h.cost_in_use_per_mb_text.as_str()
            ),
            ("", "", "0.0000 psi", "")
        );
        assert!(h.surge_on);
        assert_eq!(h.surge_pct, "25%");
    }

    #[test]
    fn a_quote_keeps_the_surge_apart_from_the_curves_price() {
        assert!(quote_query(64 * MB, "alice")
            .contains(r#"diskQuote(bytes: 64000000, account: "alice")"#));
        assert!(quote_query(64 * MB, "").contains("diskQuote(bytes: 64000000)"));
        assert!(!quote_query(64 * MB, "").contains("diskAccount"));
        let data = json!({ "billingToken": psi(),
            "diskQuote": { "reserve": { "curve": "1076.7300", "networkSurge": "134.5913", "accountSurge": "10.0000", "total": "1221.3213" },
                "giveBackBytes": 64_000_000, "giveBack": "482.1120", "giveBackFee": "53.5680" },
            "diskAccount": { "reserved": 109_800_000, "costBasis": "919.0260" }, "diskParams": { "giveBackFeePpm": 100_000 } });
        let q = quote_of(64 * MB, &data).unwrap();
        assert_eq!(q.disk_text, "64.0 MB");
        assert_eq!(
            (
                q.curve_text.as_str(),
                q.network_surge_text.as_str(),
                q.account_surge_text.as_str()
            ),
            ("1,076.7300 psi", "134.5913 psi", "10.0000 psi")
        );
        assert_eq!(
            (q.total_text.as_str(), q.total.as_str()),
            ("1,221.3213 psi", "12213213")
        );
        assert_eq!(
            (
                q.give_back_bytes,
                q.give_back_text.as_str(),
                q.give_back_fee_text.as_str(),
                q.give_back.as_str()
            ),
            (64_000_000, "482.1120 psi", "53.5680 psi", "4821120")
        );
        // 64 of 173.8 MB whose basis is 919.0260 + 1076.7300, less a tenth: no surge in it.
        assert_eq!(q.back_text, "661.4244 psi");
        assert!(q.estimate.starts_with("An estimate"));
        // Nobody signed in: nothing of an account.
        let mut anyone = data.clone();
        anyone["diskAccount"] = Value::Null;
        assert_eq!(quote_of(64 * MB, &anyone).unwrap().back_text, "");
    }

    #[test]
    fn giving_back_straight_after_pays_the_basis_less_the_fee_and_never_the_surge() {
        // Nothing held: nine tenths of what the curve was paid.
        assert_eq!(back_after(MB, 10_000, 0, 0, 100_000), 9_000);
        // A cheap reservation held: the average, so less.
        assert_eq!(back_after(MB, 10_000, MB, 2_000, 100_000), 5_400);
        // A dear one held: never more than the curve releases.
        assert_eq!(back_after(MB, 10_000, MB, 90_000, 100_000), 10_000);
        assert_eq!(back_after(0, 0, 0, 0, 100_000), 0);
    }

    /// A kept record: (from reserve, from market, bought, sold, freed, pooled, redeemed), then tokens, then the disk after.
    /// What its writes added and removed is what those say: stored is what was used, removed what was freed and pooled.
    fn node(
        moved: [u64; 7],
        curve: &str,
        surge: &str,
        cost: &str,
        reserved: u64,
        paid: u64,
        basis: &str,
        time: u64,
    ) -> Value {
        json!({ "cursor": format!("c{time}"), "node": { "block": time / 10, "time": time, "diskAdded": moved[0] + moved[1], "diskRemoved": moved[4] + moved[5],
            "diskFromReserve": moved[0], "diskFromMarket": moved[1], "diskBought": moved[2], "diskSold": moved[3], "diskFreed": moved[4], "diskPooled": moved[5], "diskRedeemed": moved[6],
            "diskCurve": curve, "diskSurge": surge, "diskCost": cost, "reserved": reserved, "paid": paid, "costBasis": basis, "costInUse": "0" } })
    }

    #[test]
    fn the_history_says_what_each_transaction_did_newest_first() {
        let day = 86_400;
        let data = json!({ "billingToken": psi(), "diskHistory": { "pageInfo": { "hasPreviousPage": true, "startCursor": "c1" }, "edges": [
            node([0, 0, 256 * MB, 0, 0, 0, 0], "2191.9900", "12.0000", "2203.9900", 256 * MB, 0, "2191.9900", day * 10),
            node([22_800_000, 0, 0, 0, 0, 0, 0], "0", "0", "0", 233_200_000, 22_800_000, "1996.7659", day * 48),
            node([0, 0, 0, 0, 40 * MB, 0, 0], "0", "0", "0", 233_200_000, 0, "1951.8840", day * 69),
            node([0, 0, 0, 100 * MB, 0, 0, 0], "0", "0", "-753.2200", 133_200_000, 0, "1114.8840", day * 78),
            node([0, 5 * MB, 0, 0, 0, 0, 0], "74.0000", "1.0000", "75.0000", 0, 5 * MB, "0", day * 80),
            node([0, 0, 0, 0, 0, 3 * MB, 12 * MB], "0", "0", "0", 12 * MB, 0, "89.2200", day * 83),
            // One transaction that stored a file from the reservation and freed another.
            node([MB, 0, 0, 0, 3 * MB, 0, 0], "0", "0", "0", 14 * MB, MB, "104.0900", day * 84),
        ] } });
        let h = history_of(&data).unwrap();
        assert!(h.more);
        assert_eq!(h.cursor, "c1");
        let said: Vec<_> = h
            .rows
            .iter()
            .map(|m| {
                (
                    m.action.as_str(),
                    m.disk_text.as_str(),
                    m.tokens_text.as_str(),
                    m.kinds.as_str(),
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                ("Use, Free", "+2.0 MB", "", "useReserved free"),
                (
                    "To the pool, From the pool",
                    "+12.0 MB",
                    "",
                    "pooled redeemed"
                ),
                ("Use", "5.0 MB", "-75.0000 psi", "useMarket"),
                ("Give back", "-100.0 MB", "+753.2200 psi", "giveBack"),
                ("Free", "+40.0 MB", "", "free"),
                ("Use", "-22.8 MB", "", "useReserved"),
                ("Reserve", "+256.0 MB", "-2,203.9900 psi", "reserve"),
            ]
        );
        let reserve = &h.rows[6];
        assert_eq!(
            (
                reserve.reserved_text.as_str(),
                reserve.in_use_text.as_str(),
                reserve.avg_cost_text.as_str()
            ),
            ("256.0 MB", "0.0 MB", "8.5624 psi / MB")
        );
        // The surge is said apart from the curve's price.
        assert_eq!(
            reserve.detail,
            "Reserved 256.0 MB: 2,203.9900 psi (curve 2,191.9900 psi + surge 12.0000 psi)"
        );
        assert_eq!(
            h.rows[5].detail,
            "Stored 22.8 MB: 22.8 MB from your reserved disk"
        );
        // A free: no tokens, and no price of the day.
        assert_eq!(
            h.rows[4].detail,
            "Removed 40.0 MB: 40.0 MB returned to your reserved disk"
        );
        assert_eq!(
            h.rows[3].detail,
            "Gave back 100.0 MB: 753.2200 psi paid into your fuel"
        );
        assert_eq!(
            h.rows[2].detail,
            "Stored 5.0 MB: 5.0 MB bought, 75.0000 psi (curve 74.0000 psi + surge 1.0000 psi)"
        );
        assert_eq!(h.rows[2].avg_cost_text, "");
        // Two things in one transaction: each is said.
        assert_eq!(h.rows[0].detail, "Stored 1.0 MB, removed 3.0 MB: 1.0 MB from your reserved disk, 3.0 MB returned to your reserved disk");
        assert_eq!(h.rows[1].detail, "Removed 3.0 MB: 12.0 MB of your share of freed disk became reserved. 3.0 MB were not yours: shared among accounts that paid for disk");
        // An account that keeps no history has none.
        let none = json!({ "billingToken": psi(), "diskHistory": { "pageInfo": { "hasPreviousPage": false }, "edges": [] } });
        assert_eq!(history_of(&none).unwrap(), History::default());
    }

    #[test]
    fn a_row_of_small_writes_says_the_sum_it_is() {
        let token = Token {
            decimals: 4,
            label: "psi".to_string(),
        };
        // The net of what was stored and removed is what was bought, or what returned.
        let bought = Record {
            added: 1_870,
            removed: 256,
            from_market: 1_614,
            curve: 2_023,
            cost: 2_023,
            ..Record::default()
        };
        assert_eq!(sentence(&bought, &token), "Stored 1,870 B, removed 256 B: 1,614 B bought, 0.2023 psi (curve 0.2023 psi + surge 0.0000 psi)");
        let returned = Record {
            added: 1_024,
            removed: 1_614,
            freed: 590,
            ..Record::default()
        };
        assert_eq!(
            sentence(&returned, &token),
            "Stored 1,024 B, removed 1,614 B: 590 B returned to your reserved disk"
        );
        let shared = Record {
            removed: 846,
            freed: 590,
            pooled: 256,
            ..Record::default()
        };
        assert_eq!(sentence(&shared, &token), "Removed 846 B: 590 B returned to your reserved disk. 256 B were not yours: shared among accounts that paid for disk");
        assert_eq!(
            sentence(
                &Record {
                    removed: 256,
                    pooled: 256,
                    ..Record::default()
                },
                &token
            ),
            "Removed 256 B. 256 B were not yours: shared among accounts that paid for disk"
        );
        // As many billed bytes removed as written: a row, and it says nothing changed.
        let same = Record {
            added: 1_024,
            removed: 1_024,
            reserved: 2 * MB,
            paid: 512,
            cost_basis: 2_505_306,
            ..Record::default()
        };
        assert!(same.same() && !same.moved());
        assert_eq!(
            sentence(&same, &token),
            "Wrote 1,024 B, removed 1,024 B: no change to your disk"
        );
        let row = move_of(&same, &token);
        assert_eq!(
            (
                row.kinds.as_str(),
                row.action.as_str(),
                row.disk_text.as_str(),
                row.tokens_text.as_str(),
                row.reserved_text.as_str()
            ),
            ("same", "No change", "", "", "2.0 MB")
        );
        // A transaction that touched no disk at all is no row's.
        assert_eq!(
            move_of(
                &Record {
                    reserved: 2 * MB,
                    ..Record::default()
                },
                &token
            )
            .kinds,
            ""
        );
        // A tenth of a megabyte and more is said in megabytes.
        assert_eq!(
            (small(99_999), small(100_000), small(0)),
            (
                "99,999 B".to_string(),
                "0.1 MB".to_string(),
                "0 B".to_string()
            )
        );
        assert_eq!(sentence(&Record::default(), &token), "");
    }

    #[test]
    fn an_accounts_disk_over_the_bars_is_its_records_carried_forward() {
        let at = |time: u64, in_use: u64, reserved: u64| Move {
            time,
            in_use,
            reserved,
            ..Move::default()
        };
        // Newest first; two in the bar that starts at 800, of which the later is the bar's end.
        let moves = [
            at(950, 30, 70),
            at(870, 20, 80),
            at(810, 10, 90),
            at(320, 0, 100),
        ];
        let times = [600, 700, 800, 900, 1000];
        let own = own_bars(&moves, &times, 100, false);
        assert_eq!(
            own,
            [
                (600, 0, 100),
                (700, 0, 100),
                (800, 20, 80),
                (900, 30, 70),
                (1000, 30, 70)
            ]
            .map(|(time, in_use, reserved)| OwnBar {
                time,
                in_use,
                reserved
            })
        );
        // Nothing older was read and there is more: the bars before the oldest record are not known.
        assert_eq!(
            own_bars(&moves[..3], &times, 100, false)
                .first()
                .map(|b| b.time),
            Some(800)
        );
        // Nothing older exists: it held nothing before.
        assert_eq!(
            own_bars(&moves[..3], &times, 100, true)[0],
            OwnBar {
                time: 600,
                in_use: 0,
                reserved: 0
            }
        );
        assert!(own_bars(&[], &times, 100, false).is_empty());
    }

    #[test]
    fn a_billing_event_gives_the_figures_a_view_shows_without_a_query() {
        let token = Token {
            decimals: 4,
            label: "psi".to_string(),
        };
        let record = Record {
            block: 77,
            time: 1_796_385_600,
            bought: 2 * MB,
            curve: 2_505_306,
            surge: 0,
            cost: 2_505_306,
            reserved: 2 * MB,
            paid: 512,
            cost_basis: 2_505_306,
            cost_in_use: 642,
            ..Record::default()
        };
        assert!(record.moved());
        let live = live_of(&record, 997_606_795, 100_000, &token);
        assert_eq!(
            (
                live.row.action.as_str(),
                live.row.disk_text.as_str(),
                live.row.tokens_text.as_str()
            ),
            ("Reserve", "+2.0 MB", "-250.5306 psi")
        );
        assert_eq!(
            (
                live.reserved_text.as_str(),
                live.in_use_text.as_str(),
                live.avg_cost_text.as_str()
            ),
            ("2.0 MB", "0.000512 MB", "125.2653 psi / MB")
        );
        assert_eq!(
            (
                live.cost_in_use_text.as_str(),
                live.cost_in_use_per_mb_text.as_str()
            ),
            ("0.0642 psi", "125.3906 psi / MB")
        );
        // The cost basis less a tenth: what giving it back pays, as far as the event says.
        assert_eq!(
            (
                live.give_back_text.as_str(),
                live.give_back_per_mb_text.as_str(),
                live.fuel_text.as_str()
            ),
            ("225.4775 psi", "112.7387 psi / MB", "99760.6795")
        );
        // A transaction that only spent fuel moved no disk.
        let plain = Record {
            reserved: 2 * MB,
            paid: 512,
            cost_basis: 2_505_306,
            ..Record::default()
        };
        assert!(!plain.moved());
        assert_eq!(live_of(&plain, 1, 100_000, &token).row.kinds, "");
    }

    #[test]
    fn a_time_is_read_as_seconds_or_as_a_date() {
        assert_eq!(seconds_of(&json!(1_796_385_600u64)), 1_796_385_600);
        assert_eq!(seconds_of(&json!("1796385600")), 1_796_385_600);
        assert_eq!(seconds_of(&json!("2026-12-04T12:00:00Z")), 1_796_385_600);
        assert_eq!(seconds_of(&json!("1970-01-02T00:00:01.000Z")), 86_401);
        assert_eq!(seconds_of(&json!(null)), 0);
    }

    #[test]
    fn the_parameters_are_listed_in_plain_words() {
        let data = json!({ "billingToken": psi(), "getBillingConfig": { "historyPrice": 100, "quietDiscountPpm": 50_000 }, "getNetworkVariables": { "blockReplayFactor": 5, "perBlockSysCpuNs": 20_000_000, "objStorageBytes": "19000000000" },
            "storageCost": { "base": 12, "divisor": 256, "cap": 136 },
            "cpuPricing": { "doublingTimeSec": 600, "halvingTimeSec": 1800, "thresholds": { "idlePct": "45.0000", "congestedPct": "55.0000" } },
            "networkPricing": null,
            "diskParams": { "giveBackFeePpm": 100_000, "surgeTargetRate": 1024, "surgeBlocksAvg": 60, "surgeIdlePpm": 500_000, "surgeCongestedPpm": 1_000_000,
                "surgeDoublingSec": 14_400, "surgeHalvingSec": 3_600, "acctWindowBlocks": 3_600, "acctAllowance": 4_194_304, "acctFactorPpm": 1_000_000, "indexWindowBlocks": 86_400 } });
        let params = params_of(&data);
        let value = |name: &str| {
            params
                .iter()
                .find(|p| p.name == name)
                .map(|p| p.value.as_str())
                .unwrap_or("(none)")
        };
        assert_eq!(value("Replay factor"), "5");
        assert_eq!(
            value("Billing: a kept record of a transaction"),
            "0.0100 psi"
        );
        assert_eq!(
            value("Billing: discount for an account sent no billing event"),
            "5%"
        );
        assert_eq!(value("System CPU per block"), "20 ms");
        assert_eq!(value("Objective storage"), "19.0 GB");
        assert_eq!(value("CPU: idle and congested thresholds"), "45% · 55%");
        assert_eq!(value("CPU: doubling and halving time"), "600 s · 1,800 s");
        assert_eq!(value("Network: doubling and halving time"), "(none)");
        assert_eq!(value("Disk: fee on giving back"), "10%");
        assert_eq!(value("Disk surge: target growth"), "88.5 MB a day");
        assert_eq!(value("Disk surge: account allowance"), "4.2 MB");
        assert_eq!(value("Disk index: averaged over"), "1 day");
        assert_eq!(
            value("Row cost: a row of n bytes"),
            "n + 12 + n²/256 bytes, at most n + 136"
        );
    }
}
