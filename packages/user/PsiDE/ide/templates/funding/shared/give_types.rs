//! Authoritative, public ledger data. Monetary values use integer PSI base units.
use psibase::AccountNumber;

#[path = "give_read.rs"]
pub mod query;

pub const GIVE: AccountNumber = AccountNumber::new(psibase::account_raw!("give"));
pub const PSI: u32 = 1;
pub const ISSUER: AccountNumber = AccountNumber::new(psibase::account_raw!("psi"));
pub const PAGE: usize = 64;

/// The creator is always the beneficiary. There is no campaign escrow.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Campaign {
    pub id: u32,
    pub owner: AccountNumber,
    pub title: String,
    pub goal: u64,
    pub raised: u64,
    pub closed: bool,
}

/// One successful contribution. This appears publicly with the donor's account.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    psio::GraphqlObject,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Receipt {
    pub id: u32,
    pub campaign: u32,
    pub donor: AccountNumber,
    pub amount: u64,
}

/// Campaign events never duplicate immutable story bodies.
#[psibase::ui_events]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GiveUi {
    /// A confirmed summary can be inserted without reloading any other records.
    #[bit(0)]
    Created { campaign: crate::Campaign },
    #[bit(1)]
    Donated {
        receipt: crate::Receipt,
        raised: u64,
        closed: bool,
    },
    #[bit(2)]
    Closed { campaign: u32 },
}

// Read-only sentinel for pre-split ledgers. Table 0 is never reused.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct LegacyCampaign {
    pub id: u32,
    pub owner: AccountNumber,
    pub title: String,
    pub story: String,
    pub goal: u64,
    pub raised: u64,
    pub closed: bool,
}
