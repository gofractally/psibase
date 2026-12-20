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
        Said {
            text: text.into(),
            ..Said::default()
        }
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
    /// `account` is the text a record holds the account as; what is
    /// written and noted is its NAME (`names::written`: the spelling of a
    /// hashed account, never the `#` text of its number once the host was
    /// asked).
    pub fn at(&self, account: &str) -> String {
        if account.is_empty() {
            return "someone".to_string();
        }
        let account = crate::names::written(account);
        let mut names = self.0.borrow_mut();
        if !names.iter().any(|n| *n == account) {
            names.push(account.clone());
        }
        format!("@{account}")
    }
    pub fn said(self, text: impl Into<String>) -> Said {
        Said {
            text: text.into(),
            names: self.0.into_inner(),
            send: false,
        }
    }
    pub fn list(self) -> Vec<String> {
        self.0.into_inner()
    }
}

// ---------------------------------------------------------------------
// Tokens and amounts

/// A token nothing is known of (it is gone, or its details were not
/// read): its number. A token that IS known is called by the one rule,
/// [`name_of`].
pub fn unknown_token(id: u32) -> String {
    format!("Token #{id}")
}

/// HOW A TOKEN IS CALLED: `api::TokenInfo::label` (its issuer's name of
/// it, whole). `token` is one made to be read (`names::called`: its
/// label is of its issuer's spelling), never a row's own.
pub fn name_of(token: &api::TokenInfo) -> String {
    if token.label.is_empty() {
        return unknown_token(token.id);
    }
    token.label.clone()
}

/// What an issuer may call its token, as a person typed it (letters in
/// either case: a name has small letters only, so capitals are read as
/// small). `Err`: why it is not a name, in words.
pub fn issuer_token_name(
    typed: &str,
) -> std::result::Result<tokens_core::name::TokenName, &'static str> {
    let name = typed.trim().to_ascii_lowercase();
    if let Some(name) = tokens_core::name::TokenName::parse(&name) {
        return Ok(name);
    }
    let well_formed = !name.is_empty()
        && name.len() <= tokens_core::name::MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.contains("--");
    Err(if well_formed {
        NAME_DOES_NOT_FIT
    } else {
        NOT_A_TOKEN_NAME
    })
}

pub const NOT_A_TOKEN_NAME: &str =
    "A token's name is 1 to 18 letters, digits and hyphens, starting with a letter, with no two hyphens together.";
/// A name is stored as one 64-bit number; most names of 12 characters or
/// fewer fit, and a longer one fits where its letters are common ones.
pub const NAME_DOES_NOT_FIT: &str =
    "That name is too long to store: a name is kept in 64 bits, and this one needs more. Try a shorter one.";

/// What a person may type for a token: what it is called
/// (`tokens_core::name::label`: "psi", "mybank.usd-savings",
/// "alice.#3") or its number ("3", "#3").
pub fn is_token_name(text: &str) -> bool {
    crate::logic::token_name(text).is_ok()
}

/// An account name as a person may type it.
pub fn is_account(text: &str) -> bool {
    psibase::is_account_name(text)
}

/// A receiver on ANOTHER network, as a person writes one
/// ("bob@closed.localhost"): the account's name and the network's host.
/// `None` for anything else. (The same form as the page's,
/// `ui/src/lib/host.ts`.)
pub fn elsewhere(text: &str) -> Option<(String, String)> {
    let text = text.trim().to_ascii_lowercase();
    let (name, network) = text.split_once('@')?;
    let (host, port) = network.split_once(':').unwrap_or((network, "0"));
    let label = |l: &str| {
        !l.is_empty()
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let ok = is_account(name)
        && host.split('.').all(label)
        && !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|b| b.is_ascii_digit());
    ok.then(|| (name.to_string(), network.to_string()))
}

/// What the wallet says of a receiver on another network, until its
/// send hands over to the bridge's own form there.
pub fn on_another_network(name: &str, network: &str) -> String {
    format!(
        "{name} is on another network, {network}. Send it with the Bridge app (Enter opens it)."
    )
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

/// "1,204.5000 psi".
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
    format!(
        "{}.{}",
        &digits[..digits.len() - precision],
        &digits[digits.len() - precision..]
    )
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
    (digits(whole) && digits(frac) && !(whole.is_empty() && frac.is_empty()))
        .then_some((whole, frac))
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
    Some(if frac.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{frac}")
    })
}

/// What a person typed, as the token writes it; `None` if not an amount.
pub fn normalize(input: &str, precision: u8) -> Option<String> {
    to_units(input, precision).map(|units| from_units(units, precision))
}

