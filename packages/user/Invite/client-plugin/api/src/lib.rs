//! The interface of the invite service's client plugin (`invite`'s
//! `/client/client-plugin.wasm`).
//!
//! A GIFT INVITE is a link that makes one new account, which starts with
//! fuel and a welcome gift its inviter paid for. The inviter's good will
//! is put on record by the `favor` service when the account is made: a
//! record of good will, not a claim on anybody.
//!
//! All of it is for this app's own view (the page of `invite`), as the
//! signed-in account. The key of an invite never leaves the device but as
//! part of the link: the view makes it, hands it over here sealed, and
//! this plugin keeps the link's secret in a table of this device, so that
//! the link can be shown again while the invite is open.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "invite";

/// What making a gift invite takes, for the signed-in account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Quote {
    /// The network bills resources in a token: without that there is
    /// nothing to give, and no gift invite.
    pub available: bool,
    /// What the token is called, and its number of decimal places.
    pub label: String,
    pub precision: u8,
    /// What the network takes for the transaction that will make the
    /// account, beyond the fuel and the gift (never given back): a
    /// decimal, and the whole number of the smallest unit as digits.
    pub cost: String,
    pub cost_units: String,
    /// What the account has on deposit with the invite service now.
    pub deposit: String,
    pub deposit_units: String,
}

/// A gift invite the signed-in account made.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Invite {
    pub id: u32,
    /// The id as the link has it: `/i/<address>`.
    pub address: String,
    /// Decimals of the token `label`.
    pub fuel: String,
    pub gift: String,
    pub label: String,
    /// The favor on record once it is used: a decimal of `favor_symbol`.
    pub favor: String,
    pub favor_symbol: String,
    /// `open`, `used`, `expired`, `cancelled`.
    pub state: String,
    /// The account it made; empty while there is none.
    pub account: String,
    /// Seconds since 1970.
    pub expires: u32,
    /// It ran out, and what it held has not been taken back yet.
    pub reclaimable: bool,
    /// The secret of its link, if THIS DEVICE made it and it is open;
    /// empty otherwise (the link cannot be shown again then).
    pub secret: String,
}

/// What a command answered: a sentence to show.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Done {
    pub text: String,
    /// The block it was applied in; 0 where the host did not say.
    pub block: u32,
}

interface! {
    pub trait Api = "invite" {
        fn login(user: String, service: String, chain: String);

        /// What a gift invite takes now, and the account's deposit.
        fn quote() -> Quote;
        /// The gift invites the signed-in account made (at most 100), the newest first.
        fn invites() -> Vec<Invite>;
        /// Makes the gift invite `id` in ONE transaction this plugin
        /// opens: where the account's deposit with the invite service is
        /// short of `fuel + gift + cost`, the wallet is asked for the
        /// rest (its `request_payment`: the wallet decides, asks the
        /// person where it must, and adds its own transfer), and this
        /// plugin adds its own action.
        /// `fingerprint`: the SHA-256 of the invite key's public half (DER), 64 hex digits.
        /// `sealed`: the invite key, encrypted with the link's secret, as the chain keeps it.
        /// `secret`: the link's secret, kept on this device only.
        /// `fuel`, `gift`: decimals of the billing token.
        /// `back`: the path of the view that asks, where a person returns from the wallet.
        /// Fails with `needs-user` (the wallet's) while the person has
        /// not decided: ask again, the same, afterwards.
        fn create(id: u32, fingerprint: String, sealed: String, secret: String, fuel: String, gift: String, back: String) -> Done;
        /// Takes an open invite back: its link stops working, and the
        /// fuel and the gift go back to the account's deposit with the
        /// invite service.
        fn cancel(id: u32) -> Done;
        /// Takes back what an invite that ran out unused held: to the same deposit.
        fn reclaim(id: u32) -> Done;
    }
}
