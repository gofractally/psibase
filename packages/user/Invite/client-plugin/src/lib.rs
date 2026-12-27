//! The invite service's client plugin: `invite`'s `/client/client-plugin.wasm`.
//!
//! What it reads it asks of the node when it is wanted (the invite
//! service's queries). What it adds to a transaction are actions of the
//! invite service only; the PAYMENT into the account's deposit is asked of
//! the wallet's plugin (`request_payment`), which decides whether the
//! person must be asked, asks in its own view, and adds its own transfer.
//! It keeps two things, both on this device and nowhere else: the secret of
//! each link made here, so that the link can be shown again; and what the
//! inviter noted about an invite (`Label`: who it is for, and whether the
//! Contacts app said the account it made is a contact now).
//!
//! THE CONTACT is added by the Contacts app, in its own view: this plugin
//! suggests the account (`suggest`), and is told whether it was added.

pub use invite_client_api as api;

use api::{ApiHandler, Done, Invite, LinkCard, Quote};
use psibase::services::invite::{InvPayload, Wrapper as Service, KIND_DEPOSIT};
use psibase::services::token_types::Quantity;
use psibase::ServiceWrapper;
use psibase_client_plugin::{envelope, host, kind, table, Error, Remote, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde::Deserialize;

struct Plugin;

/// The secret of a link made on this device. Kept by the host for this
/// device and this user; no other app's plugin can read it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Link {
    pub id: u32,
    pub secret: String,
}
table!(Link, persistent, u32, |row| row.id);

/// What the inviter noted about an invite, ON THIS DEVICE: kept by the host
/// for this device, this network and this account, as `Link` is. It is in
/// no transaction and no query: the chain, the link, the link's card and
/// the accept page never have it, and another account on this device has a
/// table of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Label {
    pub id: u32,
    /// Who the invite is for, in the inviter's words; empty: not said.
    pub whom: String,
    /// The account Contacts said is one of the inviter's contacts now
    /// (the one this invite made, when they added it from here); empty:
    /// not known.
    pub contact: String,
}
table!(Label, persistent, u32, |row| row.id);

/// The wallet's plugin's method this one calls, declared here so that
/// this crate does not link the wallet's.
mod others {
    use psibase_client_plugin::interface;
    interface! {
        pub trait Wallet = "tokens" {
            fn request_payment(tx: u64, token: u32, amount: String, from: tokens_client_api::Address, to: tokens_client_api::Address, memo: String, standing: Option<tokens_client_api::Limits>, back: String) -> bool;
        }
    }
    interface! {
        /// The Contacts app's plugin: the one thing another app may ask
        /// that adds to the list, and the person does the adding there.
        pub trait Contacts = "contacts" {
            fn suggest(account: String, nickname: String, back: String) -> bool;
        }
    }
}
const WALLET: &str = "tokens";
const CONTACTS: &str = "contacts";

/// Writes down who an invite is for, or (nothing said, and no contact
/// known) keeps no row at all.
async fn keep_label(id: u32, whom: &str) -> Result<()> {
    let whom = words::whom(whom).map_err(Error::new)?;
    let labels = Table::<Label>::new();
    let contact = labels
        .get(&id)
        .await?
        .map(|row| row.contact)
        .unwrap_or_default();
    if whom.is_empty() && contact.is_empty() {
        return labels.erase(&id).await.map(|_| ());
    }
    labels.put(&Label { id, whom, contact }).await.map(|_| ())
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
    errors: Option<serde_json::Value>,
}

/// A query of the invite service. An answer that carries an error is a failure, in the service's own words.
async fn ask<T: for<'a> Deserialize<'a>>(query: String) -> Result<T> {
    let text = host::query(query).await?;
    let answer: Answer<T> = serde_json::from_str(&text)
        .map_err(|e| Error::new(format!("the invite service's answer: {e}")))?;
    if let Some(first) = answer
        .errors
        .as_ref()
        .and_then(|errors| errors.as_array()?.first().cloned())
    {
        return Err(Error::new(
            first
                .get("message")
                .and_then(|m| m.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| first.to_string()),
        ));
    }
    answer
        .data
        .ok_or_else(|| Error::new("the invite service answered nothing"))
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(
            kind::NOT_SIGNED_IN,
            "Sign in to invite somebody.",
        ));
    }
    // (Only an account's name reaches a query's text.)
    psibase::AccountNumber::from_exact(&user).map_err(|_| Error::new("not an account"))?;
    Ok(user)
}

