//! What the queries return.

use async_graphql::SimpleObject;
use psibase::AccountNumber;
use serde::Deserialize;
use serde_aux::field_attributes::{deserialize_number_from_string, deserialize_string_from_number};
use tokens2_core::view::{TokenInfo, View};

fn name(account: u64) -> String {
    AccountNumber::new(account).to_string()
}

/// A token's public details. Amounts are the stored integers as digits.
#[derive(SimpleObject)]
pub struct Token {
    pub id: u32,
    pub precision: u8,
    /// `tokens2_core::token_flag` bits.
    pub flags: u8,
    /// Whoever holds this NFT owns the token.
    pub nft: u32,
    pub issued: String,
    pub burned: String,
    pub max_issued: String,
    /// The policy's account name; empty for none.
    pub policy: String,
    /// `tokens2_core::hook` bits.
    pub hooks: u32,
    /// Hex sha-256 of the icon, or null.
    pub icon_hash: Option<String>,
}

impl Token {
    pub fn new(id: u32, info: &TokenInfo) -> Token {
        Token {
            id,
            precision: info.precision,
            flags: info.flags,
            nft: info.nft,
            issued: info.issued.to_string(),
            burned: info.burned.to_string(),
            max_issued: info.max_issued.to_string(),
            policy: name(info.policy),
            hooks: info.hooks,
            icon_hash: info.icon.as_ref().map(|hash| psio::to_hex(hash)),
        }
    }
}

/// A token on its owner's page: the token's details, and whether the
/// account still has to accept its ownership.
#[derive(SimpleObject)]
pub struct OwnedToken {
    #[graphql(flatten)]
    pub token: Token,
    /// The token's NFT was sent to the account and is not yet accepted.
    pub ownership_pending: bool,
}

#[derive(SimpleObject)]
pub struct Balance {
    pub token_id: u32,
    pub amount: String,
}

#[derive(SimpleObject)]
pub struct Pending {
    pub creditor: String,
    pub debitor: String,
    pub token_id: u32,
    pub amount: String,
}

#[derive(SimpleObject)]
pub struct BalFlags {
    pub token_id: u32,
    pub flags: u8,
}

#[derive(SimpleObject)]
pub struct SubBalance {
    pub sub: String,
    pub token_id: u32,
    pub amount: String,
}

/// One reader's view of the ledger as of the end of `block`.
#[derive(SimpleObject)]
pub struct WalletSnapshot {
    pub block: u32,
    pub sys_token: u32,
    /// `tokens2_core::user_flag` bits.
    pub user_flags: u8,
    pub tokens: Vec<Token>,
    pub balances: Vec<Balance>,
    pub pending: Vec<Pending>,
    pub bal_flags: Vec<BalFlags>,
    pub subs: Vec<String>,
    pub sub_balances: Vec<SubBalance>,
}

impl WalletSnapshot {
    pub fn new(view: &View) -> WalletSnapshot {
        WalletSnapshot {
            block: view.block,
            sys_token: view.sys_token,
            user_flags: view.user_flags,
            tokens: view.tokens.iter().map(|(id, info)| Token::new(*id, info)).collect(),
            balances: view
                .balances
                .iter()
                .map(|(token, amount)| Balance { token_id: *token, amount: amount.to_string() })
                .collect(),
            pending: view
                .pending
                .iter()
                .map(|((creditor, debitor, token), amount)| Pending {
                    creditor: name(*creditor),
                    debitor: name(*debitor),
                    token_id: *token,
                    amount: amount.to_string(),
                })
                .collect(),
            bal_flags: view
                .bal_flags
                .iter()
                .map(|(token, flags)| BalFlags { token_id: *token, flags: *flags })
                .collect(),
            subs: view.subs.iter().cloned().collect(),
            sub_balances: view
                .sub_balances
                .iter()
                .map(|((sub, token), amount)| SubBalance {
                    sub: sub.clone(),
                    token_id: *token,
                    amount: amount.to_string(),
                })
                .collect(),
        }
    }
}

/// A stored `activity` event of the token service. `kind` is the number
/// of the event in `tokens2_core::events`; `b` may be the empty account.
#[derive(Deserialize, SimpleObject)]
pub struct Activity {
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub token_id: u32,
    #[serde(deserialize_with = "deserialize_number_from_string")]
    pub kind: u8,
    pub a: AccountNumber,
    pub b: AccountNumber,
    /// The stored integer, as digits.
    #[serde(deserialize_with = "deserialize_string_from_number")]
    pub amount: String,
    pub memo: String,
    pub sub: String,
}
