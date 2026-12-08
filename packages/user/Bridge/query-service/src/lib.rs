//! The bridge's queries (gofractally/psibase#2449; bridge.md
//! "Interface"). Public, with no session: the other chain's page reads
//! them. They say nothing of any account.
#![allow(non_snake_case)]

use bridge::tables::{OpenedTable, VaultTable, WrappedTable};
use psibase::Table;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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

/// Where a wrapped token comes from.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct Home {
    /// The id of the token's home chain (hex).
    pub home_chain: String,
    /// The token's number there.
    pub home_token: u32,
    /// The wrapped token here.
    pub token: u32,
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

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request.headers.iter().any(|header| header.matches(VIA_HEADER))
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

#[psibase::service(name = "bridge+1")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::services::tokens;
    use psibase::*;

    /// `user`: who asks, where the request is the account's own (made on
    /// the bridge's own host, with its session). Only `deposit` and
    /// `sentBy` look at it; everything else is answered to anybody.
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

    #[Object]
    impl Query {
        /// The local token that stands for a token of another chain, if
        /// one has arrived. `homeChain`: that chain's id (hex).
        async fn wrapped(&self, home_chain: String, home_token: u32) -> async_graphql::Result<Option<u32>> {
            Ok(table().get_index_by_home().get(&(chain_of(&home_chain)?, home_token)).map(|row| row.token))
        }

        /// The home chain and token of a wrapped token; nothing for a
        /// token of this chain.
        async fn home(&self, local_token: u32) -> Option<Home> {
            table().get_index_pk().get(&local_token).map(|row| Home { home_chain: hex(&row.homeChain), home_token: row.homeToken, token: row.token })
        }

        /// Every wrapped token here.
        async fn wrapped_tokens(&self) -> Vec<Home> {
            table().get_index_pk().iter().map(|row| Home { home_chain: hex(&row.homeChain), home_token: row.homeToken, token: row.token }).collect()
        }

        /// What is locked of a token of this chain for another chain
        /// (hex id), in the token's smallest unit, as decimal text.
        async fn vault(&self, token: u32, chain: String) -> async_graphql::Result<String> {
            let chain = chain_of(&chain)?;
            // A chain whose id shares its first 16 bytes with the vault's
            // chain has no vault: nothing is locked for it.
            let tag = bridge_core::vault_tag(&chain);
            let row = VaultTable::with_service(bridge::SERVICE).get_index_pk().get(&((tag >> 64) as u64, tag as u64));
            if row.map(|row| row.chain) != Some(chain) {
                return Ok("0".into());
            }
            let vault = bridge_core::vault(bridge::SERVICE.value, &chain);
            // The token service answers a trustee's own query service.
            let held = tokens::Wrapper::call().getEscrow(token, bridge::chain::address(&vault));
            Ok(held.amount.value.to_string())
        }

        /// Whether deposits of a token are open at the bridge: `open` was
        /// called for a token of this chain, or it is a wrapped token.
        /// (The bridge's offer of deposits in the token service.) What a
        /// sender asks before the first send of a token: where it is
        /// false, `open(token)` goes first in the same transaction.
        async fn opened(&self, token: u32) -> bool {
            tokens::Wrapper::call().getOffer(token, bridge::SERVICE, bridge_core::KIND_DEPOSIT).is_some()
        }

        /// Whether this chain's producers have endorsed a channel for a
        /// chain (hex id): the bridge sends to no other chain, and
        /// accepts a message from no other.
        async fn endorsed(&self, chain: String) -> async_graphql::Result<bool> {
            Ok(relay::Wrapper::call().endorsed(chain_of(&chain)?).is_some())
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

        /// EVERYTHING the bridge holds for `user`: each token with
        /// something in the account's deposit, whoever sent it and from
        /// whatever device. The user only.
        ///
        /// A deposit is the token service's row, by (account, token, the
        /// bridge, kind 16), and the token service lists a trustee's rows
        /// to it by token, not by account. So this asks the token service
        /// about each token the bridge can hold anything of: the wrapped
        /// tokens here and the tokens of this chain opened to deposits
        /// (the bridge's own two tables, a row a token). One read a
        /// token; nothing is written for a transfer.
        async fn deposits(&self, user: AccountNumber) -> async_graphql::Result<Vec<Held>> {
            self.own(user)?;
            let deposit = bridge::chain::address(&bridge_core::deposit(bridge::SERVICE.value, user.value));
            let mut tokens: Vec<(u32, bool)> = table().get_index_pk().iter().map(|row| (row.token, true)).collect();
            let opened = OpenedTable::with_service(bridge::SERVICE);
            tokens.extend(opened.get_index_pk().iter().map(|row| (row.token, false)));
            let mut held = Vec::new();
            for (token, wrapped) in tokens {
                let amount = tokens::Wrapper::call().getEscrow(token, deposit.clone()).amount.value;
                if amount > 0 {
                    held.push(Held { token, amount: amount.to_string(), wrapped });
                }
            }
            held.sort_by_key(|row| row.token);
            Ok(held)
        }

        /// The transfers `user` sent from this chain, the newest first:
        /// at most `first` (and at most 100) of the stored `sent` events
        /// that name it as their sender. From the node's history, which a
        /// node may prune. The user only.
        async fn sent_by(&self, user: AccountNumber, first: u32) -> async_graphql::Result<Vec<SentTransfer>> {
            self.own(user)?;
            let limit = (first as usize).min(MAX_SENT);
            if limit == 0 {
                return Ok(Vec::new());
            }
            let query = format!("SELECT ROWID, * FROM \"history.bridge.sent\" WHERE sender = ? ORDER BY ROWID DESC LIMIT {limit}");
            let reply = psibase::services::r_events::Wrapper::call().sqlQuery(query, vec![user.to_string().into()]);
            let rows: Vec<serde_json::Value> = serde_json::from_slice(&reply).map_err(|_| "the history's answer is not JSON")?;
            Ok(rows
                .iter()
                .map(|row| SentTransfer {
                    seq: digits(&row["seq"]),
                    to_chain: digits(&row["toChain"]).to_lowercase(),
                    token: digits(&row["token"]).parse().unwrap_or(0),
                    amount: digits(&row["amount"]),
                    receiver: digits(&row["receiver"]),
                    locked: truth(&row["locked"]),
                })
                .collect())
        }
    }

    #[action]
    fn serveSys(request: HttpRequest, _socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        // An account's own rows are answered to that account, on this
        // service's own host, and not to a request another app's page
        // made through the node. Everything else is public: the other
        // chain's page reads it with no session here.
        let root = psibase::services::http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let user = (!crate::came_through_another_app(&request) && request.host.eq_ignore_ascii_case(&format!("bridge.{root}"))).then_some(user).flatten();
        serve_graphql(&request, Query { user })
    }
}
