//! The wallet's words: what every view says of an amount, a token, a
//! movement, a row, a receipt, the liveness, and what an address of the
//! wallet's asks for. Nothing here needs a host: it is a function of what
//! it is given, so the same state reads the same in a page and a terminal,
//! and `tests/view_cases.rs` writes down what it says.
//!
//! An account name inside a sentence is written `@name`, and the names so
//! written are returned beside the sentence ([`Said`]): a view marks those
//! and nothing else. A memo never passes through here as a sentence.

use crate::api;

// ---------------------------------------------------------------------
// Sentences that name accounts

/// A sentence and the accounts written `@name` in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    pub text: String,
    pub names: Vec<String>,
    /// What a command did is a SEND: what is said when its outcome is not
    /// known ends "before sending it again" ([`not_known_text`]).
    pub send: bool,
}

impl Said {
    pub fn plain(text: impl Into<String>) -> Said {
        Said { text: text.into(), ..Said::default() }
    }
    pub fn of_a_send(self) -> Said {
        Said { send: true, ..self }
    }
}

/// Collects the names a sentence writes.
#[derive(Default)]
pub struct Names(std::cell::RefCell<Vec<String>>);

impl Names {
    /// `@account`, noted. An empty account is "someone" and no name.
    pub fn at(&self, account: &str) -> String {
        if account.is_empty() {
            return "someone".to_string();
        }
        let mut names = self.0.borrow_mut();
        if !names.iter().any(|n| n == account) {
            names.push(account.to_string());
        }
        format!("@{account}")
    }
    pub fn said(self, text: impl Into<String>) -> Said {
        Said { text: text.into(), names: self.0.into_inner(), send: false }
    }
    pub fn list(self) -> Vec<String> {
        self.0.into_inner()
    }
}

// ---------------------------------------------------------------------
// Tokens and amounts

/// How a token is called: its symbol in capitals, or "Token #3" for one
/// without (a symbol is never all digits, so the two never look alike).
pub fn token_name(id: u32, symbol: &str) -> String {
    if symbol.is_empty() {
        format!("Token #{id}")
    } else {
        symbol.to_ascii_uppercase()
    }
}

pub fn name_of(token: &api::TokenInfo) -> String {
    token_name(token.id, &token.symbol)
}

/// What a person may type for a token: its symbol (3 to 7 letters) or its
/// number ("3", "#3").
pub fn is_token_name(text: &str) -> bool {
    let digits = text.strip_prefix('#').unwrap_or(text);
    let number = !digits.is_empty() && digits.len() <= 10 && digits.bytes().all(|b| b.is_ascii_digit()) && !digits.starts_with('0');
    let symbol = (3..=7).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphabetic());
    number || symbol
}

/// An account name as a person may type it.
pub fn is_account(text: &str) -> bool {
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 18
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

/// A decimal with its whole part in groups of three: "1,234,567.8900".
pub fn grouped(amount: &str) -> String {
    let (whole, rest) = match amount.find('.') {
        Some(dot) => amount.split_at(dot),
        None => (amount, ""),
    };
    let mut text = String::with_capacity(amount.len() + whole.len() / 3);
    for (i, digit) in whole.chars().enumerate() {
        if i != 0 && (whole.len() - i) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text + rest
}

/// "1,204.5000 PSI".
pub fn amount_text(amount: &str, token: &str) -> String {
    format!("{} {token}", grouped(amount))
}

/// A count of smallest units as a decimal with exactly `precision` places.
pub fn from_units(units: u64, precision: u8) -> String {
    let precision = precision as usize;
    let digits = format!("{units:0>width$}", width = precision + 1);
    if precision == 0 {
        return digits;
    }
    format!("{}.{}", &digits[..digits.len() - precision], &digits[digits.len() - precision..])
}

/// What was typed without the commas that group the whole part in threes
/// ("1,000.5" is 1000.5); `None` if a comma stands anywhere else. A comma
/// is never taken out blindly and never read as a decimal point: "1,5",
/// from a keyboard that writes decimals with a comma, is refused, not
/// taken for 15.
fn ungrouped(input: &str) -> Option<String> {
    let text = input.trim();
    if !text.contains(',') {
        return Some(text.to_string());
    }
    let (whole, rest) = match text.find('.') {
        Some(point) => text.split_at(point),
        None => (text, ""),
    };
    let groups: Vec<&str> = whole.split(',').collect();
    let digits = |g: &str| !g.is_empty() && g.bytes().all(|b| b.is_ascii_digit());
    let well = groups.len() >= 2
        && digits(groups[0])
        && groups[0].len() <= 3
        && groups[1..].iter().all(|g| g.len() == 3 && digits(g));
    if rest.contains(',') || !well {
        return None;
    }
    Some(groups.concat() + rest)
}

pub const COMMA_HINT: &str = "A comma only groups thousands here: write 1,000.5 or 1000.5.";
pub const MORE_THAN_ZERO: &str = "Enter more than zero.";

/// What to tell a person whose amount has a comma that groups nothing.
pub fn comma_hint(input: &str) -> Option<&'static str> {
    (input.contains(',') && ungrouped(input).is_none()).then_some(COMMA_HINT)
}

/// What to tell a person whose amount is not one the token can hold: THE
/// refusal, the same wherever an amount is typed. Without `precision` the
/// token's places are not known.
pub fn not_an_amount(input: &str, precision: Option<u8>) -> String {
    if let Some(comma) = comma_hint(input) {
        return comma.to_string();
    }
    match precision {
        None => "Enter a number.".to_string(),
        Some(0) => "Enter a whole number.".to_string(),
        Some(places) => format!("Enter a number with at most {places} decimal places."),
    }
}

/// The whole part and the fraction of a plain decimal ("12", ".5", "7.");
/// `None` if it is not digits around at most one point, or nothing at all.
fn parts(text: &str) -> Option<(&str, &str)> {
    let (whole, frac) = match text.find('.') {
        Some(point) => (&text[..point], &text[point + 1..]),
        None => (text, ""),
    };
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    (digits(whole) && digits(frac) && !(whole.is_empty() && frac.is_empty())).then_some((whole, frac))
}

/// What a person typed, as a count of the token's smallest unit; `None`
/// if it is not an amount this token can hold (not a number, negative,
/// more places than the token has, or too large).
pub fn to_units(input: &str, precision: u8) -> Option<u64> {
    let text = ungrouped(input)?;
    let (whole, frac) = parts(&text)?;
    if frac.len() > precision as usize {
        return None;
    }
    let digits = format!("{whole}{frac:0<width$}", width = precision as usize);
    let digits = digits.trim_start_matches('0');
    if digits.is_empty() {
        return Some(0);
    }
    digits.parse::<u64>().ok()
}

/// What a person typed, as a decimal, for a token whose places are not
/// known here; `None` if it is not a number. The zero that may be left out
/// before the point is put in, and a point with nothing after it dropped.
pub fn plain_amount(input: &str) -> Option<String> {
    let text = ungrouped(input)?;
    let (whole, frac) = parts(&text)?;
    if whole.len() > 20 || frac.len() > 18 {
        return None;
    }
    let whole = if whole.is_empty() { "0" } else { whole };
    Some(if frac.is_empty() { whole.to_string() } else { format!("{whole}.{frac}") })
}

/// What a person typed, as the token writes it; `None` if not an amount.
pub fn normalize(input: &str, precision: u8) -> Option<String> {
    to_units(input, precision).map(|units| from_units(units, precision))
}

/// The sum of amounts of one token, written as that token writes it (an
/// amount that is none counts nothing; a sum past what a token can hold
/// stays at the most it can).
pub fn sum<'a>(amounts: impl IntoIterator<Item = &'a str>, precision: u8) -> String {
    let total = amounts.into_iter().fold(0u64, |total, a| total.saturating_add(to_units(a, precision).unwrap_or(0)));
    from_units(total, precision)
}

