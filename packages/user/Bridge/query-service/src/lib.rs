//! The bridge's queries (gofractally/psibase#2449; bridge.md
//! "Interface"). Public, with no session: the other chain's page reads
//! them. They say nothing of any account.
#![allow(non_snake_case)]

use bridge::tables::{OpenedTable, TotalsTable, VaultTable, VoidedTable, WrappedTable};
use psibase::Table;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str, most: usize) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || text.len() > 2 * most || !text.is_ascii() {
        return None;
    }
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok())
        .collect()
}

fn unhex32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// The totals of one token between this chain and another: counts and
/// amounts as decimal text (an amount in the token's smallest unit; it
/// may be wider than 64 bits). `day`: days since 1970, the day the
/// `…ThatDay` figures are of (the day of the last crossing).
#[derive(async_graphql::SimpleObject, Debug, Clone)]
pub struct TokenTotals {
    pub token: u32,
    pub sent: String,
    pub sent_units: String,
    pub received: String,
    pub received_units: String,
    pub returned: String,
    pub returned_units: String,
    pub day: u32,
    pub sent_that_day: String,
    pub sent_units_that_day: String,
    pub received_that_day: String,
    pub received_units_that_day: String,
}

/// ONE TOKEN THAT CROSSED between this chain and another, for a network's
/// card: which way it goes, what stands behind it now, and its totals.
#[derive(async_graphql::SimpleObject, Debug, Clone)]
pub struct NetworkToken {
    /// The token's number here.
    pub token: u32,
    /// It stands for a token of that chain (it was received here); false:
    /// a token of this chain, sent there.
    pub wrapped: bool,
    /// For a wrapped token: its number, name and issuer on that chain, as
    /// the last transfer of it said (empty: not said).
    pub home_token: u32,
    pub home_name: String,
    pub home_issuer: String,
    /// What stands behind it now, in its smallest unit (decimal text):
    /// for a token of this chain, what is held here for that chain; for a
    /// wrapped token, what is issued here.
    pub standing: String,
    pub totals: TokenTotals,
}

/// ANOTHER NETWORK AS THIS ONE HOLDS IT (what relay's `channel` answers
/// of the channel, and what the bridge counted).
#[derive(async_graphql::SimpleObject, Debug, Clone)]
pub struct NetworkSeen {
    pub chain: String,
    pub channel: String,
    /// What it calls itself, as proven here; empty: not proven yet. And
    /// that event's time (seconds since 1970, its own clock).
    pub name: String,
    pub name_time: String,
    /// This chain's producers accepted it: the bridge sends and receives.
    pub endorsed: bool,
    /// Its proofs are the word of any ONE of its producers.
    pub any_one_producer: bool,
    /// Changes of its producers followed here.
    pub changes: u32,
    /// The tokens that crossed, at most 20, by their number here.
    pub tokens: Vec<NetworkToken>,
}

/// Where a wrapped token comes from.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Home {
    /// The id of the token's home chain (hex).
    pub home_chain: String,
    /// The token's number there.
    pub home_token: u32,
    /// The wrapped token here.
    pub token: u32,
    /// What its home chain calls it and who issues it there, as the last
    /// transfer of it said (the home bridge reads both itself). Empty:
    /// not said.
    pub home_name: String,
    pub home_issuer: String,
    /// THIS TOKEN HAS NO NAME IN THE LEDGER BECAUSE EVERY NAME IT COULD
    /// BE GIVEN IS ANOTHER TOKEN'S (`<network>-<home name>`, and that
    /// with a digit 2 to 9 after the network): the number of the bridge's
    /// token that has the first of them. 0: not so.
    pub same_name: u32,
}

/// What this chain's bridge puts into a transfer of one of this chain's
/// tokens: the token's name here and its issuer.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Named {
    pub name: String,
    pub issuer: String,
}

/// A transfer an account sent from this chain: the `sent` event of it.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct SentTransfer {
    /// The message's number among those from this chain to `toChain`
    /// (decimal text).
    pub seq: String,
    /// The id of the chain it is for (hex).
    pub to_chain: String,
    /// The local token.
    pub token: u32,
    /// In the token's smallest unit, as decimal text.
    pub amount: String,
    pub receiver: String,
    /// A token of this chain was locked; false: a wrapped token is on its
    /// way home.
    pub locked: bool,
    /// The message's body (hex): what whoever carries it, or asks for
    /// its refund, brings.
    pub body: String,
}

/// What the bridge holds for an account in one token.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Held {
    /// The token here.
    pub token: u32,
    /// In the token's smallest unit, as decimal text.
    pub amount: String,
    /// It is a wrapped token (false: a token of this chain).
    pub wrapped: bool,
}

// THE BOUNDS BELOW ARE EACH OF ONE FIELD of a request, not of a whole
// request: a request that names `deposits` or `wrappedTokens` several
// times (under aliases) is given so much for each. A bound on a whole
// request is the query server's to keep, not this service's.

/// The most rows one page of `deposits` holds.
pub const MAX_PAGE: usize = 100;
/// The most tokens one `deposits` field asks the token service about. An
/// account's deposits are found by asking about each token the bridge can
/// hold (there is no list of them by account), and a token with nothing
/// in the deposit is passed over: so the field stops here, says that more
/// may follow, and names the token to go on after.
pub const MAX_SCAN: usize = 400;
/// The most wrapped tokens one `wrappedTokens` field gives: a page of
/// 100, and the one row more by which its reader knows there is a next
/// page.
pub const MAX_WRAPPED: usize = 101;

