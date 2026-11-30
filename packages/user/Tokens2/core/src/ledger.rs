//! What the rules need: the service's own tables, a few questions to other
//! services, and somewhere to put events. On chain this is the database
//! and calls to `accounts`, `nft`, `sites` and a token's policy; in tests
//! it is a few maps.
//!
//! Absent means zero. A balance, a pending amount and an amount
//! held that are not stored are 0, and storing 0 removes the row
//! (except a balance whose owner asked to keep empty rows). No query and
//! no event shows whether a row exists.

use crate::events::{Audience, Event};
use crate::{Account, Amount, Hash, Nid, Tid};

/// The one row of service-wide settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Config {
    /// The number of the newest token; 0 before any exists.
    pub last_token: Tid,
    /// The token the network charges in; 0 until set.
    pub sys_token: Tid,
}

/// A token. Everything here is public.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub id: Tid,
    /// Decimal places shown; amounts are stored as integers.
    pub precision: u8,
    /// `token_flag` bits.
    pub flags: u8,
    /// Whoever owns this NFT owns the token.
    pub nft: Nid,
    /// Ever minted, ever destroyed (burned or recalled), and the most
    /// that may ever be minted. In circulation: `issued - burned`.
    pub issued: Amount,
    pub burned: Amount,
    pub max_issued: Amount,
    /// The service asked before the hooked actions; 0 for none.
    pub policy: Account,
    /// `hook` bits: which actions ask, and whether it may override.
    pub hooks: u32,
}

/// An action about to happen, as its token's policy is told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookCall {
    /// Which action: exactly one `hook` action bit.
    pub hook: u32,
    pub token: Tid,
    /// Who sent the action.
    pub sender: Account,
    /// The other account of the action, or 0: the receiver of a credit,
    /// the creditor of a debit, the account recalled from, the account
    /// tokens are held for.
    pub other: Account,
    pub amount: Amount,
    /// The memo; empty for holding and releasing.
    pub text: String,
}

/// A policy's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookResult {
    /// Do the action as usual.
    Continue = 0,
    /// Refuse the action.
    Abort = 1,
    /// Do nothing more: the policy has done what it wanted done, through
    /// the policy-only actions. Needs the override capability.
    Skip = 2,
}

/// The kinds of image an icon may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconType {
    Png = 0,
    Jpeg = 1,
    Webp = 2,
}

impl IconType {
    pub fn from_u8(v: u8) -> Option<IconType> {
        match v {
            0 => Some(IconType::Png),
            1 => Some(IconType::Jpeg),
            2 => Some(IconType::Webp),
            _ => None,
        }
    }
    pub const fn mime(self) -> &'static str {
        match self {
            IconType::Png => "image/png",
            IconType::Jpeg => "image/jpeg",
            IconType::Webp => "image/webp",
        }
    }
}

pub trait Ledger {
    // The service's tables.
    fn config(&self) -> Config;
    fn set_config(&mut self, config: &Config);
    fn token(&self, id: Tid) -> Option<Token>;
    fn set_token(&mut self, token: &Token);
    fn icon(&self, token: Tid) -> Option<Hash>;
    fn set_icon(&mut self, token: Tid, hash: Option<Hash>);
    /// `None`: no row, which is a balance of 0.
    fn balance(&self, account: Account, token: Tid) -> Option<Amount>;
    /// `None` removes the row.
    fn set_balance(&mut self, account: Account, token: Tid, amount: Option<Amount>);
    fn pending(&self, creditor: Account, debitor: Account, token: Tid) -> Amount;
    /// 0 removes the row.
    fn set_pending(&mut self, creditor: Account, debitor: Account, token: Tid, amount: Amount);
    fn user_flags(&self, account: Account) -> u8;
    /// 0 removes the row.
    fn set_user_flags(&mut self, account: Account, flags: u8);
    /// `None`: the account has no setting for this token and its
    /// settings for all tokens apply.
    fn bal_flags(&self, account: Account, token: Tid) -> Option<u8>;
    fn set_bal_flags(&mut self, account: Account, token: Tid, flags: Option<u8>);
    /// Whether the account has agreed to the token's terms. It is a
    /// fact, not a setting: once true it stays true.
    fn agreed(&self, account: Account, token: Tid) -> bool;
    fn set_agreed(&mut self, account: Account, token: Tid);
    /// What `custodian` holds for `account`: tokens the custodian
    /// controls and has set aside as owed to that account.
    fn held(&self, custodian: Account, account: Account, token: Tid) -> Amount;
    /// 0 removes the row.
    fn set_held(&mut self, custodian: Account, account: Account, token: Tid, amount: Amount);

    // Other services.
    fn account_exists(&self, account: Account) -> bool;
    fn nft_owner(&self, nft: Nid) -> Option<Account>;
    /// A new NFT, held by this service.
    fn nft_mint(&mut self) -> Nid;
    /// Offers an NFT this service holds to `to`.
    fn nft_credit(&mut self, nft: Nid, to: Account, token: Tid);
    /// The size of the stored file with this hash, if there is one.
    fn file_size(&self, hash: &Hash) -> Option<u32>;
    /// Names the file `/icon/<token>` on this service's own site, which
    /// keeps it stored whatever its uploader does.
    fn link_icon(&mut self, token: Tid, kind: IconType, hash: &Hash);
    fn unlink_icon(&mut self, token: Tid);
    /// Asks a policy which actions of this token it wants to be asked
    /// about, and whether it overrides.
    fn policy_hooks(&mut self, policy: Account, token: Tid) -> u32;
    /// Asks a policy about an action.
    fn call_policy(&mut self, policy: Account, call: &HookCall) -> HookResult;

    /// Emits an event to its readers.
    fn emit(&mut self, audience: Audience, event: Event);
}

/// One account's rows, for the query that starts a view. Every list is
/// one account's and is bounded by what that account holds.
pub trait LedgerRead: Ledger {
    fn balances_of(&self, account: Account) -> Vec<(Tid, Amount)>;
    /// Pending amounts the account is either side of.
    fn pending_of(&self, account: Account) -> Vec<(Account, Account, Tid, Amount)>;
    fn bal_flags_of(&self, account: Account) -> Vec<(Tid, u8)>;
    /// The tokens whose terms the account has agreed to.
    fn agreed_of(&self, account: Account) -> Vec<Tid>;
    /// Amounts held that the account is either side of: what it holds
    /// for others, and what others hold for it. (custodian, account,
    /// token, amount)
    fn held_of(&self, account: Account) -> Vec<(Account, Account, Tid, Amount)>;
}
