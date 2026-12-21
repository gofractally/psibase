// Pinkduck's first ledger. These rows are retained only for schema continuity.
// No live action, query or Row implementation should reference these types.
#[derive(Pack, Unpack, ToSchema)]
pub struct OldLine {
    pub limit: Quantity,
    pub deplete_on_debit: bool,
    pub remaining: Quantity,
    pub budget_started: Option<bool>,
}

#[table(name = "OldPairTable", index = 2)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldPair {
    pub low: AccountNumber,
    pub high: AccountNumber,
    pub asset_id: u16,
    pub balance: i64,
    pub low_line: Option<OldLine>,
    pub high_line: Option<OldLine>,
}
impl OldPair {
    #[primary_key]
    fn pk(&self) -> (AccountNumber, AccountNumber, u16) {
        (self.low, self.high, self.asset_id)
    }
    #[secondary_key(1)]
    fn by_high(&self) -> (AccountNumber, AccountNumber, u16) {
        (self.high, self.low, self.asset_id)
    }
}

#[derive(Pack, Unpack, ToSchema)]
pub struct OldForward {
    pub fee_fixed: Quantity,
    pub fee_percent: u32,
    pub expires_at: TimePointSec,
    pub allow_unknown: bool,
}
#[table(name = "OldRoutingPolicyTab", index = 1)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldPolicy {
    pub account: AccountNumber,
    pub counterparty: AccountNumber,
    pub asset_id: u16,
    pub forwarding: Option<OldForward>,
    pub netting: Option<bool>,
}
impl OldPolicy {
    #[primary_key]
    fn pk(&self) -> (AccountNumber, AccountNumber, u16) {
        (self.account, self.counterparty, self.asset_id)
    }
}

#[table(name = "OldFxOfferTab", index = 3)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldFx {
    pub poster: AccountNumber,
    pub from_asset: u16,
    pub to_asset: u16,
    pub poster_is_creditor: bool,
    pub fee_fixed: Quantity,
    pub fx_rate: u64,
    pub remaining: Quantity,
    pub expires_at: TimePointSec,
    pub rebook_only: bool,
}
impl OldFx {
    #[primary_key]
    fn pk(&self) -> (AccountNumber, u16, u16, bool) {
        (
            self.poster,
            self.from_asset,
            self.to_asset,
            self.poster_is_creditor,
        )
    }
}

#[table(name = "OldClaimOfferTab", index = 5)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldClaim {
    pub poster: AccountNumber,
    pub debtor: AccountNumber,
    pub asset_id: u16,
    pub side: u8,
    pub fee_fixed: Quantity,
    pub fee_percent: i32,
    pub remaining: Quantity,
    pub expires_at: TimePointSec,
}
impl OldClaim {
    #[primary_key]
    fn pk(&self) -> (AccountNumber, AccountNumber, u16, u8) {
        (self.poster, self.debtor, self.asset_id, self.side)
    }
}

#[table(name = "OldRequestTab", index = 6)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldRequest {
    #[primary_key]
    pub id: u32,
    pub kind: u8,
    pub poster: AccountNumber,
    pub counterparty: AccountNumber,
    pub asset_id: u16,
    pub amount: Quantity,
    pub remaining: Quantity,
    pub memo: Memo,
    pub expires_at: TimePointSec,
    pub created_at: TimePointSec,
}
impl OldRequest {
    #[secondary_key(1)]
    fn by_poster(&self) -> (AccountNumber, u32) {
        (self.poster, self.id)
    }
    #[secondary_key(2)]
    fn by_counterparty(&self) -> (AccountNumber, u32) {
        (self.counterparty, self.id)
    }
}

#[table(name = "OldCashQuoteTab", index = 7)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldCashQuote {
    pub poster: AccountNumber,
    pub asset_id: u16,
    pub token_id: u32,
    pub is_out: bool,
    pub fee_fixed: Quantity,
    pub fx_rate: u64,
    pub remaining: Quantity,
    pub expires_at: TimePointSec,
}
impl OldCashQuote {
    #[primary_key]
    fn pk(&self) -> (AccountNumber, u16, u32, bool) {
        (self.poster, self.asset_id, self.token_id, self.is_out)
    }
}

#[table(name = "OldInviteTable", index = 8)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldInvite {
    #[primary_key]
    pub id: u32,
    pub inviter: AccountNumber,
    pub asset_id: u16,
    pub limit: Quantity,
    pub deplete_on_debit: bool,
    pub created_at: TimePointSec,
    pub claimed_by: Option<AccountNumber>,
    pub deposit: Option<Quantity>,
}
impl OldInvite {
    #[secondary_key(1)]
    fn by_inviter(&self) -> (AccountNumber, u32) {
        (self.inviter, self.id)
    }
}

#[table(name = "OldBookAuthTab", index = 9)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldBookAuth {
    pub debtor: AccountNumber,
    pub creditor: AccountNumber,
    pub asset_id: u16,
    pub remaining: Quantity,
    pub expires_at: TimePointSec,
}
impl OldBookAuth {
    #[primary_key]
    fn pk(&self) -> (AccountNumber, AccountNumber, u16) {
        (self.debtor, self.creditor, self.asset_id)
    }
    #[secondary_key(1)]
    fn by_creditor(&self) -> (AccountNumber, AccountNumber, u16) {
        (self.creditor, self.debtor, self.asset_id)
    }
}

#[table(name = "OldPayAuthTab", index = 10)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldPayAuth {
    #[primary_key]
    pub id: u32,
    pub payer: AccountNumber,
    pub payee: AccountNumber,
    pub asset_id: u16,
    pub amount: Quantity,
    pub max_spend: Quantity,
    pub period_seconds: u32,
    pub next_due: TimePointSec,
    pub ends_at: TimePointSec,
}
impl OldPayAuth {
    #[secondary_key(1)]
    fn by_payer(&self) -> (AccountNumber, u32) {
        (self.payer, self.id)
    }
    #[secondary_key(2)]
    fn by_payee(&self) -> (AccountNumber, u32) {
        (self.payee, self.id)
    }
}

#[table(name = "OldTallyRelayTable", index = 11)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldRelay {
    pub owner: AccountNumber,
    pub asset_lo: u16,
    pub asset_hi: u16,
    pub reserve_lo: Quantity,
    pub reserve_hi: Quantity,
    pub fee_ppm: u32,
}
impl OldRelay {
    #[primary_key]
    fn pk(&self) -> (AccountNumber, u16, u16) {
        (self.owner, self.asset_lo, self.asset_hi)
    }
}

#[table(name = "OldRouteKeyTable", index = 13)]
#[derive(Pack, Unpack, ToSchema)]
pub struct OldRouteKey {
    #[primary_key]
    pub key: u8,
    pub epoch: u64,
    pub secret: Vec<u8>,
}