/// HOW MANY ROWS a paged field gives at most, for the `first` it was
/// asked with: `most` where none is named and where more is named, and
/// ONE where 0 is named (a page has a row: the client plugin reads a page
/// of no rows the same way). The one rule of `wrappedTokens` and of
/// `deposits`.
pub fn rows_asked(first: Option<u32>, most: usize) -> usize {
    first.map_or(most, |n| (n as usize).clamp(1, most))
}

/// ONE PAGE of what the bridge holds for an account (`deposits`).
#[derive(Debug, Clone, Default, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct HeldPage {
    /// In the order of the tokens' numbers. Fewer than were asked for,
    /// or none, where the field stopped at its most tokens.
    pub rows: Vec<Held>,
    /// More may follow: ask again with `after: endCursor`.
    pub has_next_page: bool,
    /// The token the next page goes on after: the last one this page has
    /// settled, a row or a token with nothing (so it need not be a
    /// row's). Null: no token was settled.
    pub end_cursor: Option<u32>,
}

/// Two lists of tokens, each in the order of its numbers, as one in that
/// order: the wrapped tokens (true) and the tokens of this chain opened
/// to deposits (false). A number in both is given once, as wrapped.
pub fn in_order(
    wrapped: impl Iterator<Item = u32>,
    opened: impl Iterator<Item = u32>,
) -> impl Iterator<Item = (u32, bool)> {
    let (mut wrapped, mut opened) = (wrapped.peekable(), opened.peekable());
    std::iter::from_fn(move || match (wrapped.peek(), opened.peek()) {
        (Some(w), Some(o)) if w == o => {
            opened.next();
            wrapped.next().map(|token| (token, true))
        }
        (Some(w), Some(o)) if w > o => opened.next().map(|token| (token, false)),
        (Some(_), _) => wrapped.next().map(|token| (token, true)),
        (None, _) => opened.next().map(|token| (token, false)),
    })
}

/// A PAGE OF AN ACCOUNT'S DEPOSITS, read off `tokens` (the tokens the
/// bridge can hold, after the page's cursor, in the order of their
/// numbers): `amount` says what is in the deposit of each, and a token
/// with nothing is passed over. It stops when the row after the page's
/// last is found (there is a next page, which starts with it), when
/// `tokens` ends (there is none), or when it has asked about `most`
/// tokens (there may be one). `amount` is called at most `most` times.
pub fn held_page(
    tokens: impl Iterator<Item = (u32, bool)>,
    mut amount: impl FnMut(u32) -> u64,
    first: usize,
    most: usize,
) -> HeldPage {
    let mut page = HeldPage::default();
    let mut asked = 0;
    for (token, wrapped) in tokens {
        if asked == most {
            page.has_next_page = true;
            break;
        }
        asked += 1;
        let amount = amount(token);
        if amount > 0 {
            if page.rows.len() == first {
                page.has_next_page = true;
                break;
            }
            page.rows.push(Held {
                token,
                amount: amount.to_string(),
                wrapped,
            });
        }
        page.end_cursor = Some(token);
    }
    page
}

/// A bridge message, read: what a `Lock` or a `Return` says. All none
/// where the bytes are neither.
#[derive(Debug, Clone, Default, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Said {
    /// "lock" (a token of the sending chain arrives, wrapped) or "return"
    /// (a token of this chain comes home).
    pub kind: Option<String>,
    /// The token where it was created: its chain's id (hex) and its number there.
    pub home_chain: Option<String>,
    pub home_token: Option<u32>,
    /// The token here, where there is one: the wrapped token of a lock
    /// (none before its first arrival), the home token of a return.
    pub token: Option<u32>,
    /// In the token's smallest unit, as decimal text.
    pub amount: Option<String>,
    pub receiver: Option<String>,
    /// Who sent it, where the message says (an answer does not).
    pub sender: Option<String>,
}

/// A transfer of this chain that was voided where it was for.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct VoidSeen {
    /// The channel its notice was received on (hex), and the chain that
    /// voided it (hex id).
    pub channel: String,
    pub to_chain: String,
    /// The transfer's number among those from this chain to that one
    /// (decimal text).
    pub seq: String,
    /// The body hash the notice named (hex): `refund` takes the body
    /// that hashes to it.
    pub body_hash: String,
    /// Its sender has been given it back.
    pub refunded: bool,
}

/// What `receive` would do now with a message from a chain's service,
/// were its record proven and not processed.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Judged {
    /// "received" (a transfer, into its receiver's deposit), "recorded"
    /// (a notice of a void), "refused", or "no-channel" (this chain's
    /// producers have endorsed no channel for that chain: refused too).
    pub would: String,
    /// With "refused": the reason's number and its words; 0 and empty otherwise.
    pub reason: u8,
    pub why: String,
    #[graphql(flatten)]
    pub said: Said,
}

/// The most rows one `voided` gives.
pub const MAX_ROWS: usize = 50;

