use psibase::{
    services::tokens::{Quantity, Wrapper as Tokens},
    AccountNumber, ServiceWrapper,
};

use super::helpers::checked_pool_fee;
use super::vault::{debit_into_pool, pay_from_sub, RELAY_MEMO};
use super::{
    apply_hop_fee, emit_pair_activity, invert_hop_fee, relay_sub, ActivityKind, Connection, Row,
};
use crate::math::{move_curve, priced_input};
use crate::tables::tables::{Asset, ForwardOffer, TokenRelay, TokenSellLeg};

enum Sale {
    /// The seller accepts one named owner's IOU, or spends it on a sealed route.
    Deposit { min_tally: Quantity },
    /// Automatic allocation across owners must fit the seller's live lines.
    Split,
}

impl TokenRelay {
    /// Tokens in the pool's sub-account `{owner}/{asset_id}/{token_id}`. Zero
    /// when there is none.
    pub fn token_reserve(owner: AccountNumber, asset_id: u16, token_id: u32) -> Quantity {
        Tokens::call()
            .getSubBal(token_id, relay_sub(owner, asset_id, token_id))
            .unwrap_or_else(|| Quantity::new(0))
    }

    pub fn get(owner: AccountNumber, asset_id: u16, token_id: u32) -> Option<Self> {
        Self::by_pk(&(owner, asset_id, token_id))
    }

    pub fn get_assert(owner: AccountNumber, asset_id: u16, token_id: u32) -> Self {
        Self::get(owner, asset_id, token_id).unwrap_or_else(|| {
            panic!("token relay not found: owner={owner}, asset_id={asset_id}, token_id={token_id}")
        })
    }

    pub fn set_fee(mut self, fee_ppm: u32) {
        self.fee_ppm = checked_pool_fee(fee_ppm);
        self.save();
    }

    pub(super) fn pair_sub(&self) -> String {
        relay_sub(self.owner, self.asset_id, self.token_id)
    }

    fn held_tokens(&self) -> Quantity {
        Self::token_reserve(self.owner, self.asset_id, self.token_id)
    }

    /// Fund the owner's pool for this pair from their credit to Tally.
    pub fn post(
        owner: AccountNumber,
        asset_id: u16,
        token_id: u32,
        reserve_tally: Quantity,
        reserve_tokens: Quantity,
        fee_ppm: u32,
    ) {
        assert!(reserve_tally.value > 0, "relay reserve must be positive");
        assert!(
            reserve_tokens.value > 0,
            "relay token reserve must be positive"
        );
        Asset::get_assert(asset_id);
        Tokens::call().getToken(token_id);
        assert!(
            Self::get(owner, asset_id, token_id).is_none(),
            "relay already posted for this pair"
        );

        let pool = Self {
            owner,
            asset_id,
            token_id,
            reserve_tally,
            fee_ppm: checked_pool_fee(fee_ppm),
        };
        debit_into_pool(owner, &pool, reserve_tokens, reserve_tokens);
        pool.save();
    }

    /// Return the live token reserve to the owner without changing any claims.
    pub fn remove(&self) {
        self.pay_tokens(self.owner, self.held_tokens());
        self.erase();
    }

    /// Tally a taker owes for drawing `face` from the owner's pool, once the
    /// owner's live global forward is grossed on. `face` includes the pool
    /// fee; the forward is on top. A direct path pay does not call this.
    pub fn owed_with_forward(owner: AccountNumber, asset_id: u16, face: Quantity) -> Quantity {
        let Some(fwd) = ForwardOffer::get(owner, ForwardOffer::GLOBAL, asset_id) else {
            return face;
        };
        if !fwd.is_live() {
            return face;
        }
        invert_hop_fee(face, fwd.fee_fixed, fwd.fee_ppm)
    }

    /// Tally the owner owes a taker who sells into the pool, after the same
    /// forward is taken off `face`, the output of the curve.
    pub fn owed_after_forward(owner: AccountNumber, asset_id: u16, face: Quantity) -> Quantity {
        let Some(fwd) = Self::live_forward(owner, asset_id) else {
            return face;
        };
        apply_hop_fee(face, fwd.fee_fixed, fwd.fee_ppm)
    }

