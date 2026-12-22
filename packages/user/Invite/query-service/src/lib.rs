//! The invite service's queries, and an invite's own address.
//!
//! - One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//!   `POST /pql`, `GET /pql-schema`). No query text is parsed here.
//! - `GET /i/<id>`: the document a link to an invite opens (`page.rs`), and
//!   `GET /i/<id>.png`: the picture a preview of the link shows, drawn here
//!   from the invite's record when it is asked for (`card.rs`, `png.rs`).
//!
//! The invite service and its first query service (`invite+1`) are C++,
//! which has no pql: `invite+1` hands these paths of `invite`'s host to this
//! service and answers everything else itself.
//!
//! What is answered is public: an invite's terms hold no secret (the secret
//! is in the link's fragment, which no server is sent; the key it unlocks is
//! stored encrypted under it). WHICH ACCOUNT AN INVITE MADE IS NOT
//! (gofractally/psibase#2532): `consumed`, `giftInvites` and the `account`
//! of an invite's record are the inviter's own session's, and `made` is
//! answered to the inviter's and to the session of the account it names.

pub mod card;
pub mod page;
pub mod png;

/// A whole number of a token's smallest unit as a decimal string with
/// `precision` places.
pub fn decimal(value: u64, precision: u8) -> String {
    let scale = 10u64.pow(precision as u32);
    if precision == 0 {
        return value.to_string();
    }
    format!(
        "{}.{:0width$}",
        value / scale,
        value % scale,
        width = precision as usize
    )
}

/// The unit a gift invite's favor is recorded in: the `favor` service's
/// `PSI` (its `INVITE_UNIT`). A record's `favor` is a whole number of this
/// unit's smallest steps: what the invite service passes, and what `favor`
/// records as it is given.
pub const FAVOR_UNIT: favor_core::Unit = favor_core::PSI;

/// An amount of one of Favor's units, as an invite's row says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavorSaid {
    /// A decimal with ALL the unit's places (`200.0000` for 200 `PSI`).
    /// It is not what a person reads: that is written from `units` by
    /// Favor's one rule, `favor_core::written` (`200.00`), as the client
    /// plugin does, and by no rule of this app's own.
    pub decimal: String,
    /// The whole number of the unit's smallest steps, as digits.
    pub units: String,
    /// The unit's letters.
    pub letters: &'static str,
}

/// `steps` smallest steps of `unit`. The places and the letters are the
/// unit's row of favor-core's table, the one place they are written:
/// neither is written here.
pub fn favor_said(unit: favor_core::Unit, steps: u64) -> FavorSaid {
    let row = favor_core::row(unit).expect("not one of Favor's built-in units");
    FavorSaid {
        decimal: decimal(steps, row.places),
        units: steps.to_string(),
        letters: row.letters,
    }
}

/// `steps` smallest steps of `unit` AS A PERSON READS THEM, with the unit's
/// letters: `200.00 PSI`. What an invite's own page says of its favor.
/// Written by Favor's one rule, `favor_core::written`, so that it reads
/// here as it does in Favor and in the invite app's list; no rule of this
/// app's own is put to it ([`plain`] is for an amount of the token).
pub fn favor_read(unit: favor_core::Unit, steps: u64) -> String {
    let row = favor_core::row(unit).expect("not one of Favor's built-in units");
    format!("{} {}", favor_core::written(row, steps), row.letters)
}

/// What a gift invite's state is called, at `now` (seconds).
pub fn state_name(state: u8, expires: i64, now: i64) -> &'static str {
    use psibase::services::invite::{GIFT_CANCELLED, GIFT_EXPIRED, GIFT_OPEN, GIFT_USED};
    match state {
        GIFT_OPEN if now >= expires => "expired",
        GIFT_OPEN => "open",
        GIFT_USED => "used",
        GIFT_CANCELLED => "cancelled",
        GIFT_EXPIRED => "expired",
        _ => "unknown",
    }
}

/// An amount OF THE TOKEN as a person reads it: a decimal without the
/// zeros that say nothing (`100.0000` is `100`, `0.5000` is `0.5`). A favor
/// is not written by this: [`favor_read`].
pub fn plain(decimal: &str) -> String {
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

const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

/// An invite's id as its address has it: base 36, lower case, no leading zero.
pub fn id_text(mut id: u32) -> String {
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[(id % 36) as usize]);
        id /= 36;
        if id == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

/// The id an address names, if it is written the one way an id is.
pub fn id_of(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 7 || (text.len() > 1 && text.starts_with('0')) {
        return None;
    }
    let mut id: u64 = 0;
    for byte in text.bytes() {
        id = id * 36 + DIGITS.iter().position(|digit| *digit == byte)? as u64;
    }
    u32::try_from(id).ok()
}

/// What a request under `/i/` asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    /// The document of the invite written this way (which may be no id at all).
    Page(String),
    /// The picture of the invite with this id; the version the address names, if any.
    Picture(u32, Option<String>),
}

/// `/i/<id>` and `/i/<id>.png[?v=<version>]`; anything else under `/i/` is nothing.
pub fn asked(target: &str) -> Option<Asked> {
    let (path, query) = target
        .split_once('?')
        .map_or((target, ""), |(path, query)| (path, query));
    let rest = path.strip_prefix("/i/")?;
    if let Some(id) = rest.strip_suffix(".png") {
        let version = query
            .split('&')
            .find_map(|pair| pair.strip_prefix("v="))
            .map(str::to_string);
        return Some(Asked::Picture(id_of(id)?, version));
    }
    // An address nobody could have been given is still answered, with a page that says so.
    if rest.is_empty() || rest.len() > 32 || !rest.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(Asked::Page(rest.to_string()))
}

/// Why `text` cannot be the name of a new account whoever has which
/// accounts; nothing if it can. The rules of the accounts service
/// (`packages/system/Accounts/src/Accounts.cpp`) and of the network's
/// sign-up (`packages/local/XSignup/src/XSignup.cpp`, `nameShapeProblem`),
/// in the words a person choosing a name needs.
pub fn name_shape_problem(text: &str) -> Option<String> {
    const SHORTEST: usize = 8;
    if text.is_empty() {
        return Some(
            "8 to 24 lowercase letters, digits or hyphens, starting with a letter.".into(),
        );
    }
    if !text.starts_with(|c: char| c.is_ascii_lowercase()) {
        return Some("A name starts with a letter.".into());
    }
    if !text
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Some("Use lowercase letters, digits and hyphens.".into());
    }
    if text.len() < SHORTEST {
        return Some(format!(
            "A name is 8 to 24 characters: {} more needed.",
            SHORTEST - text.len()
        ));
    }
    if text.ends_with('-') {
        return Some("A name cannot end with a hyphen.".into());
    }
    if text.starts_with("x-") {
        return Some("Names that start with x- are kept for the network's own services.".into());
    }
    if text.len() > psibase::MAX_ACCOUNT_NAME_LENGTH as usize {
        return Some("A name can have at most 24 characters.".into());
    }
    if !psibase::is_account_name(text) {
        return Some("Use a single hyphen between letters or digits.".into());
    }
    None
}