fn said(payload: &[u8]) -> Said {
    use bridge::chain::OnChain;
    use bridge_core::{BridgePayload, Chain};
    let here = OnChain::new().chain_id();
    let account = |number: u64| psibase::AccountNumber::new(number).to_string();
    match bridge_core::payload::unpack(payload) {
        Some(BridgePayload::Lock(lock)) => Said {
            kind: Some("lock".into()),
            home_chain: Some(hex(&lock.token.home)),
            home_token: Some(lock.token.token),
            token: OnChain::new().wrapped(&lock.token.home, lock.token.token),
            amount: Some(lock.amount.to_string()),
            receiver: Some(account(lock.receiver)),
            sender: lock.sender.map(account),
        },
        Some(BridgePayload::Return(ret)) => Said {
            kind: Some("return".into()),
            home_chain: Some(hex(&ret.token.home)),
            home_token: Some(ret.token.token),
            token: (ret.token.home == here).then_some(ret.token.token),
            amount: Some(ret.amount.to_string()),
            receiver: Some(account(ret.receiver)),
            sender: ret.sender.map(account),
        },
        None => Said::default(),
    }
}

/// What `receive` would do now with a body from `from_service` on chain
/// `from`: the rules' own reads (`bridge_core::judge`), and nothing
/// moved. It says nothing of the record's proof, of its expiry, or of
/// whether relay has processed it: those are relay's.
fn would(from: &[u8; 32], from_service: psibase::AccountNumber, body: &[u8]) -> (&'static str, u8) {
    use bridge_core::{reason, Chain, Verdict};
    let mut chain = bridge::chain::OnChain::new();
    if chain.endorsed(from).is_none() {
        return ("no-channel", 0);
    }
    if from_service == relay::SERVICE {
        return match bridge_core::payload::unpack_voided(body) {
            Some(_) if bridge_core::REFUNDS_VOIDED => ("recorded", 0),
            Some(_) => ("refused", reason::NO_REFUNDS),
            None => ("refused", reason::MALFORMED),
        };
    }
    if from_service != bridge::SERVICE {
        return ("refused", reason::NOT_BRIDGE);
    }
    match bridge_core::judge(&mut chain, from, body) {
        Ok(Verdict::Mint { .. } | Verdict::Release { .. }) => ("received", 0),
        Ok(Verdict::Refuse(why)) => ("refused", why),
        // (The rules' reads do not fail; were one to, `receive` would.)
        Err(_) => ("refused", 0),
    }
}

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request
        .headers
        .iter()
        .any(|header| header.matches(VIA_HEADER))
}

/// The most transfers one `sentBy` gives.
pub const MAX_SENT: usize = 100;