    /// The owner's live global forward on `asset_id`, if any.
    pub fn live_forward(owner: AccountNumber, asset_id: u16) -> Option<ForwardOffer> {
        ForwardOffer::get(owner, ForwardOffer::GLOBAL, asset_id).filter(|fwd| fwd.is_live())
    }

    /// [`Self::owed_with_forward`] for a quote: `None` where the swap itself
    /// would fail, so one pool that cannot be priced does not fail a quote
    /// that looks at several.
    pub fn try_owed_with_forward(
        owner: AccountNumber,
        asset_id: u16,
        face: Quantity,
    ) -> Option<Quantity> {
        match Self::live_forward(owner, asset_id) {
            None => Some(face),
            Some(fwd) => {
                crate::math::try_invert_hop_fee(face.value, fwd.fee_fixed.value, fwd.fee_ppm)
                    .map(Quantity::new)
            }
        }
    }

    /// [`Self::owed_after_forward`] for a quote: `None` where the forward
    /// would take the whole output and the swap would fail.
    pub fn try_owed_after_forward(
        owner: AccountNumber,
        asset_id: u16,
        face: Quantity,
    ) -> Option<Quantity> {
        match Self::live_forward(owner, asset_id) {
            None => Some(face),
            Some(fwd) => {
                crate::math::try_apply_hop_fee(face.value, fwd.fee_fixed.value, fwd.fee_ppm)
                    .map(Quantity::new)
            }
        }
    }

    /// `owed` is the Tally this call books before netting. A claim it unwinds counts.
    pub fn assert_max_owed(owed: Quantity, max_owed: Quantity) {
        assert!(owed.value <= max_owed.value, "relay tally above max_owed");
    }

    /// The owner's claim includes the fee; only the priced Tally enters the
    /// virtual reserve. The caller transfers the tokens.
    pub fn swap_tally_in(&mut self, amount_tally: Quantity) -> Quantity {
        let (out, reserve, _) = move_curve(
            self.reserve_tally.value,
            self.held_tokens().value,
            amount_tally.value,
            self.fee_ppm,
        )
        .unwrap_or_else(|| {
            let priced = priced_input(amount_tally.value, self.fee_ppm).unwrap_or(0);
            assert!(
                self.reserve_tally.value <= u64::MAX - priced,
                "relay reserve overflow"
            );
            panic!("relay swap produced nothing")
        });
        self.reserve_tally = Quantity::new(reserve);
        self.save();
        Quantity::new(out)
    }

    fn pay_tokens(&self, to: AccountNumber, amount: Quantity) {
        if amount.value == 0 {
            return;
        }
        pay_from_sub(self.pair_sub(), to, self.token_id, amount, RELAY_MEMO);
    }

    /// Path already drew `amount_tally` on `owner`. Pay the curve's tokens to `recipient`.
    pub fn pay_tokens_for_tally(
        owner: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tally: Quantity,
        recipient: AccountNumber,
        min_tokens: Quantity,
    ) -> Quantity {
        let mut relay = Self::get_assert(owner, asset_id, token_id);
        let tokens_out = relay.swap_tally_in(amount_tally);
        assert!(
            tokens_out.value >= min_tokens.value,
            "relay tokens below min_tokens"
        );
        relay.pay_tokens(recipient, tokens_out);
        // The path already recorded the Tally draw. Recipient holds tokens,
        // not a claim on `owner`, so this is not another liability row.
        tokens_out
    }