/// Whether a decimal is zero ("0", "0.000").
pub fn is_zero(amount: &str) -> bool {
    !amount.bytes().any(|b| (b'1'..=b'9').contains(&b))
}

/// How an amount of a token with this many places looks: "1,250.5000".
pub fn example_amount(precision: u8) -> String {
    if precision == 0 {
        return "1,250".to_string();
    }
    format!("1,250.{:0<width$}", "5", width = precision as usize)
}

/// The largest amount a token with this many places can have.
pub fn largest_amount(precision: u8) -> String {
    from_units(u64::MAX, precision)
}

/// An amount as typed, read (`amount_typed`).
pub fn typed(text: &str, precision: Option<u8>) -> api::Typed {
    let read = match precision {
        Some(places) => to_units(text, places).map(|units| (from_units(units, places), units.to_string())),
        None => plain_amount(text).map(|amount| (amount, String::new())),
    };
    match read {
        Some((amount, units)) => api::Typed { text: grouped(&amount), zero: is_zero(&amount), amount, units, problem: String::new() },
        None => api::Typed { problem: not_an_amount(text, precision), ..api::Typed::default() },
    }
}

/// An amount a command moves: more than zero, in the smallest unit; or
/// the one refusal.
pub fn amount_units(text: &str, precision: u8) -> Result<u64, String> {
    match to_units(text, precision) {
        None => Err(not_an_amount(text, Some(precision))),
        Some(0) => Err(MORE_THAN_ZERO.to_string()),
        Some(units) => Ok(units),
    }
}

/// The length of a memo as the chain counts it, and the most it may be.
pub const MAX_MEMO_BYTES: usize = 80;
pub fn memo_problem(memo: &str) -> Option<String> {
    (memo.len() > MAX_MEMO_BYTES).then(|| format!("A memo may be at most {MAX_MEMO_BYTES} bytes; this is {}.", memo.len()))
}

/// "30 days", "1 day".
pub fn days_text(days: u32) -> String {
    if days == 1 {
        "1 day".to_string()
    } else {
        format!("{days} days")
    }
}

// ---------------------------------------------------------------------
// A movement, in words

