//! The bridge's queries (gofractally/psibase#2449; bridge.md
//! "Interface"). Public, with no session: the other chain's page reads
//! them. They say nothing of any account.
#![allow(non_snake_case)]

use bridge::tables::{VaultTable, WrappedTable};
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

#[psibase::service(name = "bridge+1")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::services::tokens;
    use psibase::*;

    struct Query;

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
    }

    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        serve_graphql(&request, Query)
    }
}