    /// Taker draws `amount_tally` on the owner and receives tokens from the pair.
    ///
    /// A live global forward grosses the pool input into the Tally booked
    /// on the taker. `max_owed` caps that amount before netting.
    pub fn relay_out(
        owner: AccountNumber,
        taker: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tally: Quantity,
        min_tokens: Quantity,
        max_owed: Quantity,
    ) -> Quantity {
        assert!(taker != owner, "cannot swap with self");
        assert!(amount_tally.value > 0, "relay amount must be positive");
        // The owner can replace the forward before inclusion. Check the cap
        // before the curve or the claim moves.
        let owed = Self::owed_with_forward(owner, asset_id, amount_tally);
        Self::assert_max_owed(owed, max_owed);
        let mut relay = Self::get_assert(owner, asset_id, token_id);
        let tokens_out = relay.swap_tally_in(amount_tally);
        assert!(
            tokens_out.value >= min_tokens.value,
            "relay tokens below min_tokens"
        );
        let netted = Connection::get_live(owner, taker, asset_id).apply_draw(owed);
        relay.pay_tokens(taker, tokens_out);
        emit_pair_activity(
            taker,
            owner,
            taker,
            asset_id,
            ActivityKind::RelayOut,
            owed,
            netted,
            asset_id,
            0,
            "",
        );
        tokens_out
    }

    /// Taker sells tokens into the owner's pair. Owner owes the taker Tally.
    ///
    /// The taker signs, so the tokens come straight from the credit they gave
    /// Tally (`tokens.credit` first), the same way a pool is funded. They do
    /// not need to be in the cash vault, which is for orders other people take
    /// while the poster is away.
    pub fn relay_in(
        owner: AccountNumber,
        taker: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tokens: Quantity,
        min_tally: Quantity,
    ) -> Quantity {
        assert!(taker != owner, "cannot swap with self");
        assert!(amount_tokens.value > 0, "relay amount must be positive");
        Self::get_assert(owner, asset_id, token_id).sell(
            taker,
            amount_tokens,
            Sale::Deposit { min_tally },
        )
    }

    pub fn split_in(
        taker: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tokens: Quantity,
        legs: &[TokenSellLeg],
        min_tally: Quantity,
    ) {
        assert!(
            (2..=crate::split::MAX_LEGS).contains(&legs.len()),
            "invalid number of split pools"
        );
        let mut total = 0u64;
        for (i, leg) in legs.iter().enumerate() {
            assert!(leg.tokens.value > 0, "split amount must be positive");
            assert!(leg.owner != taker, "cannot swap with self");
            assert!(
                !legs[..i].iter().any(|prev| prev.owner == leg.owner),
                "duplicate split pool"
            );
            total = total
                .checked_add(leg.tokens.value)
                .expect("split token total overflow");
        }
        assert_eq!(total, amount_tokens.value, "split token total mismatch");

        let mut received = 0u64;
        for leg in legs {
            let relay =
                Self::get(leg.owner, asset_id, token_id).expect("split pool no longer available");
            let owed = relay.sell(taker, leg.tokens, Sale::Split);
            received = received
                .checked_add(owed.value)
                .expect("split tally total overflow");
        }
        assert!(received >= min_tally.value, "split tally below min_tally");
    }

    fn sell(mut self, taker: AccountNumber, amount_tokens: Quantity, sale: Sale) -> Quantity {
        let owner = self.owner;
        let asset_id = self.asset_id;
        let held = self.held_tokens().value;
        let (tally, reserve_tokens, reserve_tally) = move_curve(
            held,
            self.reserve_tally.value,
            amount_tokens.value,
            self.fee_ppm,
        )
        .expect("relay swap produced nothing");
        let owed = Self::owed_after_forward(owner, asset_id, Quantity::new(tally));
        let connection = Connection::get_live(taker, owner, asset_id);
        let netted = match sale {
            Sale::Deposit { min_tally } => {
                assert!(owed.value >= min_tally.value, "relay tally below min_tally");
                connection.deposit(owed)
            }
            Sale::Split => connection.apply_draw(owed),
        };
        debit_into_pool(
            taker,
            &self,
            amount_tokens,
            Quantity::new(reserve_tokens - held),
        );
        self.reserve_tally = Quantity::new(reserve_tally);
        self.save();
        emit_pair_activity(
            taker,
            taker,
            owner,
            asset_id,
            ActivityKind::RelayIn,
            owed,
            netted,
            asset_id,
            0,
            "",
        );
        owed
    }
}