/// A history entry in plain words, from the point of view of `me`.
///
/// An entry is worded from the kind of movement (`logic::describe`, which
/// tells the issuer's taking apart from a party's own act) and the two
/// places. A place is "holder held it for owner"; the same
/// account twice is that account's own balance. Where the record does not
/// say who acted (funds leaving an escrow can be moved by its holder or,
/// if it lets them, by its owner), the words do not either. `amount` is
/// the figure as it is shown (grouped), without its token.
pub fn activity_title(kind: &str, from: (&str, &str), to: (&str, &str), amount: &str, me: &str) -> Said {
    let names = Names::default();
    let n = |account: &str| names.at(account);
    let (fh, fo, th, to_) = (from.0, from.1, to.0, to.1);
    let text = match kind {
        "minted" => "Minted".to_string(),
        // Into the issuer's retired address, by a party of the address
        // it left: the user's own, or (as the issuer reads it) a holder's.
        "burned" => {
            if fh == me || fo == me {
                "Burned".to_string()
            } else {
                format!("Burned by {}", n(fh))
            }
        }
        // Out of an address by the token's issuer, using its right.
        "taken" => {
            if fh == fo {
                if fh == me {
                    "Taken by the issuer".to_string()
                } else {
                    format!("Taken from {}", n(fh))
                }
            } else if fh == me {
                // Not from a balance: from what one account held for
                // another, or had sent and it was waiting.
                format!("The issuer took {amount} you held for {}", n(fo))
            } else if fo == me {
                format!("The issuer took {amount} that {} held for you", n(fh))
            } else {
                format!("Taken from what {} held for {}", n(fh), n(fo))
            }
        }
        "transferred" => {
            if fh == me {
                format!("Sent to {}", n(th))
            } else {
                format!("Received from {}", n(fh))
            }
        }
        // The issuer's own account of a movement in books it keeps.
        "reported" => {
            if fh == me {
                format!("Sent to {}, reported by the issuer's contract", n(th))
            } else {
                format!("Received from {}, reported by the issuer's contract", n(fh))
            }
        }
        // Into a transfer that waits: its sender holds it for its
        // receiver. An entry says what happened, not how things stand now.
        "credited" => {
            let (sender, receiver) = (th, to_);
            if sender == me {
                format!("Sent to {}, for them to accept", n(receiver))
            } else if receiver == me {
                format!("{} sent this, for you to accept", n(sender))
            } else {
                // Neither: it was paid out of an escrow the user is part of.
                let holder = if fh == me {
                    "you".to_string()
                } else if fh == sender {
                    "it".to_string()
                } else {
                    n(fh)
                };
                let owner = if fo == me {
                    "you".to_string()
                } else if fo == sender {
                    "them".to_string()
                } else {
                    n(fo)
                };
                format!("{} sent {} {amount} out of what {holder} held for {owner}, for them to accept", n(sender), n(receiver))
            }
        }
        // Out of one, to its receiver.
        "debited" => {
            if fh == me {
                format!("{} accepted your transfer", n(fo))
            } else {
                format!("Received from {}", n(fh))
            }
        }
        // Out of one, back to its sender.
        "returned" => {
            if fh == me {
                format!("Transfer to {} came back", n(fo))
            } else {
                format!("Transfer from {} went back", n(fh))
            }
        }
        // Into the fuel a network's resource service holds for an account.
        // Who paid is known when it came from a balance.
        "fueled" => {
            let payer = if fh == fo { fh } else { "" };
            if to_ == me {
                if payer == me {
                    "Bought fuel".to_string()
                } else if !payer.is_empty() {
                    format!("{} gave you fuel", n(payer))
                } else {
                    "Fuel was added for you".to_string()
                }
            } else if payer == me {
                format!("Bought fuel for {}", n(to_))
            } else if !payer.is_empty() {
                format!("{} bought fuel for {}", n(payer), n(to_))
            } else {
                format!("Fuel was added for {}", n(to_))
            }
        }
        // The service took what waited in the escrow, all of it, into the
        // credit it charges the account's transactions to
        // (gofractally/psibase#2408): nothing was spent by this.
        "fuel-used" => {
            if fo == me {
                format!("{} took your fuel into your credit with it", n(th))
            } else {
                format!("{} took the fuel of {} into its credit", n(th), n(fo))
            }
        }
        "fuel-returned" => {
            if to_ == me {
                format!("{} gave fuel back", n(th))
            } else {
                format!("{} gave fuel back to {}", n(th), n(to_))
            }
        }
        // From a balance into an escrow. Only an account itself spends its
        // balance, so who paid is known.
        "held" => {
            let payer = fh;
            if th == me {
                if to_ == me {
                    format!("You set aside {amount} for yourself")
                } else if payer == me {
                    format!("You set aside {amount} as held for {}", n(to_))
                } else if payer == to_ {
                    format!("{} deposited {amount} with you", n(to_))
                } else {
                    format!("{} added {amount} to what you hold for {}", n(payer), n(to_))
                }
            } else if payer == me {
                if to_ == me {
                    format!("Deposited with {}", n(th))
                } else {
                    format!("Paid into what {} holds for {}", n(th), n(to_))
                }
            } else if payer == th {
                format!("{} now holds {amount} for you", n(th))
            } else {
                format!("{} added {amount} to what {} holds for you", n(payer), n(th))
            }
        }
        // From an escrow into a balance. Its holder may have moved it, or
        // its owner: the record says only where it went.
        "released" => {
            let receiver = th;
            if receiver == me {
                if fh == me {
                    if fo == me {
                        format!("{amount} you had set aside came back to your balance")
                    } else {
                        format!("{amount} you held for {} came back to your balance", n(fo))
                    }
                } else if fo == me {
                    format!("From what {} held for you", n(fh))
                } else {
                    format!("Received from what {} held for {}", n(fh), n(fo))
                }
            } else if fh == me {
                if receiver == fo {
                    format!("{amount} you held for {} went to their balance", n(fo))
                } else {
                    format!("{amount} you held for {} went to {}", n(fo), n(receiver))
                }
            } else if receiver == fh {
                format!("{amount} that {} held for you went to {}'s own balance", n(fh), n(fh))
            } else {
                format!("{amount} that {} held for you went to {}", n(fh), n(receiver))
            }
        }
        // Between two escrows, of one holder or of two.
        "moved" => {
            let what = if fh == me {
                format!("{amount} you held for {}", if fo == me { "yourself".to_string() } else { n(fo) })
            } else {
                format!("{amount} that {} held for {}", n(fh), if fo == me { "you".to_string() } else { n(fo) })
            };
            let whom = if to_ == me { "you".to_string() } else { n(to_) };
            if th == fh {
                if to_ == fo {
                    format!("{what} was moved between two escrows")
                } else {
                    format!("{what} is now held for {whom}")
                }
            } else if th == me {
                format!("{what} is now held by you for {}", if to_ == me { "yourself".to_string() } else { n(to_) })
            } else {
                format!("{what} is now held by {} for {whom}", n(th))
            }
        }
        other => other.to_string(),
    };
    names.said(text)
}

/// What a movement did to the user's balance, as a view marks it: the
/// sign, and the word.
pub fn effect_words(effect: &str) -> (&'static str, &'static str) {
    match effect {
        "incoming" => ("+", "in"),
        "outgoing" => ("\u{2212}", "out"),
        _ => ("", "none"),
    }
}

/// Whether a movement touches an account (either of its two places is it).
pub fn touches(activity: &api::Activity, address: &api::Address, kinds: (u8, u8), tags: (&str, &str)) -> bool {
    let is = |holder: &str, owner: &str, kind: u8, tag: &str| {
        holder == address.trustee && owner == address.beneficiary && kind == address.kind && tag == address.tag
    };
    is(&activity.from_holder, &activity.from_owner, kinds.0, tags.0) || is(&activity.to_holder, &activity.to_owner, kinds.1, tags.1)
}

/// An activity as its row.
pub fn activity_row(activity: api::Activity, token: &api::TokenInfo, me: &str) -> api::ActivityRow {
    let name = name_of(token);
    let figure = grouped(&activity.amount);
    let said = activity_title(
        &activity.kind,
        (&activity.from_holder, &activity.from_owner),
        (&activity.to_holder, &activity.to_owner),
        &figure,
        me,
    );
    let (sign, effect) = effect_words(&activity.effect);
    // "2026-12-03T10:00:01.000Z": its day and its clock, as written (UTC).
    let (day, clock) = match activity.time.split_once('T') {
        Some((day, rest)) => (day.to_string(), rest.chars().take(8).collect()),
        None => (String::new(), String::new()),
    };
    api::ActivityRow {
        title: said.text,
        names: said.names,
        memo: activity.memo.clone(),
        sent_memo: activity.sent_memo.clone(),
        amount: format!("{figure} {name}"),
        figure: format!("{sign}{figure}"),
        sign: sign.to_string(),
        effect: effect.to_string(),
        kind: activity.kind.clone(),
        token_id: activity.token_id,
        token_name: name,
        time: activity.time.clone(),
        day,
        clock,
        activity,
    }
}