/// A history row's value as text, whichever way the index gave it.
fn digits(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn truth(v: &serde_json::Value) -> bool {
    *v == true || v.as_u64() == Some(1) || v.as_str() == Some("1") || v.as_str() == Some("true")
}

#[psibase::service(name = "bridge+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::services::tokens;
    use psibase::*;

    /// `user`: who asks, where the request is the account's own (made on
    /// the bridge's own host, with its session). Only `deposit` and
    /// `sentBy` look at it; everything else is answered to anybody.
    #[derive(Default)]
    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        fn own(&self, user: AccountNumber) -> async_graphql::Result<()> {
            if self.user != Some(user) {
                return Err(async_graphql::Error::new(format!("permission denied: these are {user}'s own, answered to {user} on the bridge's own host")));
            }
            Ok(())
        }
    }

    fn chain_of(text: &str) -> async_graphql::Result<[u8; 32]> {
        unhex32(text).ok_or_else(|| async_graphql::Error::new("a chain id is 32 bytes of hex"))
    }

    fn table() -> WrappedTable {
        WrappedTable::with_service(bridge::SERVICE)
    }

    /// A name's text, for a page: empty for 0 and for a number that is
    /// no name's code.
    fn name_shown(number: u64) -> String {
        bridge_core::payload::name_text(number).unwrap_or_default()
    }

    /// WHY A WRAPPED TOKEN HAS NO NAME where every name it could be given
    /// is another token's: the bridge's token that has the first of them
    /// (`<network>-<home name>`); 0: it is named, or it can be named now
    /// (`bridge.name`), or there is no name to give it (the network's
    /// name is not proven, its home chain gave none, or its home name
    /// leaves no room). THE RULE'S OWN ANSWER: the same names
    /// (`bridge_core::wrapped_names`, from the network's name as proven
    /// now on the endorsed channel) and the same lookups as `bridge.name`
    /// would make in this state.
    fn same_name(row: &bridge::tables::WrappedRow, home_name: u64) -> u32 {
        use bridge_core::Chain;
        use psibase::services::token_types::TokenName;
        let ledger = psibase::services::tokens::Wrapper::call();
        if ledger.getName(row.token).is_some() {
            return 0;
        }
        let mut chain = bridge::chain::OnChain::new();
        let Some(channel) = chain.endorsed(&row.homeChain) else {
            return 0;
        };
        let network = chain.network_name(&channel);
        let mut first = 0;
        for name in bridge_core::wrapped_names(&network, home_name) {
            match ledger.getNamed(bridge::SERVICE, TokenName::new(name)) {
                None => return 0,
                Some(other) if first == 0 => first = other,
                Some(_) => {}
            }
        }
        first
    }

    fn home_row(row: &bridge::tables::WrappedRow) -> Home {
        let heard = bridge::tables::HeardTable::with_service(bridge::SERVICE)
            .get_index_pk()
            .get(&row.token);
        let home_name = heard.as_ref().map_or(0, |heard| heard.homeName);
        Home {
            home_chain: hex(&row.homeChain[..]),
            home_token: row.homeToken,
            token: row.token,
            home_name: name_shown(home_name),
            same_name: same_name(row, home_name),
            home_issuer: heard
                .filter(|heard| heard.homeIssuer.value != 0)
                .map(|heard| heard.homeIssuer.to_string())
                .unwrap_or_default(),
        }
    }

    fn token_totals(row: &bridge::tables::TotalsRow) -> TokenTotals {
        let t = bridge::chain::totals_of(row);
        TokenTotals {
            token: row.token,
            sent: t.sent.transfers.to_string(),
            sent_units: t.sent.units.to_string(),
            received: t.received.transfers.to_string(),
            received_units: t.received.units.to_string(),
            returned: t.returned.transfers.to_string(),
            returned_units: t.returned.units.to_string(),
            day: t.day,
            sent_that_day: t.sent_that_day.transfers.to_string(),
            sent_units_that_day: t.sent_that_day.units.to_string(),
            received_that_day: t.received_that_day.transfers.to_string(),
            received_units_that_day: t.received_that_day.units.to_string(),
        }
    }

    #[Object]
    impl Query {
        /// The local token that stands for a token of another chain, if
        /// one has arrived. `homeChain`: that chain's id (hex).
        async fn wrapped(
            &self,
            home_chain: String,
            home_token: u32,
        ) -> async_graphql::Result<Option<u32>> {
            Ok(table()
                .get_index_by_home()
                .get(&(chain_of(&home_chain)?.into(), home_token))
                .map(|row| row.token))
        }

        /// The home chain and token of a wrapped token; nothing for a
        /// token of this chain.
        async fn home(&self, local_token: u32) -> Option<Home> {
            table()
                .get_index_pk()
                .get(&local_token)
                .map(|row| home_row(&row))
        }

        /// What a transfer of a token OF THIS CHAIN would say of it: its
        /// name here (empty: none) and its issuer. Null: no such token.
        async fn named(&self, token: u32) -> Option<Named> {
            let record = psibase::services::tokens::Wrapper::call().getToken(token)?;
            Some(Named {
                name: name_shown(bridge::chain::home_name(token)),
                issuer: record.issuer.to_string(),
            })
        }

        /// THE WRAPPED TOKENS HERE, in the order of their numbers: those
        /// after the token `after`, `first` of them at most. `first` is
        /// read by [`rows_asked`]: 101 where none is named and where
        /// more is named, 1 where 0 is named. An answer of fewer rows
        /// than that is the end of the list. A reader that wants pages
        /// of 100 asks for 101: the last row says there is a next page,
        /// which is asked with `after`: the number of the 100th.
        async fn wrapped_tokens(&self, first: Option<u32>, after: Option<u32>) -> Vec<Home> {
            let first = rows_asked(first, MAX_WRAPPED);
            // (No token has a number after the highest.)
            let Some(from) = after.map_or(Some(0), |after| after.checked_add(1)) else {
                return Vec::new();
            };
            table()
                .get_index_pk()
                .range(from..)
                .take(first)
                .map(|row| home_row(&row))
                .collect()
        }

        /// What is locked of a token of this chain for another chain
        /// (hex id), in the token's smallest unit, as decimal text.
        async fn vault(&self, token: u32, chain: String) -> async_graphql::Result<String> {
            let chain = chain_of(&chain)?;
            // A chain whose id shares its first 8 bytes with the vault's
            // chain has no vault: nothing is locked for it.
            let tag = bridge_core::vault_tag(&chain);
            let row = VaultTable::with_service(bridge::SERVICE)
                .get_index_pk()
                .get(&tag);
            if row.map(|row| row.chain) != Some(chain.into()) {
                return Ok("0".into());
            }
            let vault = bridge_core::vault(bridge::SERVICE.value, &chain);
            // The token service answers a trustee's own query service.
            let held = tokens::Wrapper::call().getEscrow(token, bridge::chain::address(&vault));
            Ok(held.amount.value.to_string())
        }

        /// A wrapped token's supply, as the invariant means it: what was
        /// issued, less what was retired, less what the bridge took back
        /// into its pool when it was sent home. In the token's smallest
        /// unit, as decimal text. Null for a token that is not wrapped.
        async fn supply(&self, local_token: u32) -> Option<String> {
            table().get_index_pk().get(&local_token)?;
            let row = tokens::Wrapper::call().getToken(local_token)?;
            let pool = tokens::Wrapper::call().getEscrow(
                local_token,
                bridge::chain::address(&bridge_core::pool(bridge::SERVICE.value)),
            );
            Some(
                bridge_core::wrapped_supply(row.issued, row.retired, pool.amount.value).to_string(),
            )
        }

        /// The channel this chain's producers endorsed for a chain (hex
        /// id), in hex: the one the bridge receives on. Null: none.
        async fn channel(&self, chain: String) -> async_graphql::Result<Option<String>> {
            Ok(relay::Wrapper::call()
                .endorsed(chain_of(&chain)?.into())
                .map(|channel| hex(&channel[..])))
        }

        /// THE CHAINS SOMETHING HAS CROSSED TO OR FROM (hex ids, at most
        /// 50): the bridge's own record. A chain that is only known to
        /// relay, with nothing crossed yet, is not among them: relay's
        /// rows are relay's to list.
        async fn crossed(&self) -> Vec<String> {
            let mut chains: Vec<[u8; 32]> = Vec::new();
            let table = TotalsTable::with_service(bridge::SERVICE);
            let mut from = ([0u8; 32].into(), 0u32);
            // (One row is read for each chain: the next is looked for past the last token of the one before.)
            while chains.len() < 50 {
                let Some(row) = table.get_index_pk().range(from..).next() else {
                    break;
                };
                chains.push(row.chain.into());
                if row.token == u32::MAX {
                    break;
                }
                let Some(next) = table
                    .get_index_pk()
                    .range((row.chain, u32::MAX)..)
                    .find(|other| other.chain != row.chain)
                else {
                    break;
                };
                from = (next.chain, 0);
            }
            chains.iter().map(|chain| hex(chain)).collect()
        }

        /// ANOTHER NETWORK AS THIS ONE HOLDS IT: on the channel its
        /// producers accepted for `chain` where there is one, else on
        /// `channel` (hex) if that is a channel of that chain. With the
        /// tokens that crossed (at most 20) and their totals. PUBLIC.
        /// Null: relay holds no such channel.
        async fn network(
            &self,
            chain: String,
            channel: Option<String>,
        ) -> async_graphql::Result<Option<NetworkSeen>> {
            let id = chain_of(&chain)?;
            let asked = match channel {
                Some(channel) => Some(chain_of(&channel)?),
                None => None,
            };
            let Some(row) = relay::Wrapper::call()
                .endorsed(id.into())
                .or(asked.map(Into::into))
                .and_then(|channel| relay::Wrapper::call().channel(channel))
                .filter(|row| row.chain == id)
            else {
                return Ok(None);
            };
            Ok(Some(NetworkSeen {
                chain: hex(&row.chain[..]),
                channel: hex(&row.channel[..]),
                name: row.name.clone(),
                name_time: row.nameTime.to_string(),
                endorsed: row.endorsed,
                any_one_producer: row.anyOneProducer,
                changes: row.changes,
                tokens: TotalsTable::with_service(bridge::SERVICE)
                    .get_index_pk()
                    .range((row.chain, 0u32)..=(row.chain, u32::MAX))
                    .take(20)
                    .map(|totals| {
                        let home = table()
                            .get_index_pk()
                            .get(&totals.token)
                            .filter(|home| home.homeChain == row.chain);
                        let heard = home.as_ref().and_then(|_| {
                            bridge::tables::HeardTable::with_service(bridge::SERVICE)
                                .get_index_pk()
                                .get(&totals.token)
                        });
                        let standing = match &home {
                            Some(_) => tokens::Wrapper::call()
                                .getToken(totals.token)
                                .map(|token| {
                                    let pool = tokens::Wrapper::call().getEscrow(
                                        totals.token,
                                        bridge::chain::address(&bridge_core::pool(
                                            bridge::SERVICE.value,
                                        )),
                                    );
                                    bridge_core::wrapped_supply(
                                        token.issued,
                                        token.retired,
                                        pool.amount.value,
                                    )
                                })
                                .unwrap_or(0),
                            None => {
                                tokens::Wrapper::call()
                                    .getEscrow(
                                        totals.token,
                                        bridge::chain::address(&bridge_core::vault(
                                            bridge::SERVICE.value,
                                            &row.chain,
                                        )),
                                    )
                                    .amount
                                    .value
                            }
                        };
                        NetworkToken {
                            token: totals.token,
                            wrapped: home.is_some(),
                            home_token: home.as_ref().map_or(0, |home| home.homeToken),
                            home_name: name_shown(heard.as_ref().map_or(0, |heard| heard.homeName)),
                            home_issuer: heard
                                .filter(|heard| heard.homeIssuer.value != 0)
                                .map(|heard| heard.homeIssuer.to_string())
                                .unwrap_or_default(),
                            standing: standing.to_string(),
                            totals: token_totals(&totals),
                        }
                    })
                    .collect(),
            }))
        }

        /// WHAT HAS CROSSED BETWEEN THIS CHAIN AND `chain` (hex), by
        /// token: transfers and amounts each way, since the first and on
        /// the day of the last. PUBLIC: totals, and nothing of who. At
        /// most 100 tokens, by their number here.
        async fn totals(&self, chain: String) -> async_graphql::Result<Vec<TokenTotals>> {
            let chain = chain_of(&chain)?;
            Ok(TotalsTable::with_service(bridge::SERVICE)
                .get_index_pk()
                .range((chain.into(), 0u32)..=(chain.into(), u32::MAX))
                .take(100)
                .map(|row| token_totals(&row))
                .collect())
        }

        /// How many changes of that chain's producers this chain has
        /// followed on that channel: where a proof handed over by the
        /// sending chain's page must start. Null: no such channel.
        async fn follows(&self, chain: String) -> async_graphql::Result<Option<u32>> {
            let Some(channel) = relay::Wrapper::call().endorsed(chain_of(&chain)?.into()) else {
                return Ok(None);
            };
            Ok(relay::Wrapper::call()
                .channel(channel)
                .map(|row| row.changes))
        }

        /// THE BODY OF A MESSAGE THE BRIDGE SENT (hex), by the chain it is
        /// for (hex) and its number (decimal text). Null: the bridge sent
        /// no such message, or this node no longer has its `sent` event
        /// (history, which a node may prune). The name and arguments are
        /// the ones every service that sends over relay answers, so that
        /// a carrier can ask any of them.
        async fn relay_body(
            &self,
            to_chain: String,
            seq: String,
        ) -> async_graphql::Result<Option<String>> {
            let to_chain = hex(&chain_of(&to_chain)?);
            let seq: u64 = seq
                .parse()
                .map_err(|_| async_graphql::Error::new("a number is decimal text"))?;
            let query =
                "SELECT * FROM \"history.bridge.sent\" WHERE CAST(seq AS TEXT) = ?".to_string();
            let reply = psibase::services::r_events::Wrapper::call()
                .sqlQuery(query, vec![seq.to_string().into()]);
            let rows: Vec<serde_json::Value> =
                serde_json::from_slice(&reply).map_err(|_| "the history's answer is not JSON")?;
            Ok(rows
                .iter()
                .find(|row| digits(&row["toChain"]).to_lowercase() == to_chain)
                .map(|row| digits(&row["body"]).to_lowercase()))
        }

        /// The transfers of this chain that were voided where they were
        /// for, by the notices received: on one channel (hex) from number
        /// `first` on, or (no channel named) on every channel; the lowest
        /// first, at most 50. `refund(channel, seq, body)` gives one back.
        async fn voided(
            &self,
            channel: Option<String>,
            first: Option<String>,
        ) -> async_graphql::Result<Vec<VoidSeen>> {
            let first: u64 = first
                .map_or(Ok(0), |text| text.parse())
                .map_err(|_| async_graphql::Error::new("a number is decimal text"))?;
            let (from, to) = match channel {
                Some(channel) => {
                    let channel = chain_of(&channel).map_err(|_| {
                        async_graphql::Error::new("a channel id is 32 bytes of hex")
                    })?;
                    ((channel.into(), first), (channel.into(), u64::MAX))
                }
                None => (([0u8; 32].into(), 0), ([0xffu8; 32].into(), u64::MAX)),
            };
            Ok(VoidedTable::with_service(bridge::SERVICE)
                .get_index_pk()
                .range(from..=to)
                .take(MAX_ROWS)
                .map(|row| VoidSeen {
                    channel: hex(&row.channel[..]),
                    to_chain: hex(&row.chain[..]),
                    seq: row.seq.to_string(),
                    body_hash: hex(&row.bodyHash[..]),
                    refunded: row.paid,
                })
                .collect())
        }

        /// WHAT `receive` WOULD DO NOW with a message from `fromService`
        /// on chain `fromChain` (hex id) whose body is `body` (hex): the
        /// rules' own reads, and nothing moved. And what the body says.
        /// It says nothing of the record: whether it is proven, has
        /// expired or was processed is relay's to answer.
        async fn judged(
            &self,
            from_chain: String,
            from_service: AccountNumber,
            body: String,
        ) -> async_graphql::Result<Judged> {
            let from = chain_of(&from_chain)?;
            let bytes = unhex(&body, 2048)
                .ok_or_else(|| async_graphql::Error::new("a body is hex, at most 2048 bytes"))?;
            let (would, reason) = would(&from, from_service, &bytes);
            let why = if reason == 0 {
                String::new()
            } else {
                bridge_core::reason::words(reason).to_string()
            };
            Ok(Judged {
                would: would.to_string(),
                reason,
                why,
                said: said(&bytes),
            })
        }

        /// Whether deposits of a token are open at the bridge: `open` was
        /// called for a token of this chain, or it is a wrapped token.
        /// (The bridge's offer of deposits in the token service.) What a
        /// sender asks before the first send of a token: where it is
        /// false, `open(token)` goes first in the same transaction.
        async fn opened(&self, token: u32) -> bool {
            tokens::Wrapper::call()
                .getOffer(
                    token,
                    bridge::SERVICE,
                    tokens::Kind(bridge_core::KIND_DEPOSIT),
                )
                .is_some()
        }

        /// Whether this chain's producers have endorsed a channel for a
        /// chain (hex id): the bridge sends to no other chain, and
        /// accepts a message from no other.
        async fn endorsed(&self, chain: String) -> async_graphql::Result<bool> {
            Ok(relay::Wrapper::call()
                .endorsed(chain_of(&chain)?.into())
                .is_some())
        }

        /// What the bridge holds in `user`'s deposit of a token: put in
        /// and not yet sent, or arrived and not yet taken into the
        /// balance. In the token's smallest unit, as decimal text. The
        /// user only.
        async fn deposit(&self, user: AccountNumber, token: u32) -> async_graphql::Result<String> {
            self.own(user)?;
            let deposit = bridge_core::deposit(bridge::SERVICE.value, user.value);
            let held = tokens::Wrapper::call().getEscrow(token, bridge::chain::address(&deposit));
            Ok(held.amount.value.to_string())
        }

        /// WHAT the bridge holds for `user`, ONE PAGE of it: each token
        /// with something in the account's deposit, whoever sent it and
        /// from whatever device, in the order of the tokens' numbers:
        /// those after the token `after`, `first` rows at most. `first`
        /// is read by [`rows_asked`]: 100 where none is named and where
        /// more is named, 1 where 0 is named. The user only.
        ///
        /// A deposit is the token service's row, by (account, token, the
        /// bridge, kind 16), and the token service lists a trustee's rows
        /// to it by token, not by account. So this asks the token service
        /// about each token the bridge can hold anything of: the wrapped
        /// tokens here and the tokens of this chain opened to deposits
        /// (the bridge's own two tables, a row a token). One read a
        /// token; nothing is written for a transfer.
        ///
        /// ONE `deposits` FIELD ASKS ABOUT AT MOST 400 TOKENS
        /// (`MAX_SCAN`). It then answers the rows it found, which may be
        /// fewer than `first` or none, with `hasNextPage` true and
        /// `endCursor` the last token it settled: the next page goes on
        /// after it. (A request that names the field several times asks
        /// about that many for each.)
        async fn deposits(
            &self,
            user: AccountNumber,
            first: Option<u32>,
            after: Option<u32>,
        ) -> async_graphql::Result<HeldPage> {
            self.own(user)?;
            let first = rows_asked(first, MAX_PAGE);
            // (No token has a number after the highest.)
            let Some(from) = after.map_or(Some(0), |after| after.checked_add(1)) else {
                return Ok(HeldPage::default());
            };
            let deposit =
                bridge::chain::address(&bridge_core::deposit(bridge::SERVICE.value, user.value));
            // The two tables are read a row at a time, from the cursor
            // on, and no further than the page goes.
            let wrapped = table().get_index_pk();
            let opened = OpenedTable::with_service(bridge::SERVICE).get_index_pk();
            let tokens = in_order(
                wrapped.range(from..).map(|row| row.token),
                opened.range(from..).map(|row| row.token),
            );
            Ok(held_page(
                tokens,
                |token| {
                    tokens::Wrapper::call()
                        .getEscrow(token, deposit.clone())
                        .amount
                        .value
                },
                first,
                MAX_SCAN,
            ))
        }

        /// The transfers `user` sent from this chain, the newest first:
        /// at most `first` (and at most 100) of the stored `sent` events
        /// that name it as their sender. From the node's history, which a
        /// node may prune. The user only.
        async fn sent_by(
            &self,
            user: AccountNumber,
            first: u32,
        ) -> async_graphql::Result<Vec<SentTransfer>> {
            self.own(user)?;
            let limit = (first as usize).min(MAX_SENT);
            if limit == 0 {
                return Ok(Vec::new());
            }
            let query = format!("SELECT ROWID, * FROM \"history.bridge.sent\" WHERE sender = ? ORDER BY ROWID DESC LIMIT {limit}");
            let reply = psibase::services::r_events::Wrapper::call()
                .sqlQuery(query, vec![user.to_string().into()]);
            let rows: Vec<serde_json::Value> =
                serde_json::from_slice(&reply).map_err(|_| "the history's answer is not JSON")?;
            Ok(rows
                .iter()
                .map(|row| SentTransfer {
                    seq: digits(&row["seq"]),
                    to_chain: digits(&row["toChain"]).to_lowercase(),
                    token: digits(&row["token"]).parse().unwrap_or(0),
                    amount: digits(&row["amount"]),
                    receiver: digits(&row["receiver"]),
                    locked: truth(&row["locked"]),
                    body: digits(&row["body"]).to_lowercase(),
                })
                .collect())
        }
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        // An account's own rows are answered to that account, on this
        // service's own host, and not to a request another app's page
        // made through the node. Everything else is public: the other
        // chain's page reads it with no session here.
        let root = psibase::services::http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let user = (!crate::came_through_another_app(&request)
            && request.host.eq_ignore_ascii_case(&format!("bridge.{root}")))
        .then_some(user)
        .flatten();
        // The queries, then the site: the pages, the client plugin and the
        // terminal view are the folder `site` of this account's files in
        // the file store (`site-store = "files"` in ../service/Cargo.toml),
        // which an account with a server of its own names itself.
        serve_graphql(&request, Query { user }).or_else(|| psibase::serve_site(&request, "site"))
    }
}