/// This app's own view, and nobody else.
fn own_view() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new("this is for the invite app's own view"))
}

/// The words every view shows, and the arithmetic of amounts: worked out here, once.
pub mod words {
    /// Units as a decimal without the places that say nothing: "12.5", "3".
    pub fn decimal(units: u64, precision: u8) -> String {
        let digits = format!("{units:0>width$}", width = precision as usize + 1);
        let (whole, part) = digits.split_at(digits.len() - precision as usize);
        let part = part.trim_end_matches('0');
        if part.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{part}")
        }
    }

    /// A decimal a person typed, in the token's smallest unit; why not, otherwise.
    pub fn units(text: &str, precision: u8, what: &str) -> Result<u64, String> {
        let text = text.trim();
        let (whole, part) = text.split_once('.').unwrap_or((text, ""));
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if (whole.is_empty() && part.is_empty()) || !digits(whole) || !digits(part) {
            return Err(format!(
                "{what} is an amount: digits, with a point if needed."
            ));
        }
        if part.len() > precision as usize {
            return Err(format!("{what} has at most {precision} decimal places."));
        }
        let all = format!("{whole}{part:0<width$}", width = precision as usize);
        all.parse::<u64>()
            .map_err(|_| format!("{what} is too large."))
    }

    /// An invite's favor as a person reads it: `units` smallest steps (the
    /// query's `favorUnits`, digits) of the unit of Favor's whose letters
    /// are `letters` (the query's `favorSymbol`). WRITTEN BY FAVOR'S ONE
    /// RULE, [`favor_core::written`], and by nothing of this app's own:
    /// 2000000 of `PSI` is `200.00`, 12345 is `1.2345`, nothing is `0.00`.
    /// So it reads here as it does in Favor.
    ///
    /// No unit is named here. Which unit an invite's favor is in is said
    /// in one place, the invite service's query (its `FAVOR_UNIT`), which
    /// gives that unit's letters; the row is found by them in favor-core's
    /// table, where no letters are two units'. Why not, otherwise: the
    /// letters are no unit's, or the steps are no number.
    pub fn favor(units: &str, letters: &str) -> Result<String, String> {
        let row = favor_core::UNITS
            .iter()
            .find(|row| row.letters == letters)
            .ok_or("the invite service's answer: a favor in a unit that is none of Favor's")?;
        let steps = units
            .parse::<u64>()
            .map_err(|_| "the invite service's answer: a favor that is not a number")?;
        Ok(favor_core::written(row, steps))
    }

    /// A label as it is kept: one line, without spaces around it; why not, otherwise.
    pub fn whom(text: &str) -> Result<String, String> {
        let text = text.trim();
        if text.chars().any(char::is_control) {
            return Err("A label is one line.".to_string());
        }
        if text.chars().count() > super::api::MAX_WHOM {
            return Err(format!(
                "A label is at most {} characters.",
                super::api::MAX_WHOM
            ));
        }
        Ok(text.to_string())
    }

    pub const NOT_ADDED: &str = "Nothing was added to your contacts.";
    pub const NOBODY_YET: &str = "This invite has not made an account yet.";
    pub const DECLINED: &str = "You declined the payment in your wallet. No invite was made.";
    pub const READY: &str = "Invite ready.";
    pub const CANCELLED: &str = "Invite cancelled. Its fuel and gift are back in your invite deposit: the next invite uses them first, and your wallet lists them under what is held for you.";
    pub const RECLAIMED: &str = "The fuel and the gift are back in your invite deposit: the next invite uses them first, and your wallet lists them under what is held for you.";
    pub const NOTHING: &str = "An invite gives fuel, a gift, or both: both are zero.";
    pub const NO_BILLING: &str =
        "This network has no token for fuel yet, so there is nothing an invite could give.";
}