// ---------------------------------------------------------------------
// Receipts and liveness

/// What a view says of a command that was APPLIED: the host's reply to
/// `submit` said so (both hosts answer `Applied` only from the node's
/// reply to a push that waited for application). A host confirms
/// application without naming a block when the node's reply has no
/// `Psibase-In-Block` (clpsi driver.rs `outcome_of` / `applied_at`; the
/// browser's supervisor.ts `pushAnswered`): then it is "applied", no more.
pub fn receipt_text(done: &str, block: Option<u32>) -> String {
    match block {
        Some(block) if block > 0 => format!("{done}: applied in block {block}"),
        _ => format!("{done}: applied"),
    }
}

/// What is said of a command the host gave up hearing of (the failure
/// kind `unknown-outcome`): it may have been applied. Never "applied".
/// `send`: the command was a Send, whose ending is its own; every other
/// verb's is "before trying again".
pub fn not_known_text(done: &str, send: bool) -> String {
    let again = if send { "sending it again" } else { "trying again" };
    format!("{done}; {}. Look at the token's activity before {again}.", api::NOT_KNOWN)
}

/// What is said of a command that was handed over and is not yet heard
/// of. NO PATH SAYS THIS TODAY: `host::submit` is one call that answers
/// when the transaction was applied or with why not, and tells the plugin
/// nothing in between (not even that the user approved and it was sent).
/// The words are here so that they are the plugin's when a host says so.
pub fn waiting_text(done: &str) -> String {
    format!("{done}; waiting to hear that it was applied")
}

/// Milliseconds since 1970 as `HH:MM:SS` (UTC).
pub fn clock_of_ms(ms: u64) -> String {
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}", s % 86_400 / 3600, s % 3600 / 60, s % 60)
}

/// The state of the liveness: from the plugin's sync status
/// (`api::sync::*`) and how long nothing was heard.
pub fn live_state(status: &str, quiet_ms: u64, heard: bool) -> &'static str {
    match status {
        api::sync::LIVE if heard && quiet_ms > api::live::STALL_MS => api::live::SILENT,
        api::sync::LIVE => api::live::LIVE,
        api::sync::ANSWERED => api::live::SNAPSHOT,
        api::sync::STALE => api::live::ENDED,
        api::sync::FAILED => api::live::FAILED,
        _ => api::live::STARTING,
    }
}

/// The liveness in words. `heard_ms`: when the node was last heard from
/// (0: never); `now_ms`: when this is asked.
pub fn liveness(status: &str, reason: &str, head: u32, block: u32, heard_ms: u64, now_ms: u64) -> api::Liveness {
    let quiet_ms = if heard_ms == 0 { 0 } else { now_ms.saturating_sub(heard_ms) };
    let state = live_state(status, quiet_ms, heard_ms != 0);
    let heard = if heard_ms == 0 { String::new() } else { clock_of_ms(heard_ms) };
    let when = if heard.is_empty() { String::new() } else { format!(" · heard {heard} UTC") };
    let why = if reason.is_empty() { String::new() } else { format!(": {reason}") };
    const OUT_OF_DATE: &str = "What you see may be out of date until the connection is back.";
    let (label, title, text) = match state {
        api::live::LIVE => ("Live", "Your wallet updates by itself as things happen.", format!("Live · head block {head}{when}")),
        api::live::SILENT => (
            "Stalled",
            "No news has come for a while: the chain stopped or this connection hangs (which of the two cannot be told from here).",
            format!("Stalled · no news since {heard} UTC · last block heard {head} · the stream is open and silent"),
        ),
        api::live::ENDED => ("Reconnecting", OUT_OF_DATE, format!("Reconnecting · as of block {block}, NOT current{why}{when}")),
        api::live::SNAPSHOT => (
            "Not live",
            "The network is busy and is not sending updates. What you see is read again about once a minute.",
            format!("Not live · as of block {block}, a snapshot{why}{when}"),
        ),
        api::live::FAILED => (
            "Reconnecting",
            "Your wallet could not be loaded yet. Trying again.",
            format!("Reconnecting · your wallet cannot be read now{why} (asked again shortly)"),
        ),
        _ => ("Connecting", OUT_OF_DATE, "Connecting · reading your wallet from the network".to_string()),
    };
    api::Liveness {
        state: state.to_string(),
        label: label.to_string(),
        title: title.to_string(),
        text,
        head,
        block,
        heard,
        quiet_ms,
        stall_ms: api::live::STALL_MS,
    }
}

// ---------------------------------------------------------------------
// The first screen, and rows

/// "3 tokens", "1 token", "100 tokens and more".
pub fn tokens_title(count: usize, more: bool) -> String {
    match (count, more) {
        (n, true) => format!("{n} tokens and more"),
        (1, _) => "1 token".to_string(),
        (n, _) => format!("{n} tokens"),
    }
}

/// "Nothing is waiting for you", "2 transfers waiting for you".
pub fn waiting_title(count: usize, more: bool) -> String {
    match (count, more) {
        (n, true) => format!("{n} transfers waiting for you, and more"),
        (0, _) => "Nothing is waiting for you".to_string(),
        (1, _) => "1 transfer waiting for you".to_string(),
        (n, _) => format!("{n} transfers waiting for you"),
    }
}

pub const NOT_SIGNED_IN: &str = "Sign in to see what you hold.";
pub const NO_TOKENS: &str = "You hold no tokens yet.";
pub const BANNER_HINT: &str = "Open it to accept or decline";

/// The newest transfer that waits for the user, for the first screen.
pub struct Newest<'a> {
    pub creditor: &'a str,
    pub amount: &'a str,
    pub token: u32,
    pub token_name: &'a str,
    pub memo: &'a str,
}

/// The head of the first screen. `tokens`: how many are listed;
/// `incoming`: how many transfers wait for the user.
pub fn home(user: &str, tokens: usize, more_tokens: bool, incoming: usize, more_incoming: bool, newest: Option<Newest>, liveness: api::Liveness) -> api::Home {
    if user.is_empty() {
        return api::Home { empty: NOT_SIGNED_IN.to_string(), liveness, ..api::Home::default() };
    }
    let mut home = api::Home {
        user: user.to_string(),
        title: tokens_title(tokens, more_tokens),
        waiting: waiting_title(incoming, more_incoming),
        empty: if tokens == 0 { NO_TOKENS.to_string() } else { String::new() },
        liveness,
        ..api::Home::default()
    };
    if let Some(newest) = newest {
        home.banner = format!("@{} sent you {}", newest.creditor, amount_text(newest.amount, newest.token_name));
        home.banner_memo = newest.memo.to_string();
        home.banner_hint = BANNER_HINT.to_string();
        home.banner_token = newest.token;
        home.names = vec![newest.creditor.to_string()];
    }
    home
}