/// Whether the request already has the picture of this `etag` (`If-None-Match`).
pub fn has_already(headers: &[psibase::HttpHeader], etag: &str) -> bool {
    headers
        .iter()
        .filter(|header| header.matches("If-None-Match"))
        .any(|header| {
            let value = header.value.to_string_lossy();
            value
                .split(',')
                .map(|one| one.trim().trim_start_matches("W/"))
                .any(|one| one == "*" || one == etag)
        })
}

/// The host a browser reaches this service at: the request's host, with
/// the port the `Host` header names where the node listens on one that is
/// not the scheme's own (a network on this computer).
pub fn reached_at(host: &str, headers: &[psibase::HttpHeader]) -> String {
    if host
        .rsplit_once(':')
        .is_some_and(|(_, port)| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
    {
        return host.to_string();
    }
    let port = headers
        .iter()
        .find(|header| header.matches("Host"))
        .and_then(|header| {
            let value = header.value.to_string_lossy().to_string();
            let (_, port) = value.rsplit_once(':')?;
            (!port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit()))
                .then(|| port.to_string())
        });
    match port {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    }
}

/// The header the node puts on a request it passes on for another app's
/// page (`/proxy/<app>/...`, gofractally/psibase#2328): the session of such
/// a request is that app's visitor, and it is the app's page that asks.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request
        .headers
        .iter()
        .any(|header| header.matches(VIA_HEADER))
}

/// AN ACCOUNT AS PEOPLE WRITE IT: its registered spelling, which is what an
/// answer of this service names an account by (gofractally/psibase#3157).
/// A number that spells its own name says it. One that does not (a name
/// with no short number: the number is a hash of it) reads `#` and thirteen
/// letters as text, which is nobody's name and which no page can hold
/// against a name: it is spelled by its row in Accounts, which `kept`
/// reads, and that row is asked for no other number. A hashed number
/// Accounts keeps no row of has no name: empty, never the `#` text. (A
/// colliding spelling or the debug literal is never proof of the name.)
pub fn spelled(
    id: psibase::AccountNumber,
    kept: impl FnOnce(psibase::AccountNumber) -> Option<String>,
) -> String {
    if id.is_hashed() {
        kept(id).unwrap_or_default()
    } else {
        id.to_string()
    }
}

/// The refusal of `consumed` and of `giftInvites` to anybody but the inviter.
pub fn not_the_inviter(inviter: &str) -> String {
    format!("permission denied: which accounts the invites of '{inviter}' made is answered to '{inviter}' only, signed in to invite")
}

/// The most stored events one page of `consumed` holds, and how many it
/// holds when none is asked for.
pub const MAX_PAGE: i32 = 100;
pub const DEFAULT_PAGE: i32 = 50;

/// A number of the events reader, which writes it as digits or as a number.
pub fn number<'de, D: serde::Deserializer<'de>>(from: D) -> Result<u32, D::Error> {
    use serde::de::Error;
    use serde::Deserialize;
    match serde_json::Value::deserialize(from)? {
        serde_json::Value::Number(n) => n
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| D::Error::custom("not a 32-bit number")),
        serde_json::Value::String(text) => text.parse().map_err(D::Error::custom),
        other => Err(D::Error::custom(format!("not a number: {other}"))),
    }
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
        .collect()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The network's name, as the dock shows it: the name of its root host,
/// which the request names (`invite.<network>[:port]`).
pub fn network_of(host: &str) -> String {
    let root = host.split_once('.').map_or(host, |(_, root)| root);
    root.rsplit_once(':')
        .map_or(root, |(name, port)| {
            if port.bytes().all(|b| b.is_ascii_digit()) {
                name
            } else {
                root
            }
        })
        .to_string()
}

/// What the tokens service's query service (`tokens+1`) is asked here: what
/// the invite service holds for others, which only the trustee and its own
/// sub-accounts are told (`packages/user/Tokens/query-service`, `heldBy`).
pub mod tokens_query {
    #[psibase::service(name = "tokens+1", dispatch = false)]
    #[allow(non_snake_case, unused_variables)]
    pub mod held {
        use psibase::services::tokens::{Kind, Orders, Tag, Terms};
        use psibase::AccountNumber;

        #[derive(
            Debug,
            Clone,
            PartialEq,
            Eq,
            psio::PsszPack,
            psio::PsszUnpack,
            psio::PsszView,
            psio::ToPsszSchema,
            psio::JsonText,
            psio::Serde,
        )]
        pub struct HeldRow {
            pub token_id: u32,
            pub beneficiary: AccountNumber,
            pub kind: Kind,
            /// The address's tag; 0 for none.
            pub tag: Tag,
            pub amount: u64,
            pub terms: Terms,
            pub orders: Orders,
        }

        #[derive(
            Debug,
            Clone,
            PartialEq,
            Eq,
            psio::PsszPack,
            psio::PsszUnpack,
            psio::PsszView,
            psio::ToPsszSchema,
            psio::JsonText,
            psio::Serde,
        )]
        pub struct HeldKey {
            pub token_id: u32,
            pub beneficiary: AccountNumber,
            pub kind: Kind,
            pub tag: Tag,
        }

        #[derive(
            Debug,
            Clone,
            PartialEq,
            Eq,
            psio::PsszPack,
            psio::PsszUnpack,
            psio::PsszView,
            psio::ToPsszSchema,
            psio::JsonText,
            psio::Serde,
        )]
        pub struct HeldPage {
            pub rows: Vec<HeldRow>,
            pub more: bool,
        }

        #[action]
        fn heldBy(trustee: AccountNumber, after: Option<HeldKey>, limit: u32) -> HeldPage {
            unimplemented!()
        }
    }
}