/// A refusal of the chain's, as a person reads it.
fn plain(error: Error) -> Error {
    let text = error.text();
    for (has, says) in [
        (
            "Invite ID already taken",
            "That invite exists already. Try again.",
        ),
        (
            "deposit with the invite service holds less",
            "Your invite deposit does not cover this invite. Look at the amounts again.",
        ),
        (
            "below the required minimum",
            "The network asks for more fuel than that for a new account. Raise the fuel.",
        ),
        ("Invite does not exist", "There is no such invite any more."),
        (
            "has not expired",
            "This invite has not run out yet. Cancel it to take it back now.",
        ),
        (
            "favor service is not installed",
            "This network does not keep favors yet, so it cannot make gift invites.",
        ),
    ] {
        if text.contains(has) {
            return Error::of(error.kind(), says);
        }
    }
    error
}

fn done(text: &str, applied: host::Applied) -> Done {
    Done {
        text: text.to_string(),
        block: applied.block.as_ref().map_or(0, |b| b.number),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct QuoteRow {
    billing: bool,
    token: u32,
    precision: u8,
    label: String,
    cost: String,
    cost_units: String,
    deposit: String,
    deposit_units: String,
}

async fn quote_of(user: &str) -> Result<QuoteRow> {
    #[derive(Deserialize)]
    struct Data {
        quote: QuoteRow,
    }
    Ok(ask::<Data>(format!("query {{ quote(inviter: \"{user}\") {{ billing token precision label cost costUnits deposit depositUnits }} }}")).await?.quote)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
        .collect()
}

/// Letters of base64url and nothing else: what a link's secret and a sealed key are.
fn url_text(text: &str, most: usize) -> bool {
    !text.is_empty()
        && text.len() <= most
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl ApiHandler for Plugin {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn quote(&self) -> Result<Quote> {
        own_view()?;
        let row = quote_of(&signed_in()?).await?;
        Ok(Quote {
            available: row.billing,
            label: row.label,
            precision: row.precision,
            cost: plain_decimal(&row.cost),
            cost_units: row.cost_units,
            deposit: plain_decimal(&row.deposit),
            deposit_units: row.deposit_units,
        })
    }

    async fn link_card(&self, id: u32) -> Result<LinkCard> {
        own_view()?;
        #[derive(Deserialize)]
        struct Row {
            title: String,
            description: String,
            picture: String,
            width: u32,
            height: u32,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            link_card: Row,
        }
        let row = ask::<Data>(format!(
            "query {{ linkCard(id: {id}) {{ title description picture width height }} }}"
        ))
        .await?
        .link_card;
        Ok(LinkCard {
            title: row.title,
            description: row.description,
            picture: row.picture,
            width: row.width,
            height: row.height,
        })
    }

    async fn invites(&self) -> Result<Vec<Invite>> {
        own_view()?;
        let user = signed_in()?;
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Row {
            id: u32,
            address: String,
            fuel: String,
            gift: String,
            label: String,
            /// The favor: the whole number of its unit's smallest steps,
            /// and the unit's letters. (The query's decimal of it, `favor`,
            /// is not asked for: `words::favor` writes what a person reads.)
            favor_units: String,
            favor_symbol: String,
            state: String,
            account: String,
            expires: u32,
            reclaimable: bool,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            gift_invites: Vec<Row>,
        }
        let rows = ask::<Data>(format!(
            "query {{ giftInvites(inviter: \"{user}\") {{ id address fuel gift label favorUnits favorSymbol state account expires reclaimable }} }}"
        ))
        .await?
        .gift_invites;
        let links = Table::<Link>::new();
        let labels = Table::<Label>::new();
        // A LABEL GOES WITH ITS INVITE: one whose invite is gone from the
        // chain's answer is not kept. (The answer holds at most 100
        // invites; a full one may leave some out, and then nothing is
        // inferred from what is missing.)
        if rows.len() < 100 {
            let kept = labels
                .range(psibase_client_plugin::Page::first(
                    psibase_client_plugin::page::MAX_PAGE,
                ))
                .await?;
            for label in kept
                .nodes()
                .filter(|label| !rows.iter().any(|row| row.id == label.id))
            {
                labels.erase(&label.id).await?;
            }
        }
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let open = row.state == "open";
            let secret = match links.get(&row.id).await? {
                Some(link) if open => link.secret,
                Some(_) => {
                    // A link that opens nothing any more is not kept.
                    links.erase(&row.id).await?;
                    String::new()
                }
                None => String::new(),
            };
            let label = match labels.get(&row.id).await? {
                // (An invite its maker cancelled is removed: so is what was noted about it.)
                Some(_) if row.state == "cancelled" => {
                    labels.erase(&row.id).await?;
                    Label::default()
                }
                Some(label) => label,
                None => Label::default(),
            };
            out.push(Invite {
                id: row.id,
                address: row.address,
                fuel: plain_decimal(&row.fuel),
                gift: plain_decimal(&row.gift),
                label: row.label,
                favor: words::favor(&row.favor_units, &row.favor_symbol).map_err(Error::new)?,
                favor_symbol: row.favor_symbol,
                state: row.state,
                expires: row.expires,
                reclaimable: row.reclaimable,
                secret,
                in_contacts: !row.account.is_empty() && label.contact == row.account,
                whom: label.whom,
                account: row.account,
            });
        }
        // The newest first: what somebody just made is what they look for.
        out.sort_by(|a, b| b.expires.cmp(&a.expires).then(b.id.cmp(&a.id)));
        Ok(out)
    }

    async fn create(
        &self,
        id: u32,
        fingerprint: String,
        sealed: String,
        secret: String,
        fuel: String,
        gift: String,
        back: String,
        whom: String,
    ) -> Result<Done> {
        own_view()?;
        let user = signed_in()?;
        // (Said before anything is paid: a label that cannot be kept stops nothing half way.)
        words::whom(&whom).map_err(Error::new)?;
        let fingerprint = unhex(&fingerprint)
            .filter(|bytes| bytes.len() == 32)
            .ok_or_else(|| Error::new("a key's fingerprint is 64 hex digits"))?;
        if id == 0 || !url_text(&sealed, 1024) || !url_text(&secret, 64) {
            return Err(Error::new("not an invite's key"));
        }
        let quote = quote_of(&user).await?;
        if !quote.billing {
            return Err(Error::new(words::NO_BILLING));
        }
        let fuel = words::units(&fuel, quote.precision, "The fuel").map_err(Error::new)?;
        let gift = words::units(&gift, quote.precision, "The gift").map_err(Error::new)?;
        if fuel == 0 && gift == 0 {
            return Err(Error::new(words::NOTHING));
        }
        let number = |text: &str| {
            text.parse::<u64>()
                .map_err(|_| Error::new("the invite service's answer: not a number"))
        };
        let (cost, deposit) = (number(&quote.cost_units)?, number(&quote.deposit_units)?);
        let takes = fuel
            .checked_add(gift)
            .and_then(|sum| sum.checked_add(cost))
            .ok_or_else(|| Error::new("The amounts are too large."))?;

        let tx = host::open_transaction().await?;
        // The deposit's place exists before anything is paid into it.
        let open = Service::pack().openDeposits();
        tx.add(open.method.to_string(), open.rawData.to_vec())
            .await?;
        if takes > deposit {
            // THE PAYMENT IS THE WALLET'S: asked for, never built here. From the
            // account's own balance into its deposit with this service.
            let into = tokens_client_api::Address {
                trustee: api::SERVICE.to_string(),
                beneficiary: user.clone(),
                kind: KIND_DEPOSIT.value(),
                ..Default::default()
            };
            let asked = others::wallet::Proxy(Remote::new(WALLET).timeout(0))
                .request_payment(
                    tx.handle(),
                    quote.token,
                    words::decimal(takes - deposit, quote.precision),
                    tokens_client_api::Address::default(),
                    into,
                    "invite".to_string(),
                    None,
                    back,
                )
                .await;
            match asked {
                Ok(true) => {}
                Ok(false) => {
                    tx.drop().await?;
                    return Err(Error::of(kind::DECLINED, words::DECLINED));
                }
                Err(error) => {
                    tx.drop().await?;
                    return Err(error);
                }
            }
        }
        let payload = psio::to_pssz(&InvPayload {
            fingerprint,
            secret: sealed,
        });
        // (`reserve`: the cost quoted above, which is what was paid for.
        // Compile-only adjustment for gofractally/psibase#2673: the
        // plugin's owner replaces this.)
        let action = Service::pack().giftInvite(
            id,
            payload,
            Quantity::new(fuel),
            Quantity::new(gift),
            Quantity::new(cost),
        );
        tx.add(action.method.to_string(), action.rawData.to_vec())
            .await?;
        let applied = tx.submit().await.map_err(plain)?;
        Table::<Link>::new().put(&Link { id, secret }).await?;
        // WHO IT IS FOR stays here: it was in nothing that was sent.
        keep_label(id, &whom).await?;
        Ok(done(words::READY, applied))
    }

    async fn cancel(&self, id: u32) -> Result<Done> {
        own_view()?;
        signed_in()?;
        let action = Service::pack().delInvite(id);
        let mut tx = host::transaction();
        tx.add(action.method.to_string(), action.rawData.to_vec());
        let applied = tx.submit().await.map_err(plain)?;
        Table::<Link>::new().erase(&id).await?;
        // (Removing an invite removes its label.)
        Table::<Label>::new().erase(&id).await?;
        Ok(done(words::CANCELLED, applied))
    }

    async fn label(&self, id: u32, whom: String) -> Result<()> {
        own_view()?;
        signed_in()?;
        keep_label(id, &whom).await
    }

    async fn add_contact(&self, id: u32, back: String) -> Result<bool> {
        own_view()?;
        let user = signed_in()?;
        // WHO is read from the chain, never taken from the view: the
        // account this account's own invite made.
        let account = Plugin::made_by(&user, id).await?;
        let labels = Table::<Label>::new();
        let whom = labels
            .get(&id)
            .await?
            .map(|row| row.whom)
            .unwrap_or_default();
        // THE ADDING IS CONTACTS': asked for, never done here. The person
        // sees the account and the nickname offered in Contacts' own view
        // and adds it there, or does not.
        let added = others::contacts::Proxy(Remote::new(CONTACTS).timeout(0))
            .suggest(account.clone(), whom.clone(), back)
            .await;
        match added {
            Ok(true) => {
                // (Read again: the label may have been changed while the person decided.)
                let whom = labels.get(&id).await?.map(|row| row.whom).unwrap_or(whom);
                labels
                    .put(&Label {
                        id,
                        whom,
                        contact: account,
                    })
                    .await?;
                Ok(true)
            }
            Ok(false) => Err(Error::of(kind::DECLINED, words::NOT_ADDED)),
            Err(error) if error.kind() == kind::DECLINED => {
                Err(Error::of(kind::DECLINED, words::NOT_ADDED))
            }
            Err(error) => Err(error),
        }
    }

    async fn made_me(&self, id: u32) -> Result<bool> {
        // (Not `own_view`: other apps' welcome pages ask through their plugins.)
        // WHO IS ASKED ABOUT is who is signed in, and nobody a caller names:
        // the invite service answers `made` to the session of the account
        // named (the host's query carries the signed-in account's), so
        // this is the one question it answers a new account.
        let user = host::user();
        if user.is_empty() || psibase::AccountNumber::from_exact(&user).is_err() {
            return Ok(false);
        }
        #[derive(Deserialize)]
        struct Data {
            made: bool,
        }
        Ok(
            ask::<Data>(format!("query {{ made(id: {id}, account: \"{user}\") }}"))
                .await?
                .made,
        )
    }

    async fn reclaim(&self, id: u32) -> Result<Done> {
        own_view()?;
        signed_in()?;
        let action = Service::pack().reclaim(id);
        let mut tx = host::transaction();
        tx.add(action.method.to_string(), action.rawData.to_vec());
        let applied = tx.submit().await.map_err(plain)?;
        Table::<Link>::new().erase(&id).await?;
        Ok(done(words::RECLAIMED, applied))
    }
}

impl Plugin {
    /// The account the signed-in account's invite `id` made; why not, otherwise.
    async fn made_by(user: &str, id: u32) -> Result<String> {
        #[derive(Deserialize)]
        struct Row {
            id: u32,
            state: String,
            account: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Data {
            gift_invites: Vec<Row>,
        }
        let rows = ask::<Data>(format!(
            "query {{ giftInvites(inviter: \"{user}\") {{ id state account }} }}"
        ))
        .await?
        .gift_invites;
        match rows.into_iter().find(|row| row.id == id) {
            Some(row) if row.state == "used" && !row.account.is_empty() => Ok(row.account),
            Some(_) => Err(Error::new(words::NOBODY_YET)),
            None => Err(Error::new("There is no such invite any more.")),
        }
    }
}

/// A decimal of the service's ("100.0000") as a person reads it ("100"):
/// an amount of the TOKEN (the fuel, the gift, the cost, the deposit). A
/// favor is not written by this: `words::favor`.
fn plain_decimal(decimal: &str) -> String {
    match decimal.split_once('.') {
        Some((whole, part)) => {
            let part = part.trim_end_matches('0');
            if part.is_empty() {
                whole.to_string()
            } else {
                format!("{whole}.{part}")
            }
        }
        None => decimal.to_string(),
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [Link, Label],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Plugin, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::words::{decimal, units, whom};
    use super::{plain_decimal, unhex, url_text};

    #[test]
    fn amounts_go_both_ways() {
        assert_eq!(units("100", 4, "The fuel"), Ok(1_000_000));
        assert_eq!(units(" 0.5 ", 4, "The fuel"), Ok(5_000));
        assert_eq!(units("12.0340", 4, "The fuel"), Ok(120_340));
        assert_eq!(units(".5", 4, "The fuel"), Ok(5_000));
        assert_eq!(units("0", 4, "The fuel"), Ok(0));
        assert!(units("", 4, "The fuel")
            .unwrap_err()
            .starts_with("The fuel is an amount"));
        assert!(units("1,5", 4, "The gift").is_err());
        assert!(units("-1", 4, "The gift").is_err());
        assert!(units("1.00001", 4, "The gift")
            .unwrap_err()
            .contains("at most 4"));
        assert!(units("99999999999999999999", 4, "The gift")
            .unwrap_err()
            .contains("too large"));
        assert_eq!(decimal(1_000_000, 4), "100");
        assert_eq!(decimal(10_224, 4), "1.0224");
        assert_eq!(decimal(5, 0), "5");
        assert_eq!(plain_decimal("100.0000"), "100");
        assert_eq!(plain_decimal("1.0224"), "1.0224");
    }

    #[test]
    fn a_label_is_one_short_line() {
        assert_eq!(whom("  Mom "), Ok("Mom".to_string()));
        assert_eq!(whom(""), Ok(String::new()));
        assert_eq!(whom("Sam from work"), Ok("Sam from work".to_string()));
        assert_eq!(whom(&"é".repeat(40)).map(|w| w.chars().count()), Ok(40));
        assert!(whom(&"a".repeat(41)).unwrap_err().contains("at most 40"));
        assert!(whom("two\nlines").unwrap_err().contains("one line"));
    }

    #[test]
    fn only_a_keys_text_is_taken() {
        assert_eq!(unhex("00ff10"), Some(vec![0, 255, 16]));
        assert_eq!(unhex("0"), None);
        assert_eq!(unhex("zz"), None);
        assert!(url_text("abc-DEF_123", 64));
        assert!(
            !url_text("", 64)
                && !url_text("a b", 64)
                && !url_text("a\"", 64)
                && !url_text(&"a".repeat(65), 64)
        );
    }
}