/// What happens to a token when somebody sends the user some.
pub fn arrival(state: &str) -> &'static str {
    match state {
        api::state::ACCEPT => "Goes straight into your balance",
        api::state::REJECT => "Refused: a transfer to you fails",
        _ => "Arrives after you accept",
    }
}

/// The same, as a sentence about the token by name.
pub fn arrival_sentence(state: &str, token: &str) -> String {
    match state {
        api::state::ACCEPT => format!("What people send you of {token} goes straight into your balance."),
        api::state::REJECT => format!("Nobody can send you {token}."),
        _ => format!("What people send you of {token} waits until you accept or decline it."),
    }
}

/// `/token/<id>/<trustee>/<type>[/<tag>]`: the tag as the name it is,
/// else its hex digits.
pub fn route(token: u32, address: &api::Address) -> String {
    let mut route = format!("/token/{token}/{}/{}", address.trustee, address.kind);
    if !address.tag.is_empty() {
        route.push('/');
        route.push_str(&match api::name_of_tag(&address.tag) {
            Some(name) => percent_encode(&name),
            None => address.tag.clone(),
        });
    }
    route
}

/// The words of one of the user's accounts.
///
/// - Their balance: the token, what can be spent, what happens to what
///   they are sent; with it what waits for them and what they hold for
///   others, where there is any.
/// - A sub-account: its name, and whether it stays when empty.
/// - What a keeper holds: the token, and how it comes back.
pub struct AccountFacts<'a> {
    pub me: &'a str,
    pub token: &'a api::TokenInfo,
    pub address: api::Address,
    pub amount: &'a str,
    /// The balance's: `state::*`, what waits for the user of this token
    /// (summed; empty for none), what the user holds for others.
    pub state: &'a str,
    pub waiting: &'a str,
    pub held_for_others: &'a str,
    /// A sub-account's name, and whether its tag is one.
    pub name: &'a str,
    pub named: bool,
    /// A keeper's terms.
    pub withdrawable: bool,
    pub whole_only: bool,
    /// The token's issuer has frozen it.
    pub frozen: bool,
}

/// An address as the token's issuer names it in a sentence: "@bob's
/// balance", "what @exchange holds for @bob".
pub fn issuers_place(address: &api::Address) -> String {
    if address.is_own() {
        format!("@{}'s balance", address.trustee)
    } else if address.kind == tokens2_core::kind::PENDING {
        format!("what @{} sent @{} and waits", address.trustee, address.beneficiary)
    } else {
        format!("what @{} holds for @{}", address.trustee, address.beneficiary)
    }
}

pub fn account_row(f: AccountFacts) -> api::AccountRow {
    let names = Names::default();
    let token_name = name_of(f.token);
    let amount = amount_text(f.amount, &token_name);
    let figure = grouped(f.amount);
    let mine = f.address.trustee == f.me;
    let token_text = f.token.id.to_string();
    let of = |kind: &str| api::Draft { token: f.token.id, token_text: token_text.clone(), ..api::Draft::of(kind) };
    let action = |label: &str, primary: bool, form: bool, draft: api::Draft| api::RowAction { label: label.to_string(), primary, form, draft };
    let own = api::Address::own(f.me);
    let spendable = f.address.is_own() && !is_zero(f.amount);
    // The billing service's escrow of its own fuel kind: the token service
    // knows nothing of fuel.
    let fuel = crate::logic::is_fuel(&f.address.trustee, f.address.kind);
    let (what, detail, mut status, actions, group, keeper) = if f.address.is_own() {
        let mut notes = Vec::new();
        if !f.waiting.is_empty() && !is_zero(f.waiting) {
            notes.push(format!("{} waiting for you", grouped(f.waiting)));
        }
        if !f.held_for_others.is_empty() && !is_zero(f.held_for_others) {
            notes.push(format!("you hold {} for others", grouped(f.held_for_others)));
        }
        let mut actions = Vec::new();
        if spendable {
            actions.push(action("Send", true, true, of(api::draft::SEND)));
            actions.push(action("New account", false, true, of(api::draft::NEW_ACCOUNT)));
        }
        (token_name.clone(), arrival(f.state).to_string(), notes.join(" · "), actions, "Yours".to_string(), String::new())
    } else if mine {
        let what = if f.named { f.name.to_string() } else { format!("{} (its tag is not a name)", f.name) };
        let kept = f.address.kind == api::sub_account::KEPT;
        let detail = if kept { "stays when empty" } else { "gone when empty" };
        let mut actions = Vec::new();
        if f.named {
            let between = |from: &api::Address, to: &api::Address| api::Draft { from: from.clone(), to: to.clone(), ..of(api::draft::MOVE) };
            actions.push(action("Put in", false, true, between(&own, &f.address)));
            if !is_zero(f.amount) {
                actions.push(action("Take out", true, true, between(&f.address, &own)));
            }
        } else {
            actions.push(action("Say its name", false, true, of(api::draft::NAME_ACCOUNT)));
        }
        (what, detail.to_string(), String::new(), actions, "Yours".to_string(), String::new())
    } else {
        let keeper = f.address.trustee.clone();
        let k = names.at(&keeper);
        let status = if f.withdrawable {
            format!("It is yours, and {k} keeps it until you take it back.")
        } else if fuel {
            format!("It pays for this account's transactions. Only {k} moves it.")
        } else {
            format!("It is yours, but only {k} can move it.")
        };
        let detail = if fuel {
            "fuel".to_string()
        } else if f.address.name.is_empty() && !f.address.tag.is_empty() {
            format!("account type {} · tag {}", f.address.kind, f.address.tag)
        } else if !f.address.name.is_empty() {
            format!("account type {} · \"{}\"", f.address.kind, f.address.name)
        } else {
            format!("account type {}", f.address.kind)
        };
        let custody = |kind: &str| api::Draft { account: keeper.clone(), type_text: f.address.kind.to_string(), tag: f.address.tag.clone(), ..of(kind) };
        let mut actions = Vec::new();
        if f.withdrawable && !is_zero(f.amount) {
            // All of it, at once: complete as it stands.
            actions.push(action("Withdraw", true, false, api::Draft { amount: f.amount.to_string(), ..custody(api::draft::WITHDRAW) }));
        }
        // A keeper's own account, the one without a tag: adding to it and
        // taking part of it are forms.
        if f.address.kind >= api::link::FIRST_KEEPER_KIND && f.address.tag.is_empty() {
            actions.push(action("Deposit more", false, true, custody(api::draft::DEPOSIT)));
            if f.withdrawable && !f.whole_only && !is_zero(f.amount) {
                actions.push(action("Withdraw part", false, true, custody(api::draft::WITHDRAW)));
            }
        }
        (token_name.clone(), detail, status, actions, format!("Kept by {k}"), keeper)
    };
    if f.frozen {
        let frozen = "Frozen by the token's issuer: nothing goes in or out until it is unfrozen.";
        status = if status.is_empty() { frozen.to_string() } else { format!("{frozen} {status}") };
    }
    api::AccountRow {
        route: route(f.token.id, &f.address),
        token: f.token.clone(),
        token_name,
        address: f.address,
        keeper,
        group,
        amount: f.amount.to_string(),
        spendable,
        shown: api::Shown { what, detail, amount, figure, status, actions, names: names.list() },
    }
}

