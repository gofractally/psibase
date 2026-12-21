use psibase::{services::token_types::Quantity, AccountNumber, TimePointSec};

use super::{assert_account_exists, expires_live, live_at, now, Connection, Row, GLOBAL};
use crate::math::PPM_SCALE;
use crate::tables::tables::{Asset, ForwardOffer, RoutingPolicy};

impl RoutingPolicy {
    fn load(account: AccountNumber, counterparty: AccountNumber, asset_id: u16) -> Self {
        Self::by_pk(&(account, counterparty, asset_id)).unwrap_or(Self {
            account,
            counterparty,
            asset_id,
            forwarding: None,
            netting: None,
        })
    }

    fn store(&self) {
        if self.forwarding.is_none() && self.netting.is_none() {
            self.erase();
        } else {
            self.save();
        }
    }

    pub fn set_netting(
        account: AccountNumber,
        counterparty: AccountNumber,
        asset_id: u16,
        allowed: Option<bool>,
    ) {
        Asset::get_assert(asset_id);
        if counterparty != GLOBAL {
            assert!(account != counterparty, "cannot settle with self");
            assert_account_exists(counterparty);
        }
        let mut policy = Self::load(account, counterparty, asset_id);
        policy.netting = allowed;
        policy.store();
    }

    fn allows_netting(account: AccountNumber, peer: AccountNumber, asset_id: u16) -> bool {
        Self::load(account, peer, asset_id)
            .netting
            .or_else(|| Self::load(account, GLOBAL, asset_id).netting)
            .unwrap_or(false)
    }

    /// Each party must allow the other, regardless of who owes whom.
    pub fn can_net(a: AccountNumber, b: AccountNumber, asset_id: u16) -> bool {
        Self::allows_netting(a, b, asset_id) && Self::allows_netting(b, a, asset_id)
    }
}

impl ForwardOffer {
    pub const GLOBAL: AccountNumber = GLOBAL;
    pub(crate) const NOT_FOUND: &'static str =
        "ForwardOffer not found (no specific or global forward for this asset)";

    pub(crate) fn get(
        poster: AccountNumber,
        next_hop: AccountNumber,
        asset_id: u16,
    ) -> Option<Self> {
        RoutingPolicy::load(poster, next_hop, asset_id).forwarding
    }

    pub fn is_live(&self) -> bool {
        expires_live(self.expires_at)
    }

    /// Live specific offer, else live global. Panics if neither is live.
    pub fn get_live(poster: AccountNumber, next_hop: AccountNumber, asset_id: u16) -> Self {
        Self::find_live(poster, next_hop, asset_id, now().ticks()).expect(Self::NOT_FOUND)
    }

    /// [`Self::get_live`] at `now`, without the panic. A test process cannot
    /// call another service for the block time, so tests pass it in.
    pub(crate) fn find_live(
        poster: AccountNumber,
        next_hop: AccountNumber,
        asset_id: u16,
        now: i64,
    ) -> Option<Self> {
        let live = |o: &Self| live_at(o.expires_at, now);
        let specific = Self::get(poster, next_hop, asset_id).filter(live);
        if specific.is_some() || next_hop == GLOBAL {
            return specific;
        }
        Self::get(poster, GLOBAL, asset_id).filter(live)
    }

    pub fn upsert(
        poster: AccountNumber,
        next_hop: AccountNumber,
        asset_id: u16,
        fee_fixed: Quantity,
        fee_ppm: u32,
        expires_at: TimePointSec,
        allow_unknown: bool,
    ) {
        assert!(fee_ppm < PPM_SCALE, "fee must be under 100%");
        Asset::get_assert(asset_id);
        if next_hop != GLOBAL {
            assert_account_exists(next_hop);
        }
        let mut policy = RoutingPolicy::load(poster, next_hop, asset_id);
        policy.forwarding = Some(Self {
            fee_fixed,
            fee_ppm,
            expires_at,
            allow_unknown,
        });
        policy.store();
    }

    pub fn remove(poster: AccountNumber, next_hop: AccountNumber, asset_id: u16) {
        let mut policy = RoutingPolicy::load(poster, next_hop, asset_id);
        policy.forwarding.take().expect("forward offer not found");
        policy.store();
    }

    /// The offer has already been selected and priced for this connection.
    /// A closed offer can still unwind a debt without opening new credit.
    pub(crate) fn path_draw(&self, conn: Connection, draw: Quantity, payer: AccountNumber) {
        if !self.allow_unknown && conn.new_draw(draw) > 0 {
            assert!(
                Connection::knows(conn.debtor, conn.creditor, conn.asset_id),
                "unknown counterparty (no credit line to them in any asset; set allow_unknown or post a 0-limit line)"
            );
        }
        conn.draw(draw, payer);
    }
}