#[psibase::service(name = "invite+2", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use crate::page::Shown;
    use crate::tokens_query::held;
    use psibase::pql::EventConnection;
    use psibase::services::token_types::Quantity;
    use psibase::services::{accounts, http_server, invite, tokens, transact, virtual_server};
    use psibase::*;

    /// An invite was used (the invite service's stored event `consumed`):
    /// the invite `invite_id`, which `inviter` made, created `account`.
    #[derive(serde::Deserialize, psio::GraphqlObject)]
    struct Consumed {
        #[serde(rename = "inviteId", deserialize_with = "crate::number")]
        invite_id: u32,
        inviter: AccountNumber,
        account: AccountNumber,
    }

    /// A gift invite, as the page that previews it and the page that
    /// accepts it show it.
    #[derive(psio::GraphqlObject)]
    struct GiftInvite {
        id: u32,
        /// The id as the invite's address has it: `/i/<address>`.
        address: String,
        /// Who made the invite and paid for it: who shows the new account the
        /// favor. BY NAME, as `account` below: the registered spelling
        /// ([`crate::spelled`]), also of a name with no short number, whose
        /// number's own text is `#...` and is no name a reader of this
        /// record could show or hold against one (gofractally/psibase#3157).
        inviter: String,
        /// The token of the `tokens` service the fuel and the gift are in,
        /// its number of decimal places, and what it is called.
        token: u32,
        precision: u8,
        label: String,
        /// What the new account is given as fuel: a decimal, and the whole
        /// number of the token's smallest unit as digits.
        fuel: String,
        fuel_units: String,
        /// What the new account is given to spend (it waits for the account
        /// until it accepts the token), likewise.
        gift: String,
        gift_units: String,
        /// The favor the inviter shows the new account, as the `favor` service
        /// will record it: `fuel + gift` in favor's unit `PSI`
        /// ([`crate::FAVOR_UNIT`]), which has the network token's own 4
        /// decimal places. `favor`: a decimal with all of the unit's places
        /// (`200.0000`); `favor_units`: the whole number of the unit's
        /// smallest steps (`2000000`); `favor_symbol`: the unit's letters
        /// (`PSI`). The places and the letters are favor-core's.
        favor: String,
        favor_units: String,
        favor_symbol: String,
        /// From when on the invite cannot be used: seconds since 1970.
        expires: u32,
        /// `open`: it can be used. `used`: it created an account. `expired`:
        /// it ran out unused. `cancelled`: its inviter took it back.
        state: String,
        /// The account it created, FOR THE INVITER'S OWN SESSION; empty
        /// while there is none, and for everybody else.
        account: String,
        /// Whether what it held still waits to be given back: it ran out
        /// and nobody has sent `reclaim` yet.
        reclaimable: bool,
        /// Whether a host's sign-up made it (`hostInvite`) and not a person:
        /// then no favor comes of it, and `inviter` is the account that
        /// host signs people up as, not somebody to name to the newcomer.
        from_host: bool,
    }

    /// What making a gift invite takes, for the account that would make it.
    #[derive(psio::GraphqlObject)]
    struct Quote {
        /// Whether the network bills resources: without that there is no
        /// token to give, and no gift invite.
        billing: bool,
        token: u32,
        precision: u8,
        label: String,
        /// What the network takes for the transaction that will create the
        /// account, beyond the fuel and the gift: never given back.
        cost: String,
        cost_units: String,
        /// What the account's deposit with the invite service holds now.
        deposit: String,
        deposit_units: String,
    }

    /// Whether a new account can have a name.
    #[derive(psio::GraphqlObject)]
    struct NameCheck {
        ok: bool,
        /// Why not, for the person choosing; empty if it can.
        problem: String,
        /// Whether an account of this name exists.
        taken: bool,
    }

    /// The first transaction of an account a gift invite created: the two
    /// actions of the tokens service by which it takes the gift that waits
    /// for it. Each is the action's packed arguments, in hex; the account
    /// itself sends them.
    #[derive(psio::GraphqlObject)]
    struct Claim {
        token: u32,
        /// The gift, as a decimal.
        amount: String,
        /// `tokens.accept(token)`.
        accept: String,
        /// `tokens.transfer` of what waits, to the account's balance.
        take: String,
    }

    /// The one action of the transaction that uses an invite, for the
    /// holder of the invite's key to sign and send.
    #[derive(psio::GraphqlObject)]
    struct Creation {
        /// The sender of an action a credential pays for.
        sender: String,
        service: String,
        method: String,
        /// Packed arguments of `newAccount` or `newNamed`, in hex.
        data: String,
    }

    fn now() -> i64 {
        psibase::seconds_of(transact::Wrapper::call().currentBlock().time).ticks()
    }

    /// What a token is called, by the tokens service's rule (its query
    /// type `Token.label`): `psibase::services::token_types::label`.
    /// `#number` alone where there is no such token.
    fn label_of(token: u32, row: &Option<tokens::TokenRow>) -> String {
        let Some(issuer) = row.as_ref().map(|row| row.issuer) else {
            return format!("#{token}");
        };
        tokens::label_of(token, issuer)
    }

    /// Compare the registered spelling, including on the hash path. A
    /// colliding spelling or the debug literal is never proof of the name.
    /// ([`crate::spelled`], with the accounts service's row.)
    fn account_name(id: AccountNumber) -> String {
        crate::spelled(id, |id| {
            accounts::Wrapper::call()
                .getAccount(id)
                .map(|row| row.display_name())
        })
    }

    /// What a record's row says that the record does not hold: what the
    /// tokens service, the accounts service and the block said.
    struct Others {
        /// The token's number of decimal places, and what it is called.
        precision: u8,
        label: String,
        /// The registered spelling of the invite's inviter.
        inviter: String,
        /// The registered spelling of the account the invite made; empty
        /// for none.
        account: String,
        /// The block's time, in seconds.
        now: i64,
    }

    /// The record as `asker` is told it (who is signed in to the invite
    /// service's own host; nobody otherwise). WHICH ACCOUNT THE INVITE
    /// MADE is the inviter's to know: for anybody else there is none.
    fn gift_of(mut gift: invite::GiftRecord, asker: Option<AccountNumber>) -> GiftInvite {
        if asker != Some(gift.inviter) {
            gift.account = AccountNumber::new(0);
        }
        let row = tokens::Wrapper::call().getToken(gift.token);
        let others = Others {
            precision: row.as_ref().map_or(0, |token| token.precision),
            label: label_of(gift.token, &row),
            inviter: account_name(gift.inviter),
            account: account_name(gift.account),
            now: now(),
        };
        gift_row(gift, others)
    }

    /// The row of `gift`, made of the record and of what the others said
    /// about it: nothing is asked here. The two accounts it names are named
    /// as the accounts service spelled them, and not by the text of the
    /// record's numbers.
    fn gift_row(gift: invite::GiftRecord, others: Others) -> GiftInvite {
        let Others {
            precision,
            label,
            inviter,
            account,
            now,
        } = others;
        let expires = gift.expires.ticks();
        let state = crate::state_name(gift.state, expires, now);
        // The record's `favor` is in the smallest steps of favor's unit,
        // whatever the token's places are: said by that unit's row.
        let favor = crate::favor_said(crate::FAVOR_UNIT, gift.favor);
        GiftInvite {
            id: gift.id,
            address: crate::id_text(gift.id),
            inviter,
            token: gift.token,
            precision,
            label,
            fuel: crate::decimal(gift.fuel.value, precision),
            fuel_units: gift.fuel.value.to_string(),
            gift: crate::decimal(gift.gift.value, precision),
            gift_units: gift.gift.value.to_string(),
            favor: favor.decimal,
            favor_units: favor.units,
            favor_symbol: favor.letters.to_string(),
            expires: expires.clamp(0, u32::MAX as i64) as u32,
            state: state.to_string(),
            account,
            reclaimable: gift.state == invite::GIFT_OPEN && state == "expired",
            from_host: gift.fromHost,
        }
    }

    /// The invite as its page and its picture say it. `written`: the id as
    /// the address has it.
    /// `asker`: who is signed in; the account the invite made is said to
    /// its inviter alone ([`gift_of`]).
    fn shown(written: &str, host: &str, asker: Option<AccountNumber>) -> Shown {
        let network = crate::network_of(host);
        let unknown = || Shown {
            id: written.to_string(),
            network: network.clone(),
            state: "unknown".to_string(),
            ..Shown::default()
        };
        let Some(id) = crate::id_of(written) else {
            return unknown();
        };
        let Some(record) = invite::Wrapper::call().getGift(id) else {
            return unknown();
        };
        let favor = record.favor;
        let gift = gift_of(record, asker);
        // The key is of use only while the invite is: it is not handed out after.
        let secret = if gift.state == "open" {
            invite::Wrapper::call()
                .getInvite(id)
                .map_or(String::new(), |record| record.secret)
        } else {
            String::new()
        };
        page_of(written, network, gift, favor, secret)
    }

    /// What an invite's page says of the row `gift`: nothing is asked
    /// here. `favor`: the record's favor, the whole number of steps of
    /// favor's unit (what the row's `favor_units` says in digits);
    /// `secret`: the invite's sealed key, empty where it is not handed
    /// out. WHO INVITES is the row's own word, the registered spelling: the
    /// page and the record name one account one way.
    fn page_of(
        written: &str,
        network: String,
        gift: GiftInvite,
        favor: u64,
        secret: String,
    ) -> Shown {
        // An amount of the token, with what the token is called.
        let amount = |decimal: &str, units: &str| {
            if units == "0" {
                String::new()
            } else {
                format!("{} {}", crate::plain(decimal), gift.label)
            }
        };
        Shown {
            id: written.to_string(),
            network,
            inviter: gift.inviter,
            from_host: gift.from_host,
            fuel: amount(&gift.fuel, &gift.fuel_units),
            gift: amount(&gift.gift, &gift.gift_units),
            // The favor is no amount of the token: Favor's own rule writes it.
            favor: crate::favor_read(crate::FAVOR_UNIT, favor),
            secret,
            state: gift.state,
            account: gift.account,
            expires: gift.expires,
        }
    }

    struct Query {
        /// Who is signed in to the invite service's own host; nobody otherwise.
        user: Option<AccountNumber>,
        /// The host the request reached this service at ([`crate::reached_at`]).
        host: String,
    }

    /// How an invite's link looks where it is pasted: exactly what the
    /// head of the link's own document says (`page::LinkCard`).
    #[derive(psio::GraphqlObject)]
    struct LinkCard {
        title: String,
        description: String,
        /// The picture's address under this service's own host; empty: none.
        picture: String,
        width: u32,
        height: u32,
    }

    #[psio::graphql_object]
    impl Query {
        /// THE INVITES OF `inviter` THAT WERE USED, each with the account
        /// it made, in the order they were used (the stored event
        /// `consumed`). The inviter only: anybody else, and a request
        /// with no session, is refused. `last` and `before` page back
        /// from the newest; with neither `first` nor `last` the newest
        /// 50; at most 100 a page. A cursor is an event's row number, so
        /// an inviter that keeps the last one it saw asks `after` it and
        /// is told only of what was used since.
        fn consumed(
            &self,
            inviter: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Result<EventConnection<Consumed>, String> {
            if self.user != Some(inviter) {
                return Err(crate::not_the_inviter(&account_name(inviter)));
            }
            if first.is_some() && last.is_some() {
                return Err("give `first` or `last`, not both".into());
            }
            let size = |asked: Option<i32>| asked.map(|n| n.clamp(0, crate::MAX_PAGE));
            let first = size(first);
            let last = match (first, size(last)) {
                (None, None) => Some(crate::DEFAULT_PAGE),
                (_, last) => last,
            };
            EventQuery::new("history.invite.consumed")
                .condition_with_params("inviter = ?", vec![inviter.to_string()])
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql()
        }

        /// The gift invite with this id, whatever became of it; null for an
        /// id that never was a gift invite. For anybody: what it carries
        /// and whether it is open, used, expired or cancelled. `account`,
        /// the account it made, is the inviter's own session's to read and
        /// empty for everybody else.
        fn gift_invite(&self, id: u32) -> Option<GiftInvite> {
            invite::Wrapper::call()
                .getGift(id)
                .map(|gift| gift_of(gift, self.user))
        }

        /// How the link of the invite `id` looks where it is pasted: the
        /// title, the description and the picture the link's own document
        /// names in its head, from the same words (`page::Shown::link_card`).
        /// For anybody, as the document is; an id that is no invite's has
        /// the document's words for that, and no picture.
        fn link_card(&self, id: u32) -> LinkCard {
            let said = shown(&crate::id_text(id), &self.host, None).link_card();
            LinkCard {
                title: said.title,
                description: said.description,
                picture: said.picture,
                width: said.width,
                height: said.height,
            }
        }

        /// The gift invites `inviter` made, whatever became of them: at
        /// most 100, by id. The inviter only, as `consumed`: anybody else,
        /// and a request with no session, is refused.
        fn gift_invites(&self, inviter: AccountNumber) -> Result<Vec<GiftInvite>, String> {
            if self.user != Some(inviter) {
                return Err(crate::not_the_inviter(&account_name(inviter)));
            }
            Ok(invite::Wrapper::call()
                .getGifts(inviter, None, 100)
                .into_iter()
                .map(|gift| gift_of(gift, self.user))
                .collect())
        }

        /// Whether the gift invite `id` made the account `account`:
        /// ANSWERED TO THAT ACCOUNT'S OWN SESSION (a new account's welcome
        /// asks it of its own name) AND TO THE INVITER'S. Ids are small
        /// numbers and names are public, so anybody else, and a request
        /// with no session, is answered what an invite that made nobody is
        /// answered: false, and no refusal that says more.
        fn made(&self, id: u32, account: String) -> bool {
            let Some(asker) = self.user else {
                return false;
            };
            invite::Wrapper::call().getGift(id).is_some_and(|gift| {
                gift.state == invite::GIFT_USED
                    && gift.account.value != 0
                    && (asker == gift.account || asker == gift.inviter)
                    && !account.is_empty()
                    && account_name(gift.account) == account
            })
        }

        /// What a gift invite costs beyond what it gives, and what
        /// `inviter` has on deposit with the invite service to pay for one.
        fn quote(&self, inviter: AccountNumber) -> Quote {
            let Some(token) = virtual_server::Wrapper::call()
                .get_billing_token()
                .filter(|_| virtual_server::Wrapper::call().is_billing_enabled())
            else {
                return Quote {
                    billing: false,
                    token: 0,
                    precision: 0,
                    label: String::new(),
                    cost: "0".into(),
                    cost_units: "0".into(),
                    deposit: "0".into(),
                    deposit_units: "0".into(),
                };
            };
            let row = tokens::Wrapper::call().getToken(token);
            let precision = row.as_ref().map_or(0, |token| token.precision);
            let cost = invite::Wrapper::call().getGiftCost().value;
            let deposit = invite::Wrapper::call().getDeposit(inviter).value;
            Quote {
                billing: true,
                token,
                precision,
                label: label_of(token, &row),
                cost: crate::decimal(cost, precision),
                cost_units: cost.to_string(),
                deposit: crate::decimal(deposit, precision),
                deposit_units: deposit.to_string(),
            }
        }

        /// Whether a new account can be called `name`: the shape of a name,
        /// and that nobody has it.
        fn name_check(&self, name: String) -> NameCheck {
            if let Some(problem) = crate::name_shape_problem(&name) {
                // (Whether it is taken is said for a name of any shape that is a name at all.)
                let taken = AccountNumber::from_exact(&name).is_ok_and(|account| {
                    account.value != 0 && accounts::Wrapper::call().exists(account)
                });
                return NameCheck {
                    ok: false,
                    problem,
                    taken,
                };
            }
            let taken = accounts::Wrapper::call().exists(AccountNumber::from_exact(&name).unwrap());
            NameCheck {
                ok: !taken,
                problem: if taken {
                    "That name is taken.".into()
                } else {
                    String::new()
                },
                taken,
            }
        }

        /// The action that creates `account` with an invite: `owner` and
        /// `active` are the account's two public keys (DER
        /// SubjectPublicKeyInfo, in hex) and the sequence values they
        /// were derived with. Null where the name or a key is none.
        /// Nothing is looked up: the same arguments, the same bytes.
        fn creation(
            &self,
            account: String,
            owner: String,
            owner_seq: String,
            active: String,
            active_seq: String,
        ) -> Option<Creation> {
            use psibase::services::auth_sig::{KeySpec, SubjectPublicKeyInfo};
            if crate::name_shape_problem(&account).is_some() {
                return None;
            }
            let key = |text: &str, seq: &str| -> Option<KeySpec> {
                let der = crate::unhex(text)
                    .filter(|der| der.len() <= 256 && psibase::verifier_for(der).is_some())?;
                Some(KeySpec {
                    key: SubjectPublicKeyInfo(der),
                    seq: seq.parse().ok()?,
                    verifier: None,
                })
            };
            let id = AccountNumber::from_exact(&account).ok()?;
            let owner = key(&owner, &owner_seq)?;
            let active = key(&active, &active_seq)?;
            let pack =
                invite::Wrapper::pack_from(psibase::services::credentials::CREDENTIAL_SENDER);
            let (method, action) = if id.is_hashed() {
                ("newNamed", pack.newNamed(account, owner, active))
            } else {
                ("newAccount", pack.newAccount(id, owner, active))
            };
            Some(Creation {
                sender: action.sender.to_string(),
                service: action.service.to_string(),
                method: method.to_string(),
                data: crate::hex(&action.rawData),
            })
        }

        /// The actions by which `account`, the account that the gift
        /// invite `id` created, takes its gift; null where nothing waits
        /// for it (no such invite, not used, no gift, or taken already),
        /// AND NULL WHERE `account` IS NOT THE ACCOUNT THE INVITE MADE.
        /// The asker names the account (the accept page has just made it):
        /// the actions carry its name as their sender, so they are given
        /// only to who said that name.
        fn claim(&self, id: u32, account: String) -> Option<Claim> {
            let gift = invite::Wrapper::call().getGift(id)?;
            if gift.state != invite::GIFT_USED || gift.account.value == 0 || gift.gift.value == 0 {
                return None;
            }
            if account.is_empty() || account_name(gift.account) != account {
                return None;
            }
            // What the invite service holds for the account, after the row no tag comes after.
            let after = held::HeldKey {
                token_id: gift.token,
                beneficiary: gift.account,
                kind: tokens::Kind::NONE,
                tag: tokens::Tag(u64::MAX),
            };
            let page = held::Wrapper::call().heldBy(invite::SERVICE, Some(after), 8);
            let waits = page.rows.into_iter().find(|row| {
                row.token_id == gift.token
                    && row.beneficiary == gift.account
                    && row.kind == tokens::Kind::WAITING
                    && row.amount == gift.gift.value
            })?;
            let from = tokens::Address {
                trustee: invite::SERVICE,
                beneficiary: gift.account,
                kind: tokens::Kind::WAITING,
                tag: waits.tag,
            };
            let accept = tokens::Wrapper::pack_from(gift.account).accept(gift.token);
            let take = tokens::Wrapper::pack_from(gift.account).transfer(
                gift.token,
                from,
                tokens::Address::own(gift.account),
                Quantity::new(waits.amount),
                "".to_string().try_into().ok()?,
                vec![],
                tokens::TransferFlags::NONE,
                tokens::Terms::NONE,
            );
            let precision = tokens::Wrapper::call()
                .getToken(gift.token)
                .map_or(0, |token| token.precision);
            Some(Claim {
                token: gift.token,
                amount: crate::decimal(waits.amount, precision),
                accept: crate::hex(&accept.rawData),
                take: crate::hex(&take.rawData),
            })
        }
    }

    #[test]
    fn signup_preserves_the_spelling_only_for_a_hashed_name() {
        let query = Query {
            user: None,
            host: "invite.chain.example".to_string(),
        };
        let key =
            "3059301306072a8648ce3d020106082a8648ce3d03010703420004".to_owned() + &"11".repeat(64);
        let creation = |name: &str| {
            query.creation(
                name.to_owned(),
                key.clone(),
                "1".into(),
                key.clone(),
                "2".into(),
            )
        };

        let direct = creation("newcomer").unwrap();
        assert_eq!(direct.method, "newAccount");
        let args = psio::from_pssz::<invite::action_structs::newAccount>(
            &crate::unhex(&direct.data).unwrap(),
        )
        .unwrap();
        assert_eq!(args.account.to_string(), "newcomer");

        let name = "abcdefghijklmnopqrstuvwx";
        let named = creation(name).unwrap();
        assert_eq!(named.method, "newNamed");
        assert_eq!(named.sender, "cred-sys");
        assert_eq!(named.service, "invite");
        let args = psio::from_pssz::<invite::action_structs::newNamed>(
            &crate::unhex(&named.data).unwrap(),
        )
        .unwrap();
        assert_eq!(args.name, name);
        assert_eq!((args.owner.seq, args.active.seq), (1, 2));
        assert!(creation(&AccountNumber::from_exact(name).unwrap().to_string()).is_none());
    }

    /// THE INVITERS A TEST OF A ROW RUNS WITH, BY NAME: one whose number spells
    /// it, and two whose number is a hash of it (eight letters, as a walk
    /// draws them, and the full 24). WHICH KIND A NAME IS, IS COMPUTED HERE by
    /// the codec and held: nothing below passes because a name happened to
    /// be of the readable kind, whose number's text is the name anyway.
    #[cfg(test)]
    fn inviters() -> [&'static str; 3] {
        let of = |name: &'static str, hashed: bool| {
            let number = AccountNumber::from_exact(name).unwrap();
            assert_eq!(number.is_hashed(), hashed, "{name}");
            // (The text of a hashed number is `#` and thirteen letters.)
            assert_eq!(number.to_string() == name, !hashed, "{name}: {number}");
            name
        };
        [
            of("dantheman", false),
            of("dnwuocfp", true),
            of("abcdefghijklmnopqrstuvwx", true),
        ]
    }

    /// The row of a gift invite of 100 PSI of fuel and 100 PSI as a gift in
    /// the network's token (4 decimal places), from the record the invite
    /// service keeps of it. `inviter`: the inviter's NAME; the record holds
    /// its number, and the accounts service spelled it as it is registered.
    /// `favor`: what that record's `favor` holds.
    #[cfg(test)]
    fn row_of(inviter: &str, favor: u64, from_host: bool) -> GiftInvite {
        gift_row(
            invite::GiftRecord {
                id: 7,
                inviter: AccountNumber::from_exact(inviter).unwrap(),
                token: 1,
                fuel: Quantity::new(100_0000),
                gift: Quantity::new(100_0000),
                favor,
                expires: TimePointSec::from_ticks(2_000),
                state: invite::GIFT_OPEN,
                account: AccountNumber::new(0),
                fromHost: from_host,
            },
            Others {
                precision: 4,
                label: "psi".to_string(),
                inviter: inviter.to_string(),
                account: String::new(),
                now: 1_000,
            },
        )
    }

    /// The invite service records a gift invite's favor in the smallest
    /// steps of favor's unit `PSI`, which has the token's own 4 places: 200
    /// PSI is 2,000,000, and the row says it so.
    /// (The faults: the favor written with other places than the unit has,
    /// the 8 it once had among them; its steps or its letters taken from
    /// anything but the record and the unit; the row naming its inviter by
    /// the text of the record's number, which is `#...` for a name with no
    /// short number (gofractally/psibase#3157), or naming another account.)
    #[test]
    fn a_gift_invites_favor_is_said_in_the_steps_of_favors_unit() {
        let said = |row: &GiftInvite| {
            (
                row.favor.clone(),
                row.favor_units.clone(),
                row.favor_symbol.clone(),
            )
        };
        let is = |decimal: &str, units: &str, letters: &str| {
            (decimal.to_string(), units.to_string(), letters.to_string())
        };
        // The inviter under a readable name and under hashed ones: BY NAME.
        for inviter in inviters() {
            // 100 PSI and 100 PSI: every place of the unit is written.
            let row = row_of(inviter, 2_000_000, false);
            assert_eq!(said(&row), is("200.0000", "2000000", "PSI"));
            assert_eq!(row.inviter, inviter);
            // One step more is no whole number of PSI: all four places.
            let row = row_of(inviter, 2_000_001, false);
            assert_eq!(said(&row), is("200.0001", "2000001", "PSI"));
            // A host's invite records no favor: nothing, in the same form.
            let row = row_of(inviter, 0, true);
            assert_eq!(said(&row), is("0.0000", "0", "PSI"));
        }
    }

    /// AN INVITE'S OWN PAGE says its favor as a person reads it, by Favor's
    /// one rule (two of `PSI`'s four decimal places where no more say
    /// anything), while the fuel and the gift, amounts of the token, are
    /// said as they were: a favor is no amount of the token.
    /// (The faults: the favor written by this app's own rule for a token
    /// amount, "200 PSI"; the row's decimal handed on, "200.0000 PSI"; the
    /// favor made of what the invite gave and not of its record; the
    /// token's amounts written by Favor's rule, "100.00 psi"; the page
    /// naming who invites by anything but the row's own word for it.)
    #[test]
    fn an_invites_page_says_its_favor_by_favors_one_rule() {
        // The inviter under a readable name and under hashed ones.
        for inviter in inviters() {
            let page = |favor: u64| {
                page_of(
                    "7",
                    "psibase".to_string(),
                    row_of(inviter, favor, false),
                    favor,
                    String::new(),
                )
            };
            // 100 PSI and 100 PSI.
            let shown = page(2_000_000);
            assert_eq!(shown.inviter, inviter);
            assert_eq!(shown.favor, "200.00 PSI");
            assert_eq!(
                (shown.fuel.as_str(), shown.gift.as_str()),
                ("100 psi", "100 psi")
            );
            // One step more: every digit that is no trailing zero.
            assert_eq!(page(2_000_001).favor, "200.0001 PSI");
        }
    }

    fn header(name: &str, value: &str) -> HttpHeader {
        HttpHeader::new(name, value)
    }

    /// The invite service's own origin AS THIS REQUEST REACHED IT: the scheme
    /// of the connection, the service's host and the port. It is
    /// `http-server`'s answer, the one every redirect of the node is built
    /// from: the addresses the page gives of itself (`og:url`, `og:image`,
    /// `twitter:image`) are fetched next by whoever read them.
    ///
    /// What the connection says is taken: TLS is https, and so is what a
    /// proxy says of its client, either way. Where it says nothing (a
    /// connection without TLS and no proxy's word: the node's own socket, a
    /// test node's plain port) the answer is `http-server`'s for a request
    /// with no socket, which goes by the host's name.
    fn origin_of(request: &HttpRequest, socket: Option<i32>) -> String {
        let origin = |socket: Option<i32>| {
            http_server::Wrapper::call()
                .getSiblingUrl(request.clone(), socket, invite::SERVICE, false)
                .to_string_lossy()
                .trim_end_matches('/')
                .to_string()
        };
        let said = origin(socket);
        let proxy_said = request
            .headers
            .iter()
            .any(|header| header.matches("X-Forwarded-Proto") || header.matches("Forwarded"));
        if socket.is_none() || said.starts_with("https://") || proxy_said {
            said
        } else {
            origin(None)
        }
    }

    /// An invite's own address: its document and its picture.
    fn serve_invite(
        request: &HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if request.method != "GET" && request.method != "HEAD" {
            return None;
        }
        let target = request.target.to_string_lossy();
        let host = crate::reached_at(&request.host, &request.headers);
        match crate::asked(&target)? {
            crate::Asked::Page(written) => {
                let shown = shown(&written, &host, user);
                Some(HttpReply {
                    status: 200,
                    contentType: "text/html".into(),
                    body: crate::page::html(&shown, &origin_of(request, socket))
                        .into_bytes()
                        .into(),
                    headers: vec![
                        header("Content-Security-Policy", &crate::page::policy(&host)),
                        // What it says changes when the invite is used: asked for anew each time.
                        header("Cache-Control", "no-store"),
                        header("X-Content-Type-Options", "nosniff"),
                    ],
                })
            }
            crate::Asked::Picture(id, version) => {
                // (The picture is one for everybody, and kept by caches: it is made as for nobody.)
                let shown = shown(&crate::id_text(id), &host, None);
                if shown.state == "unknown" {
                    return Some(HttpReply {
                        status: 404,
                        contentType: "text/plain".into(),
                        body: b"There is no such invite.".to_vec().into(),
                        headers: vec![header("Cache-Control", "no-store")],
                    });
                }
                let current = shown.version();
                let etag = format!("\"{current}\"");
                // Under an address that names this very version the picture never changes; under any
                // other it is asked about each time, and answered "you have it" while it stands.
                let keep = if version.as_deref() == Some(current.as_str()) {
                    "public, max-age=31536000, immutable"
                } else {
                    "public, no-cache"
                };
                let headers = vec![
                    header("ETag", &etag),
                    header("Cache-Control", keep),
                    header("X-Content-Type-Options", "nosniff"),
                ];
                if crate::has_already(&request.headers, &etag) {
                    return Some(HttpReply {
                        status: 304,
                        contentType: "image/png".into(),
                        body: Vec::new().into(),
                        headers,
                    });
                }
                Some(HttpReply {
                    status: 200,
                    contentType: "image/png".into(),
                    body: crate::card::png(&shown.card()).into(),
                    headers,
                })
            }
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        // WHO ASKS matters to which account an invite made (`consumed`,
        // `giftInvites`, `giftInvite`'s `account`, `made`, the invite's page). It is the word of the
        // invite service's first query service (`invite+1`, which hands
        // these paths here and takes it from `http-server`), for a request
        // to the invite service's own host that no other app's page made
        // through the node: any other caller, host or route is nobody.
        let user = user.filter(|_| {
            if get_sender() != psibase::account!("invite+1")
                || crate::came_through_another_app(&request)
            {
                return false;
            }
            let root = http_server::Wrapper::call().rootHost(request.host.clone());
            request.host.eq_ignore_ascii_case(&format!(
                "{}.{}",
                invite::SERVICE,
                root.to_string_lossy()
            ))
        });
        let host = crate::reached_at(&request.host, &request.headers);
        serve_pql(&request, &Query { user, host }).or_else(|| serve_invite(&request, socket, user))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_read_without_empty_places() {
        assert_eq!(plain("100.0000"), "100");
        assert_eq!(plain("0.5000"), "0.5");
        assert_eq!(plain("12.0340"), "12.034");
        assert_eq!(plain("7"), "7");
    }

    #[test]
    fn an_id_is_written_one_way() {
        for id in [0u32, 1, 35, 36, 1_000_000, u32::MAX] {
            assert_eq!(id_of(&id_text(id)), Some(id), "{id}");
        }
        assert_eq!(id_text(0), "0");
        assert_eq!(id_text(u32::MAX), "1z141z3");
        // Not an id: empty, a leading zero, capitals, too large, other characters.
        for text in ["", "01", "8F3K2A", "1z141z4", "zzzzzzzz", "a-b", "a.png"] {
            assert_eq!(id_of(text), None, "{text}");
        }
    }

    #[test]
    fn what_is_asked_under_i() {
        assert_eq!(asked("/i/8f3k2a"), Some(Asked::Page("8f3k2a".into())));
        assert_eq!(asked("/i/8f3k2a?utm=1"), Some(Asked::Page("8f3k2a".into())));
        // A page is given for what is no id too: it says there is no such invite.
        assert_eq!(
            asked("/i/ZZZZZZZZZZ"),
            Some(Asked::Page("ZZZZZZZZZZ".into()))
        );
        assert_eq!(
            asked("/i/8f3k2a.png"),
            Some(Asked::Picture(id_of("8f3k2a").unwrap(), None))
        );
        assert_eq!(
            asked("/i/8f3k2a.png?v=abc&x=1"),
            Some(Asked::Picture(id_of("8f3k2a").unwrap(), Some("abc".into())))
        );
        for target in [
            "/i/",
            "/i",
            "/i/a/b",
            "/i/a.png/b",
            "/i/01.png",
            "/i/../pql",
            "/x/8f3k2a",
            "/i/a%2e",
        ] {
            assert_eq!(asked(target), None, "{target}");
        }
    }

    #[test]
    fn the_shape_of_a_name() {
        for name in [
            "satstack",
            "alice-bob",
            "abcdefghij",
            "a1b2c3d4",
            "abcdefghijk",
            "abcdefghijklmnopqrstuvwx",
        ] {
            assert_eq!(name_shape_problem(name), None, "{name}");
        }
        assert!(name_shape_problem("").unwrap().starts_with("8 to 24"));
        assert_eq!(
            name_shape_problem("short").unwrap(),
            "A name is 8 to 24 characters: 3 more needed."
        );
        assert_eq!(
            name_shape_problem("1satstack").unwrap(),
            "A name starts with a letter."
        );
        assert_eq!(
            name_shape_problem("SatStack").unwrap(),
            "A name starts with a letter."
        );
        assert_eq!(
            name_shape_problem("sat_stack").unwrap(),
            "Use lowercase letters, digits and hyphens."
        );
        assert_eq!(
            name_shape_problem("satstack-").unwrap(),
            "A name cannot end with a hyphen."
        );
        assert!(name_shape_problem("x-satstack").unwrap().contains("x-"));
        assert!(name_shape_problem("abcdefghijklmnopqrstuvwxy")
            .unwrap()
            .contains("24"));
        for invalid in ["abc--defgh", "abcdefghijk+1", "#m4jluihhxryaa"] {
            assert!(name_shape_problem(invalid).is_some(), "{invalid}");
        }
    }

    #[test]
    fn a_picture_the_asker_has_is_not_sent_again() {
        let with = |value: &str| vec![psibase::HttpHeader::new("if-none-match", value)];
        assert!(has_already(&with("\"abc\""), "\"abc\""));
        assert!(has_already(&with("\"old\", W/\"abc\""), "\"abc\""));
        assert!(has_already(&with("*"), "\"abc\""));
        assert!(!has_already(&with("\"abd\""), "\"abc\""));
        assert!(!has_already(&[], "\"abc\""));
    }

    #[test]
    fn a_link_names_the_port_a_browser_uses() {
        let with = |value: &str| vec![psibase::HttpHeader::new("host", value)];
        assert_eq!(
            reached_at(
                "invite.psibase.localhost",
                &with("invite.psibase.localhost:8180")
            ),
            "invite.psibase.localhost:8180"
        );
        assert_eq!(
            reached_at("invite.psibase.io", &with("invite.psibase.io")),
            "invite.psibase.io"
        );
        assert_eq!(reached_at("invite.psibase.io", &[]), "invite.psibase.io");
        assert_eq!(
            reached_at("invite.psibase.localhost:8180", &with("x:1")),
            "invite.psibase.localhost:8180"
        );
        // Only a port is taken from the header: nothing else of it reaches the page.
        assert_eq!(
            reached_at("invite.psibase.io", &with("evil.example:80\"><script>")),
            "invite.psibase.io"
        );
        assert_eq!(
            reached_at("invite.psibase.io", &with("evil.example:123456")),
            "invite.psibase.io"
        );
    }

    #[test]
    fn the_network_is_named_by_its_host() {
        assert_eq!(network_of("invite.psibase.io"), "psibase.io");
        assert_eq!(
            network_of("invite.psibase.localhost:8180"),
            "psibase.localhost"
        );
    }

    #[test]
    fn decimals() {
        assert_eq!(decimal(100_0000, 4), "100.0000");
        assert_eq!(decimal(5, 4), "0.0005");
        assert_eq!(decimal(7, 0), "7");
        assert_eq!(decimal(200_0000_0000, 8), "200.00000000");
    }

    /// The places and the letters of a favor are its unit's row of
    /// favor-core's table: `PSI` is said by its own, and so is another unit
    /// (the same steps of `BTC`, which has 8 places and other letters).
    /// (The faults: the places or the letters written here, as the 8 and
    /// the `PSI` once were, and not taken from the unit's row; a gift
    /// invite's favor said in another unit than `PSI`.)
    #[test]
    fn a_favor_has_the_places_and_the_letters_of_its_unit() {
        let said = |unit, steps| {
            let said = favor_said(unit, steps);
            (said.decimal, said.units, said.letters)
        };
        let is = |decimal: &str, units: &str, letters: &'static str| {
            (decimal.to_string(), units.to_string(), letters)
        };
        assert_eq!(
            said(FAVOR_UNIT, 2_000_001),
            is("200.0001", "2000001", "PSI")
        );
        assert_eq!(
            said(favor_core::BTC, 2_000_001),
            is("0.02000001", "2000001", "BTC")
        );
    }

    /// What a person reads of a favor is written by Favor's one rule from
    /// the unit's row, with the unit's letters: at least two decimal
    /// places where the unit has two or more, and no trailing zeros beyond.
    /// (The faults: every place of the unit written, as the query's
    /// decimal has them; every trailing zero cut, as for an amount of the
    /// token; two places and no more; the places or the letters written
    /// here and not taken from the unit's row.)
    #[test]
    fn a_favor_is_read_as_favors_one_rule_writes_it() {
        assert_eq!(favor_read(FAVOR_UNIT, 2_000_000), "200.00 PSI");
        assert_eq!(favor_read(FAVOR_UNIT, 15_000), "1.50 PSI");
        assert_eq!(favor_read(FAVOR_UNIT, 12_345), "1.2345 PSI");
        // Another unit, by its own row: 8 places and other letters.
        assert_eq!(favor_read(favor_core::BTC, 100_000), "0.001 BTC");
    }

    #[test]
    fn an_open_invite_past_its_time_is_expired() {
        use psibase::services::invite::*;
        assert_eq!(state_name(GIFT_OPEN, 100, 99), "open");
        assert_eq!(state_name(GIFT_OPEN, 100, 100), "expired");
        assert_eq!(state_name(GIFT_USED, 100, 200), "used");
        assert_eq!(state_name(GIFT_CANCELLED, 100, 50), "cancelled");
        assert_eq!(state_name(GIFT_EXPIRED, 100, 200), "expired");
    }

    /// AN ACCOUNT IS NAMED BY ITS REGISTERED SPELLING. A name with no short
    /// number has a hash for a number, whose own text is `#` and thirteen
    /// letters: an answer that named the account so could be shown to
    /// nobody and held against no name (gofractally/psibase#3157: a walk
    /// drew the inviter `dnwuocfp`, was answered `#kykzmmw5q5pia`, and the
    /// dock's welcome did not start).
    /// (The faults: a hashed number answered by its own text, with a row or
    /// without one; Accounts asked about a number that spells its own name;
    /// asked about another number than the one that is to be named.)
    #[test]
    fn an_account_is_named_by_its_registered_spelling() {
        use psibase::AccountNumber;
        // WHICH KIND EACH NAME IS, IS COMPUTED: said by the codec, and held.
        let short = AccountNumber::from_exact("dantheman").unwrap();
        assert!(!short.is_hashed());
        for name in ["dnwuocfp", "abcdefghijklmnopqrstuvwx"] {
            let long = AccountNumber::from_exact(name).unwrap();
            assert!(long.is_hashed(), "{name}");
            assert!(long.to_string().starts_with('#'), "{name}: {long}");
            // The row Accounts keeps of this number spells it.
            let said = spelled(long, |asked| {
                assert_eq!(asked.value, long.value);
                Some(name.to_string())
            });
            assert_eq!(said, name);
            // No row: no name, and not the text of the number.
            assert_eq!(spelled(long, |_| None), "");
        }
        // A number that spells its own name says it: nothing is asked.
        assert_eq!(
            spelled(short, |_| panic!("asked about a name its number spells")),
            "dantheman"
        );
    }
}