/// The words of a transfer that waits. `first`: the user holds none of
/// the token and has said nothing about it, so accepting it is agreeing to
/// its terms. `from_now_on`: the view wants "Always accept" offered.
pub fn waiting_shown(t: &api::PendingTransfer, token_name: &str, first: bool, from_now_on: bool) -> api::Shown {
    let names = Names::default();
    let amount = amount_text(&t.amount, token_name);
    let figure = grouped(&t.amount);
    let row = |kind: &str, other: &str| api::Draft {
        token: t.token_id,
        token_text: t.token_id.to_string(),
        account: other.to_string(),
        tag: t.tag.clone(),
        ..api::Draft::of(kind)
    };
    let action = |label: &str, primary: bool, draft: api::Draft| api::RowAction { label: label.to_string(), primary, form: false, draft };
    if t.frozen {
        // Frozen by the token's issuer: neither of its two accounts moves
        // it until it is unfrozen, so nothing is offered.
        let what = if t.incoming { format!("{} sent you", names.at(&t.creditor)) } else { format!("You sent {}", names.at(&t.debitor)) };
        return api::Shown {
            what,
            detail: String::new(),
            amount,
            figure,
            status: "Frozen by the token's issuer: it can be neither accepted nor sent back nor taken back until it is unfrozen.".to_string(),
            actions: Vec::new(),
            names: names.list(),
        };
    }
    if t.incoming {
        let mut actions = vec![
            action(if first { "Agree and accept" } else { "Accept" }, true, row(api::draft::ACCEPT, &t.creditor)),
            action("Decline", false, row(api::draft::DECLINE, &t.creditor)),
        ];
        if from_now_on {
            let always = api::Draft { option: api::state::ACCEPT.to_string(), from_now_on: true, ..row(api::draft::TOKEN_STATE, "") };
            actions.push(action(&format!("Always accept {token_name}"), false, api::Draft { tag: String::new(), ..always }));
        }
        api::Shown {
            what: format!("{} sent you", names.at(&t.creditor)),
            detail: if first { "You hold none of this token: accepting it is agreeing to its terms.".to_string() } else { String::new() },
            amount,
            figure,
            status: String::new(),
            actions,
            names: names.list(),
        }
    } else {
        api::Shown {
            what: format!("You sent {}", names.at(&t.debitor)),
            detail: String::new(),
            amount,
            figure,
            status: format!("Waiting for {} to accept. Until they do, you can take it back.", names.at(&t.debitor)),
            actions: vec![action("Take back", true, row(api::draft::CANCEL, &t.debitor))],
            names: names.list(),
        }
    }
}

// ---------------------------------------------------------------------
// Addresses of the wallet's: what a link asks for

/// `%XX` and `+` undone, as a query writes text; `None` if it is not UTF-8.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 3 <= bytes.len() => match u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16) {
                Ok(byte) => {
                    out.push(byte);
                    i += 2;
                }
                Err(_) => out.push(b'%'),
            },
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

/// Text as a query writes it (what `URLSearchParams` writes: letters,
/// digits and `*-._` as they are, a space as `+`, the rest as `%XX`).
pub fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(byte as char),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// The parts of a query, in order; the first of a name is the one read.
pub struct Params(Vec<(String, String)>);

impl Params {
    pub fn parse(query: &str) -> Params {
        let query = query.strip_prefix('?').unwrap_or(query);
        Params(
            query
                .split('&')
                .filter(|part| !part.is_empty())
                .filter_map(|part| {
                    let (name, value) = part.split_once('=').unwrap_or((part, ""));
                    Some((percent_decode(name)?, percent_decode(value)?))
                })
                .collect(),
        )
    }
    pub fn get(&self, name: &str) -> &str {
        self.0.iter().find(|(n, _)| n == name).map_or("", |(_, value)| value.as_str())
    }
}

fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// An amount as a LINK writes one: the digits before the point may be
/// left out (".1"), those after it may not ("1."); kept with its zero.
pub fn link_amount(text: &str) -> Option<String> {
    let (whole, frac) = match text.split_once('.') {
        Some((whole, frac)) => (whole, Some(frac)),
        None => (text, None),
    };
    let whole_ok = whole.is_empty() || (all_digits(whole) && whole.len() <= 20);
    let ok = match frac {
        Some(frac) => whole_ok && all_digits(frac) && frac.len() <= 18,
        None => all_digits(whole) && whole.len() <= 20,
    };
    if !ok {
        return None;
    }
    Some(if whole.is_empty() { format!("0{text}") } else { text.to_string() })
}

/// A token as a link names it: its number (kept as a number), or its
/// symbol (three to seven letters, kept in lower case); else nothing.
fn link_token(text: &str) -> (u32, String) {
    if all_digits(text) && text.len() <= 10 && !text.starts_with('0') {
        if let Ok(id) = text.parse::<u32>() {
            return (id, id.to_string());
        }
        return (0, String::new());
    }
    if (3..=7).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphabetic()) {
        return (0, text.to_ascii_lowercase());
    }
    (0, String::new())
}