/// The sum of amounts of one token, written as that token writes it (an
/// amount that is none counts nothing; a sum past what a token can hold
/// stays at the most it can).
pub fn sum<'a>(amounts: impl IntoIterator<Item = &'a str>, precision: u8) -> String {
    let total = amounts.into_iter().fold(0u64, |total, a| {
        total.saturating_add(to_units(a, precision).unwrap_or(0))
    });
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
        Some(places) => {
            to_units(text, places).map(|units| (from_units(units, places), units.to_string()))
        }
        None => plain_amount(text).map(|amount| (amount, String::new())),
    };
    match read {
        Some((amount, units)) => api::Typed {
            text: grouped(&amount),
            zero: is_zero(&amount),
            amount,
            units,
            problem: String::new(),
        },
        None => api::Typed {
            problem: not_an_amount(text, precision),
            ..api::Typed::default()
        },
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
    (memo.len() > MAX_MEMO_BYTES).then(|| {
        format!(
            "A memo may be at most {MAX_MEMO_BYTES} bytes; this is {}.",
            memo.len()
        )
    })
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
pub fn activity_title(
    kind: &str,
    from: (&str, &str),
    to: (&str, &str),
    amount: &str,
    me: &str,
) -> Said {
    let names = Names::default();
    let n = |account: &str| names.at(account);
    let (fh, fo, th, to_) = (from.0, from.1, to.0, to.1);
    let text = match kind {
        "minted" => "Minted".to_string(),
        // Into the issuer's retired address, by a party of the address
        // it left: the user's own, or (as the issuer reads it) a holder's.
        "burned" => {
            if api::same_account(&fh, &me) || api::same_account(&fo, &me) {
                "Burned".to_string()
            } else {
                format!("Burned by {}", n(fh))
            }
        }
        // Out of an address by the token's issuer, using its right.
        "taken" => {
            if api::same_account(&fh, &fo) {
                if api::same_account(&fh, &me) {
                    "Taken by the issuer".to_string()
                } else {
                    format!("Taken from {}", n(fh))
                }
            } else if api::same_account(&fh, &me) {
                // Not from a balance: from what one account held for
                // another, or had sent and it was waiting.
                format!("The issuer took {amount} you held for {}", n(fo))
            } else if api::same_account(&fo, &me) {
                format!("The issuer took {amount} that {} held for you", n(fh))
            } else {
                format!("Taken from what {} held for {}", n(fh), n(fo))
            }
        }
        "transferred" => {
            if api::same_account(&fh, &me) {
                format!("Sent to {}", n(th))
            } else {
                format!("Received from {}", n(fh))
            }
        }
        // The issuer's own account of a movement in books it keeps.
        "reported" => {
            if api::same_account(&fh, &me) {
                format!("Sent to {}, reported by the issuer's contract", n(th))
            } else {
                format!("Received from {}, reported by the issuer's contract", n(fh))
            }
        }
        // Into a transfer that waits: its sender holds it for its
        // receiver. An entry says what happened, not how things stand now.
        "credited" => {
            let (sender, receiver) = (th, to_);
            if api::same_account(&sender, &me) {
                format!("Sent to {}, for them to accept", n(receiver))
            } else if api::same_account(&receiver, &me) {
                format!("{} sent this, for you to accept", n(sender))
            } else {
                // Neither: it was paid out of an escrow the user is part of.
                let holder = if api::same_account(&fh, &me) {
                    "you".to_string()
                } else if api::same_account(&fh, &sender) {
                    "it".to_string()
                } else {
                    n(fh)
                };
                let owner = if api::same_account(&fo, &me) {
                    "you".to_string()
                } else if api::same_account(&fo, &sender) {
                    "them".to_string()
                } else {
                    n(fo)
                };
                format!(
                    "{} sent {} {amount} out of what {holder} held for {owner}, for them to accept",
                    n(sender),
                    n(receiver)
                )
            }
        }
        // Out of one, to its receiver.
        "debited" => {
            if api::same_account(&fh, &me) {
                format!("{} accepted your transfer", n(fo))
            } else {
                format!("Received from {}", n(fh))
            }
        }
        // Out of one, back to its sender.
        "returned" => {
            if api::same_account(&fh, &me) {
                format!("Transfer to {} came back", n(fo))
            } else {
                format!("Transfer from {} went back", n(fh))
            }
        }
        // Into the fuel a network's resource service holds for an account.
        // Who paid is known when it came from a balance.
        "fueled" => {
            let payer = if api::same_account(&fh, &fo) { fh } else { "" };
            if api::same_account(&to_, &me) {
                if api::same_account(&payer, &me) {
                    "Fuel refill".to_string()
                } else if !payer.is_empty() {
                    format!("Fuel refill from {}", n(payer))
                } else {
                    "Fuel refill".to_string()
                }
            } else if api::same_account(&payer, &me) {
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
            if api::same_account(&fo, &me) {
                format!("{} took your fuel into your credit with it", n(th))
            } else {
                format!("{} took the fuel of {} into its credit", n(th), n(fo))
            }
        }
        "fuel-returned" => {
            if api::same_account(&to_, &me) {
                format!("{} gave fuel back", n(th))
            } else {
                format!("{} gave fuel back to {}", n(th), n(to_))
            }
        }
        // From a balance into an escrow. Only an account itself spends its
        // balance, so who paid is known.
        "held" => {
            let payer = fh;
            if api::same_account(&th, &me) {
                if api::same_account(&to_, &me) {
                    format!("You set aside {amount} for yourself")
                } else if api::same_account(&payer, &me) {
                    format!("You set aside {amount} as held for {}", n(to_))
                } else if payer == to_ {
                    format!("{} deposited {amount} with you", n(to_))
                } else {
                    format!(
                        "{} added {amount} to what you hold for {}",
                        n(payer),
                        n(to_)
                    )
                }
            } else if api::same_account(&payer, &me) {
                if api::same_account(&to_, &me) {
                    format!("Deposited with {}", n(th))
                } else {
                    format!("Paid into what {} holds for {}", n(th), n(to_))
                }
            } else if payer == th {
                format!("{} now holds {amount} for you", n(th))
            } else {
                format!(
                    "{} added {amount} to what {} holds for you",
                    n(payer),
                    n(th)
                )
            }
        }
        // From an escrow into a balance. Its holder may have moved it, or
        // its owner: the record says only where it went.
        "released" => {
            let receiver = th;
            if api::same_account(&receiver, &me) {
                if api::same_account(&fh, &me) {
                    if api::same_account(&fo, &me) {
                        format!("{amount} you had set aside came back to your balance")
                    } else {
                        format!("{amount} you held for {} came back to your balance", n(fo))
                    }
                } else if api::same_account(&fo, &me) {
                    format!("Taken into your balance from {}", n(fh))
                } else {
                    format!("Received from what {} held for {}", n(fh), n(fo))
                }
            } else if api::same_account(&fh, &me) {
                if api::same_account(&receiver, &fo) {
                    format!("{amount} you held for {} went to their balance", n(fo))
                } else {
                    format!("{amount} you held for {} went to {}", n(fo), n(receiver))
                }
            } else if api::same_account(&receiver, &fh) {
                format!(
                    "{amount} that {} held for you went to {}'s own balance",
                    n(fh),
                    n(fh)
                )
            } else {
                format!(
                    "{amount} that {} held for you went to {}",
                    n(fh),
                    n(receiver)
                )
            }
        }
        // Between two escrows, of one holder or of two.
        // An app moving what it holds FOR ITSELF into what it holds for
        // the user is, to the user, the app now holding that much for
        // them: where it lay before is the app's business.
        "moved"
            if api::same_account(&fh, &fo)
                && api::same_account(&th, &fh)
                && api::same_account(&to_, &me)
                && !api::same_account(&fh, &me) =>
        {
            format!("{} now holds {amount} for you", n(th))
        }
        "moved" => {
            let what = if api::same_account(&fh, &me) {
                format!(
                    "{amount} you held for {}",
                    if api::same_account(&fo, &me) {
                        "yourself".to_string()
                    } else {
                        n(fo)
                    }
                )
            } else {
                format!(
                    "{amount} that {} held for {}",
                    n(fh),
                    if api::same_account(&fo, &me) {
                        "you".to_string()
                    } else {
                        n(fo)
                    }
                )
            };
            let whom = if api::same_account(&to_, &me) {
                "you".to_string()
            } else {
                n(to_)
            };
            if api::same_account(&th, &fh) {
                if api::same_account(&to_, &fo) {
                    format!("{what} was moved between two escrows")
                } else {
                    format!("{what} is now held for {whom}")
                }
            } else if api::same_account(&th, &me) {
                format!(
                    "{what} is now held by you for {}",
                    if api::same_account(&to_, &me) {
                        "yourself".to_string()
                    } else {
                        n(to_)
                    }
                )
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
/// reply to a push that waited for `block`, which names the block the
/// transaction is in). `block` is that block's number; a host that named
/// none (`host::Applied::block` is optional) is said as "applied", no more.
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
    let again = if send {
        "sending it again"
    } else {
        "trying again"
    };
    format!(
        "{done}; {}. Look at the token's activity before {again}.",
        api::NOT_KNOWN
    )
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
    format!(
        "{:02}:{:02}:{:02}",
        s % 86_400 / 3600,
        s % 3600 / 60,
        s % 60
    )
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
pub fn liveness(
    status: &str,
    reason: &str,
    head: u32,
    block: u32,
    heard_ms: u64,
    now_ms: u64,
) -> api::Liveness {
    let quiet_ms = if heard_ms == 0 {
        0
    } else {
        now_ms.saturating_sub(heard_ms)
    };
    let state = live_state(status, quiet_ms, heard_ms != 0);
    let heard = if heard_ms == 0 {
        String::new()
    } else {
        clock_of_ms(heard_ms)
    };
    let when = if heard.is_empty() {
        String::new()
    } else {
        format!(" · heard {heard} UTC")
    };
    let why = if reason.is_empty() {
        String::new()
    } else {
        format!(": {reason}")
    };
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
pub fn home(
    user: &str,
    tokens: usize,
    more_tokens: bool,
    incoming: usize,
    more_incoming: bool,
    newest: Option<Newest>,
    liveness: api::Liveness,
) -> api::Home {
    if user.is_empty() {
        return api::Home {
            empty: NOT_SIGNED_IN.to_string(),
            liveness,
            ..api::Home::default()
        };
    }
    let mut home = api::Home {
        user: user.to_string(),
        title: tokens_title(tokens, more_tokens),
        waiting: waiting_title(incoming, more_incoming),
        empty: if tokens == 0 {
            NO_TOKENS.to_string()
        } else {
            String::new()
        },
        liveness,
        ..api::Home::default()
    };
    if let Some(newest) = newest {
        home.banner = format!(
            "@{} sent you {}",
            newest.creditor,
            amount_text(newest.amount, newest.token_name)
        );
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
        api::state::ACCEPT => {
            format!("What people send you of {token} goes straight into your balance.")
        }
        api::state::REJECT => format!("Nobody can send you {token}."),
        _ => format!("What people send you of {token} waits until you accept or decline it."),
    }
}

/// `/token/<id>/<trustee>/<type>[/<tag>]`: the tag as it is shown to
/// `me` (`api::tag_text`: its decimal digits, or the name of a
/// sub-account of the user's own), and no segment where there is none.
/// `api::tag_of_text` reads the segment back.
pub fn route(me: &str, token: u32, address: &api::Address) -> String {
    let mut route = format!("/token/{token}/{}/{}", address.trustee, address.kind);
    if address.tag != 0 {
        route.push('/');
        // (A name is letters, digits and hyphens: nothing to encode.)
        route.push_str(&address.tag_text(me));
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
    /// What a sub-account is called: its name, or its tag's number where
    /// the tag is no name's code.
    pub name: &'a str,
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
    } else if address.kind == tokens_core::kind::WAITING {
        format!(
            "what @{} sent @{} and waits",
            address.trustee, address.beneficiary
        )
    } else {
        format!(
            "what @{} holds for @{}",
            address.trustee, address.beneficiary
        )
    }
}

pub fn account_row(f: AccountFacts) -> api::AccountRow {
    let names = Names::default();
    let token_name = name_of(f.token);
    let amount = amount_text(f.amount, &token_name);
    let figure = grouped(f.amount);
    let mine = f.address.trustee == f.me;
    let token_text = f.token.id.to_string();
    let of = |kind: &str| api::Draft {
        token: f.token.id,
        token_text: token_text.clone(),
        ..api::Draft::of(kind)
    };
    let action = |label: &str, primary: bool, form: bool, draft: api::Draft| api::RowAction {
        label: label.to_string(),
        primary,
        form,
        draft,
    };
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
            notes.push(format!(
                "you hold {} for others",
                grouped(f.held_for_others)
            ));
        }
        let mut actions = Vec::new();
        if spendable {
            actions.push(action("Send", true, true, of(api::draft::SEND)));
            actions.push(action(
                "New account",
                false,
                true,
                of(api::draft::NEW_ACCOUNT),
            ));
        }
        (
            token_name.clone(),
            arrival(f.state).to_string(),
            notes.join(" · "),
            actions,
            "Yours".to_string(),
            String::new(),
        )
    } else if mine {
        // (One whose tag is no name's code is called by its number, and
        // is put into and taken out of like any other: its row's actions
        // go by its address.)
        let what = f.name.to_string();
        let kept = f.address.kind == api::sub_account::KEPT;
        let detail = if kept {
            "stays when empty"
        } else {
            "gone when empty"
        };
        let mut actions = Vec::new();
        let between = |from: &api::Address, to: &api::Address| api::Draft {
            from: from.clone(),
            to: to.clone(),
            ..of(api::draft::MOVE)
        };
        actions.push(action("Put in", false, true, between(&own, &f.address)));
        if !is_zero(f.amount) {
            actions.push(action("Take out", true, true, between(&f.address, &own)));
        }
        (
            what,
            detail.to_string(),
            String::new(),
            actions,
            "Yours".to_string(),
            String::new(),
        )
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
        } else if f.address.name.is_empty() && f.address.tag != 0 {
            format!("account type {} · tag {}", f.address.kind, f.address.tag)
        } else if !f.address.name.is_empty() {
            format!("account type {} · \"{}\"", f.address.kind, f.address.name)
        } else {
            format!("account type {}", f.address.kind)
        };
        let custody = |kind: &str| api::Draft {
            account: keeper.clone(),
            type_text: f.address.kind.to_string(),
            tag: f.address.tag_text(f.me),
            ..of(kind)
        };
        let mut actions = Vec::new();
        if f.withdrawable && !is_zero(f.amount) {
            // All of it, at once: complete as it stands.
            actions.push(action(
                "Withdraw",
                true,
                false,
                api::Draft {
                    amount: f.amount.to_string(),
                    ..custody(api::draft::WITHDRAW)
                },
            ));
        }
        // A keeper's own account, the one without a tag: adding to it and
        // taking part of it are forms.
        if f.address.kind >= api::link::FIRST_KEEPER_KIND && f.address.tag == 0 {
            actions.push(action(
                "Deposit more",
                false,
                true,
                custody(api::draft::DEPOSIT),
            ));
            if f.withdrawable && !f.whole_only && !is_zero(f.amount) {
                actions.push(action(
                    "Withdraw part",
                    false,
                    true,
                    custody(api::draft::WITHDRAW),
                ));
            }
        }
        (
            token_name.clone(),
            detail,
            status,
            actions,
            format!("Kept by {k}"),
            keeper,
        )
    };
    if f.frozen {
        let frozen = "Frozen by the token's issuer: nothing goes in or out until it is unfrozen.";
        status = if status.is_empty() {
            frozen.to_string()
        } else {
            format!("{frozen} {status}")
        };
    }
    api::AccountRow {
        route: route(f.me, f.token.id, &f.address),
        token: f.token.clone(),
        token_name,
        address: f.address,
        keeper,
        group,
        amount: f.amount.to_string(),
        spendable,
        shown: api::Shown {
            what,
            detail,
            amount,
            figure,
            status,
            actions,
            names: names.list(),
        },
    }
}

// ---------------------------------------------------------------------
// The badge

/// WHERE A PRESS ON A NOTICE OF THE WALLET'S BADGE GOES: the place of the
/// notice's own transfer in the wallet's page, [`badge_place`]. This is
/// what every such place begins with (the page's route `waiting/:id`,
/// ui/src/lib/waiting-place.ts: keep the two the same).
pub const BADGE_PLACE: &str = "/waiting/";

/// THE PLACE OF THE WAITING TRANSFER `tag` IN THE WALLET'S PAGE: its
/// number in decimal digits, as the page holds a tag. The page shows that
/// one transfer there with what can be done about it, does nothing by
/// being opened, and says so where the transfer no longer waits.
pub fn badge_place(tag: u64) -> String {
    format!("{BADGE_PLACE}{tag}")
}

/// THE TRANSFERS OF `waiting` THAT WAIT FOR `me` TO ACCEPT THEM: those
/// `me` is the receiver of (the account whose acceptance is what is
/// missing), the NEWEST FIRST. Not those `me` sent, which wait for
/// another. A waiting transfer's tag is its number in the chain's
/// sequence: a later one has a greater tag.
pub fn waiting_for<'a>(
    me: &str,
    waiting: &'a [crate::logic::PendingLine],
) -> Vec<&'a crate::logic::PendingLine> {
    let mut mine: Vec<&crate::logic::PendingLine> = waiting
        .iter()
        .filter(|transfer| !me.is_empty() && api::same_account(&transfer.debitor, me))
        .collect();
    mine.sort_by(|a, b| (b.tag, b.token_id, &b.creditor).cmp(&(a.tag, a.token_id, &a.creditor)));
    mine
}

/// THE WALLET'S BADGE (`psibase_client_plugin::badge`), of the transfers
/// that wait for the user (`for_me`: [`waiting_for`], newest first).
///
/// - The count is of TRANSFERS, whatever their amounts.
/// - A notice for each of the newest: who sent how much of what, in the
///   words of the list (`waiting_shown`: "... sent you", and the amount
///   as the wallet writes it), and that it waits for the user, or that
///   its token's issuer froze it. Plain text: the sender by its spelling
///   and no `@`, since nothing marks a name in a notice. THE SENDER'S
///   MEMO IS NOT IN IT: a notice is shown outside the wallet, among other
///   apps' notices, and says only what the wallet itself words.
/// - `id` is the transfer's number (its tag), `at` the seconds of the
///   block it was sent in (the number's high half): both from the chain.
/// - `path` is the transfer's own place in the page ([`badge_place`]).
///
/// `token_name`: how a token is called ([`name_of`]).
pub fn badge(
    for_me: &[&crate::logic::PendingLine],
    token_name: impl Fn(u32) -> String,
) -> psibase_client_plugin::Result<psibase_client_plugin::badge::Badge> {
    use psibase_client_plugin::badge::{Badge, Notice, NOTICES_MAX};
    Badge::of(
        for_me.len() as u32,
        for_me.iter().take(NOTICES_MAX).map(|transfer| Notice {
            id: transfer.tag,
            title: format!(
                "{} sent you {}",
                crate::names::written(&transfer.creditor),
                amount_text(&transfer.amount, &token_name(transfer.token_id))
            ),
            text: if transfer.frozen {
                "Frozen by the token's issuer"
            } else {
                "Waiting for you to accept"
            }
            .to_string(),
            path: badge_place(transfer.tag),
            at: tokens_core::log::seconds(transfer.tag),
        }),
    )
}

/// The words of a transfer that waits. `first`: the user holds none of
/// the token and has said nothing about it, so accepting it is agreeing to
/// its terms. `from_now_on`: the view wants "Always accept" offered.
pub fn waiting_shown(
    t: &api::PendingTransfer,
    token_name: &str,
    first: bool,
    from_now_on: bool,
) -> api::Shown {
    let names = Names::default();
    let amount = amount_text(&t.amount, token_name);
    let figure = grouped(&t.amount);
    let row = |kind: &str, other: &str| api::Draft {
        token: t.token_id,
        token_text: t.token_id.to_string(),
        account: other.to_string(),
        // (A waiting transfer's tag is the service's number for it.)
        tag: api::tag_text(t.tag, tokens_core::kind::WAITING, false),
        ..api::Draft::of(kind)
    };
    let action = |label: &str, primary: bool, draft: api::Draft| api::RowAction {
        label: label.to_string(),
        primary,
        form: false,
        draft,
    };
    if t.frozen {
        // Frozen by the token's issuer: neither of its two accounts moves
        // it until it is unfrozen, so nothing is offered.
        let what = if t.incoming {
            format!("{} sent you", names.at(&t.creditor))
        } else {
            format!("You sent {}", names.at(&t.debitor))
        };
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
            action(
                if first { "Agree and accept" } else { "Accept" },
                true,
                row(api::draft::ACCEPT, &t.creditor),
            ),
            action("Decline", false, row(api::draft::DECLINE, &t.creditor)),
        ];
        if from_now_on {
            let always = api::Draft {
                option: api::state::ACCEPT.to_string(),
                from_now_on: true,
                ..row(api::draft::TOKEN_STATE, "")
            };
            actions.push(action(
                &format!("Always accept {token_name}"),
                false,
                api::Draft {
                    tag: String::new(),
                    ..always
                },
            ));
        }
        api::Shown {
            what: format!("{} sent you", names.at(&t.creditor)),
            detail: if first {
                "You hold none of this token: accepting it is agreeing to its terms.".to_string()
            } else {
                String::new()
            },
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
            status: format!(
                "Waiting for {} to accept. Until they do, you can take it back.",
                names.at(&t.debitor)
            ),
            actions: vec![action(
                "Take back",
                true,
                row(api::draft::CANCEL, &t.debitor),
            )],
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
            b'%' if i + 3 <= bytes.len() => {
                match u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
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
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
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
        self.0
            .iter()
            .find(|(n, _)| n == name)
            .map_or("", |(_, value)| value.as_str())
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
    Some(if whole.is_empty() {
        format!("0{text}")
    } else {
        text.to_string()
    })
}

/// A token as a link names it: (its number, its text). A NUMBER is kept
/// as the number (with its digits as the text). WHAT THE TOKEN IS CALLED
/// ("psi", "mybank.usd-savings", "alice.#3", "#3": any text
/// `logic::token_name` reads, in either case) is kept as its text in small
/// letters, with the number 0: the form finds the token by it, as it does
/// for what a person types. Anything else names no token: `(0, "")`.
fn link_token(text: &str) -> (u32, String) {
    if all_digits(text) {
        if text.len() <= 10 && !text.starts_with('0') {
            if let Ok(id) = text.parse::<u32>() {
                return (id, id.to_string());
            }
        }
        return (0, String::new());
    }
    let called = text.trim().to_ascii_lowercase();
    if crate::logic::token_name(&called).is_ok() {
        return (0, called);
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
    let Some(rest) = given.strip_prefix("https://") else {
        return refused();
    };
    let end = rest
        .find(|c| matches!(c, '/' | '?' | '#' | '\\'))
        .unwrap_or(rest.len());
    let (host, after) = rest.split_at(end);
    // Nothing a browser would read differently from what is compared: no
    // user name, no control character or space anywhere.
    if host.contains('@')
        || given.chars().any(|c| c.is_control() || c.is_whitespace())
        || after.starts_with('\\')
    {
        return refused();
    }
    if !host.eq_ignore_ascii_case(&format!("{account}.{root}")) {
        return refused();
    }
    let after = if after.is_empty() { "/" } else { after };
    (
        format!("https://{}{after}", host.to_ascii_lowercase()),
        false,
    )
}

/// `back` with `status=<status>` written into its query (replacing one
/// that is there), before any fragment.
pub fn link_back(back: &str, status: &str) -> String {
    let (address, fragment) = match back.find('#') {
        Some(at) => back.split_at(at),
        None => (back, ""),
    };
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let mut parts: Vec<String> = query
        .split('&')
        .filter(|part| !part.is_empty() && *part != "status" && !part.starts_with("status="))
        .map(str::to_string)
        .collect();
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
    let token = if draft.token != 0 {
        draft.token.to_string()
    } else {
        draft.token_text.trim().to_string()
    };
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
        _ => {
            return Err(
                "A link is made for a payment request, a deposit or a withdrawal.".to_string(),
            )
        }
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
/// `/token/<id>`, `/token?token=`, `/settings`, `/issuer`. Anything else
/// is not an address the wallet reads (the page's router shows its first
/// screen for one; a view that was GIVEN an address says that it is none).
///
/// A TOKEN IS NAMED IN A PATH BY ITS NUMBER ONLY, and by what it is called
/// only in a query (`/token?token=alice.gold`, `/send?token=alice.gold`):
/// a label has a dot in it wherever it is `issuer.name`, and a site
/// answers a path whose last name has a dot as a file's (404 where there
/// is none), so `/token/alice.gold` could never be opened as a document.
fn read_link(route: &str, query: &str, root: &str) -> api::Linked {
    let params = Params::parse(query);
    let problem = |what: &str, problem: &str| api::Linked {
        what: what.to_string(),
        problem: problem.to_string(),
        ..api::Linked::default()
    };
    let page = |what: &str| api::Linked {
        what: what.to_string(),
        ..api::Linked::default()
    };
    let route = route.trim_end_matches('/');
    if let Some(id) = route.strip_prefix("/token/") {
        // One token's own screen, by its number. (An account's own
        // route, `/token/<id>/<trustee>/<type>[/<tag>]`, which the page
        // has no screen for yet, is its token's.)
        let (token, token_text) = link_token(id.split('/').next().unwrap_or_default());
        if token == 0 {
            return problem(api::link::TOKEN, "It does not say which token.");
        }
        return api::Linked {
            draft: api::Draft {
                token,
                token_text,
                ..api::Draft::default()
            },
            ..page(api::link::TOKEN)
        };
    }
    match route {
        "" => page(api::link::HOME),
        "/token" => {
            // One token's own screen, by what it is called (or by its
            // number): `/token?token=mybank.usd-savings`.
            let (token, token_text) = link_token(params.get("token"));
            if token == 0 && token_text.is_empty() {
                return problem(api::link::TOKEN, "It does not say which token.");
            }
            api::Linked {
                draft: api::Draft {
                    token,
                    token_text,
                    ..api::Draft::default()
                },
                ..page(api::link::TOKEN)
            }
        }
        "/receive" => page(api::link::RECEIVE),
        "/request" => page(api::link::REQUEST),
        "/history" => page(api::link::HISTORY),
        "/settings" => page(api::link::SETTINGS),
        "/issuer" => page(api::link::ISSUER),
        "/send" => api::Linked {
            what: api::link::SEND.to_string(),
            draft: send_parts(&params),
            ..api::Linked::default()
        },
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
            let asked = api::Draft {
                fixed: fixed(&["account", "amount", "token", "memo"]),
                ..asked
            };
            let (back, back_refused) = return_of(params.get("return"), &asked.account, root);
            api::Linked {
                what: what.to_string(),
                draft: asked,
                back,
                back_refused,
                ..api::Linked::default()
            }
        }
        "/deposit" | "/withdraw" => {
            let what = if route == "/deposit" {
                api::link::DEPOSIT
            } else {
                api::link::WITHDRAW
            };
            let keeper = params.get("custodian");
            if !is_account(keeper) {
                return problem(what, "It does not say who holds it.");
            }
            let kind = params.get("kind");
            let number =
                (all_digits(kind) && kind.len() <= 3 && (kind == "0" || !kind.starts_with('0')))
                    .then(|| kind.parse::<u32>().ok())
                    .flatten();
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
                fixed: fixed(&[
                    "token",
                    "account",
                    "type",
                    if route == "/deposit" { "memo" } else { "tag" },
                ]),
                ..api::Draft::of(what)
            };
            let (back, back_refused) = return_of(params.get("return"), keeper, root);
            api::Linked {
                what: what.to_string(),
                draft,
                back,
                back_refused,
                ..api::Linked::default()
            }
        }
        "/permission-request" => {
            let what = api::link::PERMISSION;
            let app = params.get("app");
            if !is_account(app) {
                return problem(what, "It does not say which app asks.");
            }
            let (token, token_text) = link_token(params.get("token"));
            if token == 0 && token_text.is_empty() {
                return problem(what, "It does not say which token.");
            }
            let amount = |name: &str| link_amount(params.get(name)).filter(|text| !is_zero(text));
            let Some(each) = amount("each") else {
                return problem(what, "It does not say how much one payment may be.");
            };
            let Some(total) = amount("total") else {
                return problem(what, "It does not say how much may be taken in all.");
            };
            let days = params.get("days");
            let days_ok = all_digits(days)
                && days.len() <= 3
                && !days.starts_with('0')
                && days.parse::<u32>().is_ok_and(|d| d <= api::link::MAX_DAYS);
            if !days_ok {
                return problem(
                    what,
                    &format!(
                        "It does not say over how many days, from 1 to {}.",
                        api::link::MAX_DAYS
                    ),
                );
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
            api::Linked {
                what: what.to_string(),
                draft,
                user: user.to_string(),
                back,
                back_refused,
                ..api::Linked::default()
            }
        }
        _ => problem("", NOT_A_LINK),
    }
}

pub const NOT_A_LINK: &str = "That is not an address the wallet reads.";

/// Whether a link asks for a payment: then what it asks is fixed, and
/// where the user is afterwards is said.
pub fn asks_for_payment(what: &str) -> bool {
    matches!(
        what,
        api::link::INVOICE | api::link::DEPOSIT | api::link::WITHDRAW | api::link::PERMISSION
    )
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
    if linked.what == api::link::PERMISSION
        && linked.problem.is_empty()
        && !linked.user.is_empty()
        && !me.is_empty()
        && !api::same_account(&linked.user, &me)
    {
        let names = Names(std::cell::RefCell::new(std::mem::take(&mut linked.names)));
        let (app, asked, mine) = (
            names.at(&linked.draft.account),
            names.at(&linked.user),
            names.at(me),
        );
        linked.user_note = format!("{app} asked as {asked}, and this wallet is {mine}. A permission given here would be {mine}'s, which is not who {app} would take payments from.");
        linked.names = names.list();
    }
    linked
}

// ---------------------------------------------------------------------
// One token's balances in three groups (gofractally/psibase#2404): the
// user's own, what others hold for the user, what the user holds for
// others. A function of the rows as they were read: every view draws
// what it answers and computes none of it.

/// One address of a token the user is a party of, as it was read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupLine {
    /// (`name` is written here from the tag; what is given is ignored.)
    pub address: api::Address,
    /// As the token writes amounts.
    pub amount: String,
    pub terms: api::EscrowTerms,
    /// The token's issuer has frozen it.
    pub frozen: bool,
    /// The standing orders on it.
    pub trustee_proves: bool,
    pub beneficiary_proves: bool,
    /// For a payment that waits: what its sender wrote; empty otherwise.
    pub memo: String,
    /// For a payment that waits: it is in a transaction this plugin sent
    /// (`accept_all`) and has not left the picture yet. Nothing is
    /// offered on it meanwhile.
    pub settling: bool,
}

/// What a token's groups are said from.
pub struct GroupFacts<'a> {
    pub me: &'a str,
    pub token: &'a api::TokenInfo,
    /// Every row of the token the user is a party of, as far as read.
    pub lines: &'a [GroupLine],
    /// The user has accepted the token; and, where not, its issuer has
    /// rejected the account.
    pub accepted: bool,
    pub refused: bool,
    /// What the billing service said of the user's fuel, if a view was told.
    pub fuel: Option<&'a api::FuelSaid>,
    /// For a token whose balances its issuer keeps: what the issuer's
    /// contract answered for the user's balance (`Err`: it did not).
    /// `None`: the network's ledger keeps this token's balances.
    pub kept: Option<Result<String, String>>,
    /// The list of what the user is the beneficiary of, and of what it is
    /// the trustee of, goes on past what was read.
    pub more_mine: bool,
    pub more_held: bool,
}

pub const YOURS: &str = "YOURS";
pub const HELD_FOR_YOU: &str = "HELD FOR YOU";
pub const HELD_BY_YOU: &str = "HELD BY YOU FOR OTHERS";
pub const NOTHING_FOR_YOU: &str = "Nothing is held for you";
pub const NOTHING_BY_YOU: &str = "You hold nothing for others";
pub const AND_MORE: &str = "and more";
pub const MORE_THAN_READ: &str = "There are more than were read: the totals are of these rows.";
pub const NOT_ANSWERED: &str = "not answered";
pub const FROZEN_ROW: &str =
    "Frozen by the token's issuer: nothing goes in or out until it is unfrozen.";
/// A waiting payment that is being accepted: the plugin's pending state, in a row's own words.
pub const SETTLING_ROW: &str =
    "Being accepted: it is in your balance as soon as its transaction is in a block.";
pub const FROZEN_WAITING: &str = "Frozen by the token's issuer: it can be neither claimed nor sent back nor taken back until it is unfrozen.";
pub const CANCELLED_ROW: &str = "The token is cancelled: nothing of it moves again.";

/// The most characters of a memo a waiting payment's name begins with.
const NAME_OF_MEMO: usize = 18;

/// What a payment that waits is called: what its sender wrote (cut to a
/// few words), or "Payment"; then that it waits.
pub fn waiting_name(memo: &str) -> String {
    let memo = memo.trim();
    let what = if memo.is_empty() {
        "Payment".to_string()
    } else if memo.chars().count() > NAME_OF_MEMO {
        format!(
            "{}…",
            memo.chars()
                .take(NAME_OF_MEMO)
                .collect::<String>()
                .trim_end()
        )
    } else {
        memo.to_string()
    };
    format!("{what} · waiting")
}

/// What an escrow that is neither fuel nor a waiting payment nor a
/// sub-account of the user's own is called: "Holding", its tag's number
/// where it has a tag, and the type its trustee gave it. (The wallet
/// knows no app's types or tags: what an exchange calls its trading
/// balance in market 3 is "Holding 3 · type 16" here. The tag is the
/// app's number, never read as a name: `api::tag_name`.)
pub fn holding_name(address: &api::Address) -> String {
    let kind = if address.kind == 0 {
        String::new()
    } else {
        format!("type {}", address.kind)
    };
    let tagged = match address.tag {
        0 => "Holding".to_string(),
        tag => format!("Holding {tag}"),
    };
    if kind.is_empty() {
        tagged
    } else {
        format!("{tagged} · {kind}")
    }
}

fn row_key(address: &api::Address) -> String {
    format!(
        "{}/{}/{}/{}",
        address.trustee, address.beneficiary, address.kind, address.tag
    )
}

fn mark(text: impl Into<String>, tone: &str) -> api::Mark {
    api::Mark {
        text: text.into(),
        tone: tone.to_string(),
    }
}

/// "100.0000 waiting from @genesis: accept psi's terms to claim it": what
/// waits of a token the user has not accepted, and what claims it.
/// `senders`: who sent what waits; `total`: as the token writes it.
pub fn to_claim(
    total: &str,
    senders: &[&str],
    token_name: &str,
    refused: bool,
    names: &Names,
) -> String {
    let mut distinct: Vec<&str> = senders.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    let from = match distinct.as_slice() {
        [one] => format!(" from {}", names.at(one)),
        _ => String::new(),
    };
    if refused {
        format!("{} waiting{from}: the issuer has rejected this account for {token_name}, so it can only be sent back", grouped(total))
    } else {
        format!(
            "{} waiting{from}: accept {token_name}'s terms to claim it",
            grouped(total)
        )
    }
}

/// The three sums of a token's rows, in the token's smallest unit: the
/// user's own (the balance and the sub-accounts), what others hold for
/// the user, what the user holds for others. Fuel counts as the billing
/// service said it (credit and what waits), where it said.
struct Sums {
    yours: u64,
    for_you: u64,
    by_you: u64,
    /// What waits for the user, and who sent it.
    waits: u64,
    senders: Vec<String>,
}

fn is_fuel_row(address: &api::Address, me: &str) -> bool {
    api::same_account(&address.beneficiary, &me)
        && address.tag == 0
        && crate::logic::is_fuel(&address.trustee, address.kind)
}

/// What the fuel is in all, where the billing service said: its credit
/// and what waits (the escrow's own amount where its row was read, which
/// is newer than what the billing service said of it).
fn fuel_total(said: &api::FuelSaid, escrow: Option<&str>, precision: u8) -> (String, String) {
    let waiting = escrow.unwrap_or(&said.waiting).to_string();
    (
        sum([said.credit.as_str(), waiting.as_str()], precision),
        waiting,
    )
}

fn sums<'a>(
    me: &str,
    token: &api::TokenInfo,
    rows: impl Iterator<Item = (&'a api::Address, &'a str)>,
    fuel: Option<&api::FuelSaid>,
) -> Sums {
    let precision = token.precision;
    let units = |amount: &str| to_units(amount, precision).unwrap_or(0);
    let fuel = fuel.filter(|said| said.token == token.id);
    let mut s = Sums {
        yours: 0,
        for_you: 0,
        by_you: 0,
        waits: 0,
        senders: Vec::new(),
    };
    let mut fuel_seen = false;
    for (address, amount) in rows {
        let amount = if is_fuel_row(address, me) {
            fuel_seen = true;
            match fuel {
                Some(said) => units(&fuel_total(said, Some(amount), precision).0),
                None => units(amount),
            }
        } else {
            units(amount)
        };
        if api::same_account(&address.trustee, &me) && api::same_account(&address.beneficiary, &me)
        {
            s.yours = s.yours.saturating_add(amount);
        } else if api::same_account(&address.beneficiary, &me) {
            s.for_you = s.for_you.saturating_add(amount);
            if address.kind == tokens_core::kind::WAITING {
                s.waits = s.waits.saturating_add(amount);
                s.senders.push(address.trustee.clone());
            }
        } else if api::same_account(&address.trustee, &me) {
            s.by_you = s.by_you.saturating_add(amount);
        }
    }
    if let (false, Some(said)) = (fuel_seen, fuel) {
        s.for_you = s
            .for_you
            .saturating_add(units(&fuel_total(said, None, precision).0));
    }
    s
}

/// A token in the list of the user's tokens: its three figures. `rows`:
/// every row of the token the plugin holds that the user is a party of.
pub fn token_figures<'a>(
    me: &str,
    token: &api::TokenInfo,
    rows: impl Iterator<Item = (&'a api::Address, &'a str)>,
    accepted: bool,
    fuel: Option<&api::FuelSaid>,
) -> api::TokenFigures {
    let names = Names::default();
    let token_name = name_of(token);
    let s = sums(me, token, rows, fuel);
    let figure = |id: &str, label: &str, units: u64| api::Figure {
        id: id.to_string(),
        label: label.to_string(),
        figure: grouped(&from_units(units, token.precision)),
        zero: units == 0,
    };
    let senders: Vec<&str> = s.senders.iter().map(String::as_str).collect();
    let to_claim = if !accepted && s.waits > 0 && token.cancelled == 0 {
        to_claim(
            &from_units(s.waits, token.precision),
            &senders,
            &token_name,
            false,
            &names,
        )
    } else {
        String::new()
    };
    api::TokenFigures {
        route: format!("/token/{}", token.id),
        figures: vec![
            figure(api::group::YOURS, "Yours", s.yours),
            figure(api::group::HELD_FOR_YOU, "Held for you", s.for_you),
            figure(api::group::HELD_BY_YOU, "Held by you", s.by_you),
        ],
        waiting: s.waits > 0,
        to_claim,
        status: if token.cancelled != 0 {
            "cancelled, to be removed".to_string()
        } else {
            String::new()
        },
        token: token.clone(),
        token_name,
        names: names.list(),
    }
}

/// One token's balances in three groups.
pub fn groups(f: GroupFacts) -> api::Groups {
    let (me, token) = (f.me, f.token);
    let precision = token.precision;
    let token_name = name_of(token);
    let token_text = token.id.to_string();
    let zero = from_units(0, precision);
    let cancelled = token.cancelled != 0;
    let issuer = api::same_account(&token.issuer, &me) && !me.is_empty();
    let own = api::Address::own(me);
    let fuel = f.fuel.filter(|said| said.token == token.id);

    let of = |kind: &str| api::Draft {
        token: token.id,
        token_text: token_text.clone(),
        ..api::Draft::of(kind)
    };
    let action = |label: &str, primary: bool, form: bool, draft: api::Draft| api::RowAction {
        label: label.to_string(),
        primary,
        form,
        draft,
    };

    // The lines, each with its tag's name written where it has one: a
    // sub-account of the user's own (`api::tag_name`).
    let lines: Vec<GroupLine> = f
        .lines
        .iter()
        .map(|line| GroupLine {
            address: line.address.clone().named_for(me),
            ..line.clone()
        })
        .collect();
    let own_line = lines
        .iter()
        .find(|l| l.address.is_own() && api::same_account(&l.address.trustee, &me));
    // What the user can spend: the issuer's answer for a token whose
    // balances it keeps, else the own row's amount.
    let spend = match &f.kept {
        Some(Ok(amount)) => amount.clone(),
        Some(Err(_)) => zero.clone(),
        None => own_line.map_or_else(|| zero.clone(), |l| l.amount.clone()),
    };
    let spendable = !is_zero(&spend) && !cancelled && !own_line.is_some_and(|l| l.frozen);

    // What a row's standing orders and its issuer's rights add: a step away.
    let more_of = |line: &GroupLine, waiting: bool, own_balance: bool| -> Vec<api::RowAction> {
        let mut more = Vec::new();
        if cancelled {
            return more;
        }
        let at = &line.address;
        if !waiting && !own_balance {
            let placed = (api::same_account(&at.trustee, &me) && line.trustee_proves)
                || (api::same_account(&at.beneficiary, &me) && line.beneficiary_proves);
            let draft = api::Draft {
                from: at.clone(),
                option: if placed { "off" } else { "on" }.to_string(),
                ..of(api::draft::ORDER)
            };
            more.push(action(
                if placed {
                    "Withdraw my standing order"
                } else {
                    "Place a standing order"
                },
                false,
                false,
                draft,
            ));
        }
        if issuer {
            if !token.unfreezable || line.frozen {
                let draft = api::Draft {
                    from: at.clone(),
                    option: if line.frozen { "off" } else { "on" }.to_string(),
                    ..of(api::draft::FREEZE)
                };
                more.push(action(
                    if line.frozen { "Unfreeze" } else { "Freeze" },
                    false,
                    false,
                    draft,
                ));
            }
            if !token.unrecallable && !is_zero(&line.amount) && !own_balance {
                let draft = api::Draft {
                    from: at.clone(),
                    option: "keep".to_string(),
                    ..of(api::draft::TAKE)
                };
                more.push(action("Take as issuer", false, true, draft));
            }
        }
        more
    };

    // A row's terms and state as marks. `said`: the row's note already
    // says who alone may move it.
    let marks_of = |line: &GroupLine, names: &Names, said: bool| -> Vec<api::Mark> {
        let (at, t) = (&line.address, &line.terms);
        let mut marks = Vec::new();
        if line.frozen {
            marks.push(mark("Frozen", "frozen"));
        }
        let waiting = at.kind == tokens_core::kind::WAITING;
        if at.is_own() {
            marks.push(mark(
                if t.strangers_deposit {
                    "What others send lands"
                } else {
                    "What others send waits for you"
                },
                "plain",
            ));
        } else {
            let who = |account: &str| {
                if api::same_account(&account, &me) {
                    "you".to_string()
                } else {
                    names.at(account)
                }
            };
            let capital = |text: String| {
                let mut chars = text.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().collect::<String>() + chars.as_str()
                })
            };
            if t.trustee_withdraws && t.beneficiary_withdraws {
                if api::same_account(&at.trustee, &at.beneficiary) {
                    marks.push(mark("You may withdraw", "plain"));
                } else if api::same_account(&at.trustee, &me) {
                    marks.push(mark(
                        format!("You and {} may withdraw", who(&at.beneficiary)),
                        "plain",
                    ));
                } else {
                    marks.push(mark(
                        format!("You and {} may withdraw", who(&at.trustee)),
                        "plain",
                    ));
                }
            } else if t.trustee_withdraws || t.beneficiary_withdraws {
                let only = if t.trustee_withdraws {
                    &at.trustee
                } else {
                    &at.beneficiary
                };
                if api::same_account(&only, &me) || !said {
                    marks.push(mark(
                        capital(format!("only {} may withdraw", who(only))),
                        "plain",
                    ));
                }
            }
            if !waiting {
                if t.strangers_deposit {
                    marks.push(mark("Anyone may deposit", "plain"));
                }
                if t.kept_at_zero {
                    marks.push(mark("Kept when empty", "plain"));
                }
            }
            if t.all_or_nothing {
                marks.push(mark("All or nothing", "plain"));
            }
        }
        let mut order = |account: &str| {
            marks.push(mark(
                if api::same_account(&account, &me) {
                    "Your standing order".to_string()
                } else {
                    format!("{}'s standing order", names.at(account))
                },
                "order",
            ))
        };
        if line.trustee_proves {
            order(&at.trustee);
        }
        if line.beneficiary_proves && !api::same_account(&at.beneficiary, &at.trustee) {
            order(&at.beneficiary);
        }
        marks
    };

    let row_of = |line: &GroupLine| -> api::GroupRow {
        let names = Names::default();
        let at = &line.address;
        let waiting = at.kind == tokens_core::kind::WAITING;
        let mine = api::same_account(&at.trustee, &me) && api::same_account(&at.beneficiary, &me);
        let for_me = api::same_account(&at.beneficiary, &me) && !mine;
        let party = if mine {
            String::new()
        } else if for_me {
            at.trustee.clone()
        } else {
            at.beneficiary.clone()
        };
        let other = names.at(&party);
        let has = !is_zero(&line.amount);
        let mut row = api::GroupRow {
            address: at.clone(),
            key: row_key(at),
            party: party.clone(),
            amount: line.amount.clone(),
            figure: grouped(&line.amount),
            ..api::GroupRow::default()
        };
        let mut only_other = false;
        if waiting {
            row.what = api::row::WAITING.to_string();
            row.name = waiting_name(&line.memo);
            row.memo = line.memo.clone();
            let settle = |kind: &str, option: &str| api::Draft {
                account: party.clone(),
                tag: at.tag_text(me),
                amount: line.amount.clone(),
                option: option.to_string(),
                ..of(kind)
            };
            if cancelled {
                row.note = CANCELLED_ROW.to_string();
            } else if line.frozen {
                row.note = FROZEN_WAITING.to_string();
            } else if line.settling {
                row.note = SETTLING_ROW.to_string();
            } else if has && for_me {
                if f.accepted {
                    row.actions.push(action(
                        "Claim",
                        true,
                        true,
                        settle(api::draft::ACCEPT, api::claim::CLAIM),
                    ));
                } else if f.refused {
                    row.note = format!("The issuer has rejected this account for {token_name}: you cannot take this payment.");
                } else {
                    row.actions.push(action(
                        &format!("Accept {token_name}'s terms to claim"),
                        true,
                        true,
                        settle(api::draft::ACCEPT, api::claim::TERMS),
                    ));
                }
                row.actions.push(action(
                    "Send back",
                    false,
                    true,
                    settle(api::draft::DECLINE, api::claim::SEND_BACK),
                ));
            } else if has {
                row.actions.push(action(
                    "Take back",
                    true,
                    true,
                    settle(api::draft::CANCEL, api::between::TAKE_BACK),
                ));
            }
        } else if mine {
            // A sub-account of the user's own: the words and actions of
            // the list of accounts (`account_row`).
            let name = at.tag_text(me);
            let shown = account_row(AccountFacts {
                me,
                token,
                address: at.clone(),
                amount: &line.amount,
                state: "",
                waiting: "",
                held_for_others: "",
                name: &name,
                withdrawable: true,
                whole_only: line.terms.all_or_nothing,
                frozen: line.frozen,
            })
            .shown;
            row.what = api::row::SUB.to_string();
            row.name = shown.what;
            if cancelled {
                row.note = CANCELLED_ROW.to_string();
            } else if line.frozen {
                row.note = FROZEN_ROW.to_string();
            } else {
                row.actions = shown.actions;
            }
        } else if is_fuel_row(at, me) {
            let k = other.clone();
            row.what = api::row::FUEL.to_string();
            row.name = "Fuel".to_string();
            match fuel {
                Some(said) => {
                    let (total, waits) = fuel_total(said, Some(&line.amount), precision);
                    row.amount = total.clone();
                    row.figure = grouped(&total);
                    row.detail.push(if is_zero(&waits) {
                        format!("All of it is your credit with {k}, which your transactions are charged to.")
                    } else {
                        format!(
                            "{} is your credit with {k}, which your transactions are charged to; {} waits in its escrow to be taken into the credit.",
                            grouped(&said.credit),
                            grouped(&waits)
                        )
                    });
                }
                None => row.detail.push(format!(
                    "This is what waits in the escrow {k} holds for you. Your credit with {k}, which your transactions are charged to, is kept by {k} itself and is not in this figure."
                )),
            }
            row.detail.push(format!(
                "It pays for this account's transactions and is not part of the balance you spend. Fuel you add waits in the escrow until {k} takes it, all at once, into the credit."
            ));
            only_other = true;
            if cancelled {
                row.note = CANCELLED_ROW.to_string();
            } else if line.frozen {
                row.note = FROZEN_ROW.to_string();
            } else {
                row.note = format!("only {k} moves it");
                if spendable {
                    let draft = api::Draft {
                        from: own.clone(),
                        to: at.clone(),
                        option: api::between::FUEL.to_string(),
                        ..of(api::draft::BETWEEN)
                    };
                    row.actions.push(action("Add fuel", false, true, draft));
                }
            }
        } else {
            // Any other escrow: an app's holding for the user, or what
            // the user holds for somebody.
            row.what = api::row::HOLDING.to_string();
            row.name = holding_name(at);
            let may = if for_me {
                line.terms.beneficiary_withdraws
            } else {
                line.terms.trustee_withdraws
            };
            only_other = !may;
            if cancelled {
                row.note = CANCELLED_ROW.to_string();
            } else if line.frozen {
                row.note = FROZEN_ROW.to_string();
            } else if for_me {
                // What somebody holds for the user. All of it comes back
                // at once by its row's own button; adding to it and taking
                // a part are asked first. Under a keeper's own type and no
                // tag these are the keeper's deposit and withdrawal (the
                // drafts of `account_row`: their forms say the keeper's
                // terms as read, and what to check before depositing);
                // any other escrow is moved by the one transfer.
                let whole = line.terms.all_or_nothing;
                let keeper = at.kind >= api::link::FIRST_KEEPER_KIND;
                let custody = |kind: &str| api::Draft {
                    account: at.trustee.clone(),
                    type_text: at.kind.to_string(),
                    tag: at.tag_text(me),
                    ..of(kind)
                };
                let between = |option: &str, from: &api::Address, to: &api::Address| api::Draft {
                    from: from.clone(),
                    to: to.clone(),
                    option: option.to_string(),
                    ..of(api::draft::BETWEEN)
                };
                let out = |amount: &str| api::Draft {
                    second: line.amount.clone(),
                    amount: amount.to_string(),
                    ..between(api::between::WITHDRAW, at, &own)
                };
                if may && has {
                    let all = if keeper {
                        api::Draft {
                            amount: line.amount.clone(),
                            ..custody(api::draft::WITHDRAW)
                        }
                    } else {
                        out(&line.amount)
                    };
                    row.actions.push(action("Withdraw", true, false, all));
                }
                if !may {
                    row.note = format!("only {other} moves it");
                }
                if spendable {
                    let draft = if keeper && at.tag == 0 {
                        custody(api::draft::DEPOSIT)
                    } else {
                        between(api::between::DEPOSIT, &own, at)
                    };
                    row.actions.push(action("Deposit more", false, true, draft));
                }
                if may && has && !whole {
                    let draft = if keeper && at.tag == 0 {
                        custody(api::draft::WITHDRAW)
                    } else {
                        out("")
                    };
                    row.actions
                        .push(action("Withdraw part", false, true, draft));
                }
            } else {
                // What the user holds for somebody: taken back into the
                // user's balance where the trustee may (how much is asked;
                // what leaves only whole is not the user's to choose).
                if may && has {
                    let whole = line.terms.all_or_nothing;
                    let draft = api::Draft {
                        from: at.clone(),
                        to: own.clone(),
                        option: api::between::TAKE_BACK.to_string(),
                        second: line.amount.clone(),
                        amount: if whole {
                            line.amount.clone()
                        } else {
                            String::new()
                        },
                        fixed: whole.then(|| vec!["amount".to_string()]),
                        ..of(api::draft::BETWEEN)
                    };
                    row.actions.push(action(
                        if whole { "Take back all" } else { "Take back" },
                        true,
                        true,
                        draft,
                    ));
                }
                if !may {
                    row.note = format!("only {other} moves it");
                }
                if spendable {
                    let draft = api::Draft {
                        from: own.clone(),
                        to: at.clone(),
                        option: api::between::DEPOSIT.to_string(),
                        ..of(api::draft::BETWEEN)
                    };
                    row.actions.push(action("Deposit more", false, true, draft));
                }
            }
        }
        row.marks = marks_of(
            line,
            &names,
            only_other && !row.note.is_empty() && !line.frozen && !cancelled,
        );
        row.more = more_of(line, waiting, false);
        row.names = names.list();
        row
    };

    // The user's own balance: always there.
    let balance = {
        let names = Names::default();
        let mut row = api::GroupRow {
            address: own.clone(),
            key: row_key(&own),
            what: api::row::BALANCE.to_string(),
            name: "Balance".to_string(),
            amount: spend.clone(),
            figure: grouped(&spend),
            ..api::GroupRow::default()
        };
        if let Some(line) = own_line {
            row.marks = marks_of(line, &names, false);
            row.more = more_of(line, false, true);
            if line.frozen && !cancelled {
                row.note = FROZEN_ROW.to_string();
            }
        }
        match &f.kept {
            Some(answer) => {
                if answer.is_err() {
                    row.figure = NOT_ANSWERED.to_string();
                }
                row.note = format!(
                    "Balances kept by its issuer: this figure is what {}'s contract answers.",
                    names.at(&token.issuer)
                );
            }
            None => {}
        }
        row.names = names.list();
        row
    };

    let mut subs: Vec<api::GroupRow> = Vec::new();
    let mut for_you: Vec<api::GroupRow> = Vec::new();
    let mut by_you: Vec<api::GroupRow> = Vec::new();
    let mut fuel_seen = false;
    for line in &lines {
        let at = &line.address;
        if at.is_own() {
            continue;
        }
        if api::same_account(&at.trustee, &me) && api::same_account(&at.beneficiary, &me) {
            subs.push(row_of(line));
        } else if api::same_account(&at.beneficiary, &me) {
            fuel_seen |= is_fuel_row(at, me);
            for_you.push(row_of(line));
        } else if api::same_account(&at.trustee, &me) {
            by_you.push(row_of(line));
        }
    }
    // Fuel whose escrow holds nothing (it was taken whole into the
    // credit) has no row at the token service: it is the account's all
    // the same, as the billing service said.
    if let (false, Some(said), false) = (fuel_seen, fuel, me.is_empty()) {
        let escrow = GroupLine {
            address: api::Address::held(crate::logic::BILLING_SERVICE, me, crate::logic::FUEL_KIND),
            amount: said.waiting.clone(),
            terms: api::EscrowTerms {
                trustee_withdraws: true,
                ..Default::default()
            },
            ..GroupLine::default()
        };
        // (No row: nothing to mark, to freeze or to place an order on.)
        for_you.push(api::GroupRow {
            marks: Vec::new(),
            more: Vec::new(),
            ..row_of(&escrow)
        });
    }
    // Within a group: by the other account, then what waits first, then
    // by kind and tag.
    let order = |row: &api::GroupRow| {
        (
            row.party.clone(),
            row.what != api::row::WAITING,
            row.address.kind,
            row.address.tag,
        )
    };
    // (The user's own by kind and then as they are called: by name.)
    subs.sort_by_key(|row| (row.address.kind, row.address.tag_text(me)));
    for_you.sort_by_key(order);
    by_you.sort_by_key(order);

    let total = |rows: &[api::GroupRow]| sum(rows.iter().map(|row| row.amount.as_str()), precision);
    let note = |more: bool| {
        if more {
            AND_MORE.to_string()
        } else {
            String::new()
        }
    };
    let yours_total = sum(
        [spend.as_str()]
            .into_iter()
            .chain(subs.iter().map(|row| row.amount.as_str())),
        precision,
    );
    let yours = api::Group {
        id: api::group::YOURS.to_string(),
        heading: YOURS.to_string(),
        name_heading: "Name".to_string(),
        amount_heading: "Amount".to_string(),
        total: if matches!(f.kept, Some(Err(_))) {
            NOT_ANSWERED.to_string()
        } else {
            grouped(&yours_total)
        },
        total_note: note(f.more_mine),
        rows: if subs.is_empty() {
            Vec::new()
        } else {
            std::iter::once(balance.clone()).chain(subs).collect()
        },
        ..api::Group::default()
    };
    let group = |id: &str,
                 heading: &str,
                 role: &str,
                 party: &str,
                 nothing: &str,
                 more: bool,
                 rows: Vec<api::GroupRow>| api::Group {
        id: id.to_string(),
        heading: heading.to_string(),
        role: role.to_string(),
        party_heading: party.to_string(),
        name_heading: "Name".to_string(),
        amount_heading: "Amount".to_string(),
        total: grouped(&total(&rows)),
        total_note: note(more),
        empty: match (rows.is_empty(), more) {
            (false, _) => String::new(),
            (true, false) => nothing.to_string(),
            (true, true) => format!("{nothing} among what was read"),
        },
        rows,
    };

    let names = Names::default();
    let waits: Vec<&api::GroupRow> = for_you
        .iter()
        .filter(|row| row.what == api::row::WAITING)
        .collect();
    let to_claim = if !f.accepted && !waits.is_empty() && !cancelled {
        let senders: Vec<&str> = waits.iter().map(|row| row.party.as_str()).collect();
        to_claim(
            &sum(waits.iter().map(|row| row.amount.as_str()), precision),
            &senders,
            &token_name,
            f.refused,
            &names,
        )
    } else {
        String::new()
    };
    let mut notes = Vec::new();
    if cancelled {
        notes.push(format!(
            "{token_name} is cancelled, to be removed: its issuer, {}, cancelled it. Nothing of it can be sent, accepted or claimed again, and what anyone held of it is gone.",
            names.at(&token.issuer)
        ));
    } else if token.may_proxy != 0 {
        notes.push(format!("Note: {}.", api::RUN_BY_ISSUER));
    }
    api::Groups {
        title: token_name.clone(),
        token: token.clone(),
        token_name,
        accepted: f.accepted,
        refused: f.refused,
        balance,
        yours,
        held_for_you: group(
            api::group::HELD_FOR_YOU,
            HELD_FOR_YOU,
            "(yours, kept by someone else)",
            "Kept by",
            NOTHING_FOR_YOU,
            f.more_mine,
            for_you,
        ),
        held_by_you: group(
            api::group::HELD_BY_YOU,
            HELD_BY_YOU,
            "(theirs, kept by you)",
            "Belongs to",
            NOTHING_BY_YOU,
            f.more_held,
            by_you,
        ),
        to_claim,
        notes,
        more: if f.more_mine || f.more_held {
            MORE_THAN_READ.to_string()
        } else {
            String::new()
        },
        block: 0,
        names: names.list(),
    }
}