/// The pages of `deposits` held to their rule, with no chain: the tokens
/// the bridge can hold and what an account has of each are given here.
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Every page of an account's deposits, each asked after the cursor
    /// of the one before, and how many tokens each asked about.
    fn pages(
        tokens: &[(u32, bool)],
        held: &BTreeMap<u32, u64>,
        first: usize,
        most: usize,
    ) -> Vec<(HeldPage, usize)> {
        let mut pages = Vec::new();
        let mut after: Option<u32> = None;
        loop {
            let mut asked = 0;
            let page = held_page(
                tokens
                    .iter()
                    .copied()
                    .filter(|(token, _)| after.map_or(true, |after| *token > after)),
                |token| {
                    asked += 1;
                    held.get(&token).copied().unwrap_or(0)
                },
                first,
                most,
            );
            let more = page.has_next_page;
            if more {
                assert!(
                    page.end_cursor > after,
                    "a page that says there is more goes on"
                );
            }
            after = page.end_cursor.or(after);
            pages.push((page, asked));
            assert!(pages.len() < 1000, "the pages never end");
            if !more {
                return pages;
            }
        }
    }

    fn rows(page: &HeldPage) -> Vec<u32> {
        page.rows.iter().map(|row| row.token).collect()
    }

    #[test]
    fn a_field_gives_its_most_rows_where_none_or_more_is_asked_and_one_where_none_is() {
        for most in [MAX_WRAPPED, MAX_PAGE] {
            // None named, and more than the most: the most.
            assert_eq!(rows_asked(None, most), most);
            assert_eq!(rows_asked(Some(most as u32 + 1), most), most);
            assert_eq!(rows_asked(Some(u32::MAX), most), most);
            // What was asked, up to the most.
            assert_eq!(rows_asked(Some(1), most), 1);
            assert_eq!(rows_asked(Some(7), most), 7);
            assert_eq!(rows_asked(Some(most as u32), most), most);
            // NO ROWS ASKED FOR IS ONE ROW, in both fields alike.
            assert_eq!(rows_asked(Some(0), most), 1);
        }
        // (A page of the wrapped tokens is a page of deposits and the
        // one row more that says there is a next.)
        assert_eq!(MAX_WRAPPED, MAX_PAGE + 1);
    }

    #[test]
    fn the_two_tables_are_read_as_one_list_in_the_order_of_the_tokens() {
        let listed: Vec<(u32, bool)> =
            in_order([3, 7, 12].into_iter(), [1, 7, 9, 40].into_iter()).collect();
        assert_eq!(
            listed,
            [
                (1, false),
                (3, true),
                (7, true),
                (9, false),
                (12, true),
                (40, false)
            ]
        );
        assert_eq!(in_order(std::iter::empty(), std::iter::empty()).count(), 0);
    }

    #[test]
    fn more_deposits_than_a_page_come_in_pages_with_no_gap_and_no_repeat() {
        let tokens: Vec<(u32, bool)> = (1..=250).map(|token| (token, token % 2 == 0)).collect();
        let held: BTreeMap<u32, u64> = (1..=250).map(|token| (token, token as u64 * 10)).collect();
        let pages = pages(&tokens, &held, MAX_PAGE, MAX_SCAN);
        assert_eq!(
            pages
                .iter()
                .map(|(page, _)| (page.rows.len(), page.has_next_page, page.end_cursor))
                .collect::<Vec<_>>(),
            [
                (100, true, Some(100)),
                (100, true, Some(200)),
                (50, false, Some(250))
            ]
        );
        let all: Vec<u32> = pages.iter().flat_map(|(page, _)| rows(page)).collect();
        assert_eq!(all, (1..=250).collect::<Vec<_>>());
        assert_eq!(
            pages[1].0.rows[0],
            Held {
                token: 101,
                amount: "1010".to_string(),
                wrapped: false
            }
        );
    }

    #[test]
    fn a_token_with_nothing_is_passed_over_and_the_last_page_says_so() {
        let tokens: Vec<(u32, bool)> = (1..=10).map(|token| (token, true)).collect();
        let held = BTreeMap::from([(2, 5), (5, 1), (9, 7)]);
        // Two rows a page: the third is found, so there is a next page,
        // and it starts with that row.
        let two = pages(&tokens, &held, 2, MAX_SCAN);
        assert_eq!(two.len(), 2);
        assert_eq!(
            (rows(&two[0].0), two[0].0.has_next_page),
            (vec![2, 5], true)
        );
        assert_eq!((rows(&two[1].0), two[1].0.has_next_page), (vec![9], false));
        // Three rows a page: every token after the third was asked
        // about, none holds anything, and no next page is promised.
        let three = pages(&tokens, &held, 3, MAX_SCAN);
        assert_eq!(three.len(), 1);
        assert_eq!(
            (rows(&three[0].0), three[0].0.has_next_page, three[0].1),
            (vec![2, 5, 9], false, 10)
        );
    }

    #[test]
    fn one_page_asks_about_so_many_tokens_and_the_next_goes_on_after_them() {
        // A thousand tokens the bridge can hold; this account has
        // something of one, far down the list.
        let tokens: Vec<(u32, bool)> = (1..=1000).map(|token| (token, false)).collect();
        let held = BTreeMap::from([(900, 3)]);
        let pages = pages(&tokens, &held, MAX_PAGE, MAX_SCAN);
        assert_eq!(
            pages
                .iter()
                .map(|(page, asked)| (rows(page), page.has_next_page, page.end_cursor, *asked))
                .collect::<Vec<_>>(),
            [
                (vec![], true, Some(400), 400),
                (vec![], true, Some(800), 400),
                (vec![900], false, Some(1000), 200)
            ]
        );
    }

    #[test]
    fn an_account_with_nothing_and_a_bridge_with_no_token_give_an_empty_last_page() {
        let none = pages(&[], &BTreeMap::new(), MAX_PAGE, MAX_SCAN);
        assert_eq!(none, [(HeldPage::default(), 0)]);
        let tokens: Vec<(u32, bool)> = (1..=5).map(|token| (token, true)).collect();
        let nothing = pages(&tokens, &BTreeMap::new(), MAX_PAGE, MAX_SCAN);
        assert_eq!(nothing.len(), 1);
        assert_eq!(
            (
                rows(&nothing[0].0),
                nothing[0].0.has_next_page,
                nothing[0].0.end_cursor
            ),
            (vec![], false, Some(5))
        );
    }
}