/// What a `/send` link asks for: each part kept only if it has the form
/// it should; the rest is dropped and the payer fills it in.
fn send_parts(params: &Params) -> api::Draft {
    let mut draft = api::Draft::of(api::draft::SEND);
    let to = params.get("to");
    if is_account(to) {
        draft.account = to.to_string();
    }
    (draft.token, draft.token_text) = link_token(params.get("token"));
    if let Some(amount) = link_amount(params.get("amount")) {
        draft.amount = amount;
    }
    let memo = params.get("memo");
    if memo.len() <= MAX_MEMO_BYTES {
        draft.memo = memo.to_string();
    }
    draft
}

/// The address a link asks to go back to, if it is one the wallet
/// follows: an `https` page of `account`'s own site on this network
/// (`<account>.<root>`, exactly). Otherwise an app could use the wallet to
/// send a visitor anywhere with "paid" attached. Returns (followed,
/// refused): the address that is followed (empty: none), and whether one
/// was named that is not. WHAT WAS NAMED AND REFUSED IS NOT RETURNED: its
/// text is the link's author's, and nothing a view shows is made of it.
pub fn return_of(given: &str, account: &str, root: &str) -> (String, bool) {
    if given.is_empty() {
        return (String::new(), false);
    }
    let refused = || (String::new(), true);
    if root.is_empty() || account.is_empty() {
        return refused();
    }
    // The scheme, then the host up to where a path, a query or a fragment
    // begins (a backslash ends it too, as a browser reads one).
    let Some(rest) = given.strip_prefix("https://") else { return refused() };
    let end = rest.find(|c| matches!(c, '/' | '?' | '#' | '\\')).unwrap_or(rest.len());
    let (host, after) = rest.split_at(end);
    // Nothing a browser would read differently from what is compared: no
    // user name, no control character or space anywhere.
    if host.contains('@') || given.chars().any(|c| c.is_control() || c.is_whitespace()) || after.starts_with('\\') {
        return refused();
    }
    if !host.eq_ignore_ascii_case(&format!("{account}.{root}")) {
        return refused();
    }
    let after = if after.is_empty() { "/" } else { after };
    (format!("https://{}{after}", host.to_ascii_lowercase()), false)
}

/// `back` with `status=<status>` written into its query (replacing one
/// that is there), before any fragment.
pub fn link_back(back: &str, status: &str) -> String {
    let (address, fragment) = match back.find('#') {
        Some(at) => back.split_at(at),
        None => (back, ""),
    };
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let mut parts: Vec<String> =
        query.split('&').filter(|part| !part.is_empty() && *part != "status" && !part.starts_with("status=")).map(str::to_string).collect();
    parts.push(format!("status={}", percent_encode(status)));
    format!("{path}?{}{fragment}", parts.join("&"))
}

/// The address for a draft: a request for payment, or a keeper's page.
pub fn link_to(draft: &api::Draft) -> Result<String, String> {
    let mut parts = Vec::new();
    let mut add = |name: &str, value: &str| {
        if !value.is_empty() {
            parts.push(format!("{name}={}", percent_encode(value)));
        }
    };
    // A link this app makes names the token by number, which never changes.
    let token = if draft.token != 0 { draft.token.to_string() } else { draft.token_text.trim().to_string() };
    let path = match draft.kind.as_str() {
        api::draft::SEND => {
            add("to", draft.account.trim());
            add("token", &token);
            add("amount", draft.amount.trim());
            add("memo", &draft.memo);
            "/send"
        }
        kind @ (api::draft::DEPOSIT | api::draft::WITHDRAW) => {
            add("custodian", draft.account.trim());
            add("kind", draft.type_text.trim());
            add("token", &token);
            add("amount", draft.amount.trim());
            if kind == api::draft::DEPOSIT {
                "/deposit"
            } else {
                "/withdraw"
            }
        }
        _ => return Err("A link is made for a payment request, a deposit or a withdrawal.".to_string()),
    };
    Ok(format!("{path}?{}", parts.join("&")))
}

/// What a link that asks for a payment fixes: the members the user does
/// not edit ([`api::Draft::fixed`]).
fn fixed(names: &[&str]) -> Option<Vec<String>> {
    Some(names.iter().map(|n| n.to_string()).collect())
}

/// Reads an address of the wallet's. THE ROUTES ARE THE PAGE'S
/// (ui/src/router.tsx): `/`, `/send`, `/receive`, `/request`, `/invoice`,
/// `/deposit`, `/withdraw`, `/permission-request`, `/history`,
/// `/token/<id>`, `/settings`, `/issuer`. Anything else is not an address
/// the wallet reads (the page's router shows its first screen for one; a
/// view that was GIVEN an address says that it is none).
fn read_link(route: &str, query: &str, root: &str) -> api::Linked {
    let params = Params::parse(query);
    let problem = |what: &str, problem: &str| api::Linked { what: what.to_string(), problem: problem.to_string(), ..api::Linked::default() };
    let page = |what: &str| api::Linked { what: what.to_string(), ..api::Linked::default() };
    let route = route.trim_end_matches('/');
    if let Some(id) = route.strip_prefix("/token/") {
        // One token's own screen, by its number. (An account's own route,
        // `/token/<id>/<trustee>/<type>[/<tag>]`, which the page has no
        // screen for yet, is its token's.)
        let (token, token_text) = link_token(id.split('/').next().unwrap_or_default());
        if token == 0 {
            return problem(api::link::TOKEN, "It does not say which token.");
        }
        return api::Linked { draft: api::Draft { token, token_text, ..api::Draft::default() }, ..page(api::link::TOKEN) };
    }
    match route {
        "" => page(api::link::HOME),
        "/receive" => page(api::link::RECEIVE),
        "/request" => page(api::link::REQUEST),
        "/history" => page(api::link::HISTORY),
        "/settings" => page(api::link::SETTINGS),
        "/issuer" => page(api::link::ISSUER),
        "/send" => api::Linked { what: api::link::SEND.to_string(), draft: send_parts(&params), ..api::Linked::default() },
        "/invoice" => {
            let what = api::link::INVOICE;
            let asked = send_parts(&params);
            if asked.account.is_empty() {
                return problem(what, "It does not say who is to be paid.");
            }
            if asked.token == 0 && asked.token_text.is_empty() {
                return problem(what, "It does not say which token.");
            }
            if asked.amount.is_empty() || is_zero(&asked.amount) {
                return problem(what, "It does not say how much.");
            }
            // What is asked is what is paid: none of it is the payer's to
            // edit here (somebody who wants to send something else uses Send).
            let asked = api::Draft { fixed: fixed(&["account", "amount", "token", "memo"]), ..asked };
            let (back, back_refused) = return_of(params.get("return"), &asked.account, root);
            api::Linked { what: what.to_string(), draft: asked, back, back_refused, ..api::Linked::default() }
        }
        "/deposit" | "/withdraw" => {
            let what = if route == "/deposit" { api::link::DEPOSIT } else { api::link::WITHDRAW };
            let keeper = params.get("custodian");
            if !is_account(keeper) {
                return problem(what, "It does not say who holds it.");
            }
            let kind = params.get("kind");
            let number = (all_digits(kind) && kind.len() <= 3 && (kind == "0" || !kind.starts_with('0'))).then(|| kind.parse::<u32>().ok()).flatten();
            let Some(number) = number.filter(|n| *n <= 255) else {
                return problem(what, "It does not say in which of its holdings.");
            };
            // The types below are the network's own (a transfer that
            // waits, fuel): nobody deposits into them or takes from them
            // by hand.
            if number < api::link::FIRST_KEEPER_KIND as u32 {
                return problem(what, "It names a holding that is not a custodian's: nothing is deposited there or taken from it here.");
            }
            let (token, token_text) = link_token(params.get("token"));
            if token == 0 && token_text.is_empty() {
                return problem(what, "It does not say which token.");
            }
            // Nothing else is read: no memo, no tag, nobody else to hold it for.
            let draft = api::Draft {
                account: keeper.to_string(),
                type_text: number.to_string(),
                token,
                token_text,
                amount: link_amount(params.get("amount")).unwrap_or_default(),
                // Who holds it, in which holding and which token are the
                // link's; so is that there is no memo and no tag. HOW MUCH
                // is the user's to say, as on the page (ui/src/pages/
                // custody.tsx: the amount a link names only fills the
                // field in; a link need name none).
                fixed: fixed(&["token", "account", "type", if route == "/deposit" { "memo" } else { "tag" }]),
                ..api::Draft::of(what)
            };
            let (back, back_refused) = return_of(params.get("return"), keeper, root);
            api::Linked { what: what.to_string(), draft, back, back_refused, ..api::Linked::default() }
        }
        "/permission-request" => {
            let what = api::link::PERMISSION;
            let app = params.get("app");
            if !is_account(app) {
                return problem(what, "It does not say which app asks.");
            }
            let (mut token, mut token_text) = link_token(params.get("token"));
            if token == 0 && token_text.is_empty() {
                // Either way of naming it by symbol.
                let symbol = params.get("symbol");
                if (3..=7).contains(&symbol.len()) && symbol.bytes().all(|b| b.is_ascii_alphabetic()) {
                    (token, token_text) = (0, symbol.to_ascii_lowercase());
                }
            }
            if token == 0 && token_text.is_empty() {
                return problem(what, "It does not say which token.");
            }
            let amount = |name: &str| link_amount(params.get(name)).filter(|text| !is_zero(text));
            let Some(each) = amount("each") else { return problem(what, "It does not say how much one payment may be.") };
            let Some(total) = amount("total") else { return problem(what, "It does not say how much may be taken in all.") };
            let days = params.get("days");
            let days_ok = all_digits(days) && days.len() <= 3 && !days.starts_with('0') && days.parse::<u32>().is_ok_and(|d| d <= api::link::MAX_DAYS);
            if !days_ok {
                return problem(what, &format!("It does not say over how many days, from 1 to {}.", api::link::MAX_DAYS));
            }
            let user = params.get("user");
            if !user.is_empty() && !is_account(user) {
                return problem(what, "It does not say whose account it asks about.");
            }
            let draft = api::Draft {
                account: app.to_string(),
                token,
                token_text,
                each,
                total,
                days: days.to_string(),
                fixed: fixed(&["account", "token", "each", "total", "days"]),
                ..api::Draft::of(api::draft::ALLOW)
            };
            let (back, back_refused) = return_of(params.get("return"), app, root);
            api::Linked { what: what.to_string(), draft, user: user.to_string(), back, back_refused, ..api::Linked::default() }
        }
        _ => problem("", NOT_A_LINK),
    }
}

pub const NOT_A_LINK: &str = "That is not an address the wallet reads.";

/// Whether a link asks for a payment: then what it asks is fixed, and
/// where the user is afterwards is said.
pub fn asks_for_payment(what: &str) -> bool {
    matches!(what, api::link::INVOICE | api::link::DEPOSIT | api::link::WITHDRAW | api::link::PERMISSION)
}

/// A link as it is answered: with what is said of where the user is
/// afterwards. The sentence names the account the link is of (who is
/// paid, the keeper, the app: a name the form shows anyway, checked to be
/// an account name) and NOTHING of the address the link asked to go to.
pub fn link(route: &str, query: &str, root: &str) -> api::Linked {
    let mut linked = read_link(route, query, root);
    if linked.problem.is_empty() && asks_for_payment(&linked.what) {
        let names = Names::default();
        let of = names.at(&linked.draft.account);
        linked.back_note = if linked.back_refused {
            format!("It asked to send you on to another address afterwards. That address is not the site of {of}, so you will stay in your wallet.")
        } else if !linked.back.is_empty() {
            format!("Afterwards you go back to {of}.")
        } else {
            "Afterwards you stay in your wallet.".to_string()
        };
        linked.names = names.list();
    }
    linked
}

/// For a permission request about another account than the one signed
/// in: the sentence that says so (the page's, ui/src/pages/
/// permission-request.tsx). `me`: the signed-in account; empty: nobody.
pub fn asked_as(mut linked: api::Linked, me: &str) -> api::Linked {
    if linked.what == api::link::PERMISSION && linked.problem.is_empty() && !linked.user.is_empty() && !me.is_empty() && linked.user != me {
        let names = Names(std::cell::RefCell::new(std::mem::take(&mut linked.names)));
        let (app, asked, mine) = (names.at(&linked.draft.account), names.at(&linked.user), names.at(me));
        linked.user_note = format!("{app} asked as {asked}, and this wallet is {mine}. A permission given here would be {mine}'s, which is not who {app} would take payments from.");
        linked.names = names.list();
    }
    linked
}
