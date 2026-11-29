use psibase::{
    services::tokens::{Quantity, Wrapper as Tokens},
    AccountNumber, ServiceWrapper, Table,
};

use super::vault::{debit_into_sub, pay_from_sub, RELAY_MEMO};
use super::{
    apply_hop_fee, emit_pair_activity, invert_hop_fee, relay_sub, ActivityKind, Connection,
};
use crate::math::try_swap_out;
use crate::tables::tables::ForwardOffer;
use crate::tables::tables::{Asset, TokenRelay, TokenRelayTable};

impl TokenRelay {
    /// Tokens in the pool's sub-account `{owner}/{asset_id}/{token_id}`. Zero
    /// when there is none.
    pub fn token_reserve(owner: AccountNumber, asset_id: u16, token_id: u32) -> Quantity {
        Tokens::call()
            .getSubBal(token_id, relay_sub(owner, asset_id, token_id))
            .unwrap_or_else(|| Quantity::new(0))
    }

    fn save(&self) {
        TokenRelayTable::read_write().put(self).unwrap();
    }

    pub fn get(owner: AccountNumber, asset_id: u16, token_id: u32) -> Option<Self> {
        TokenRelayTable::read()
            .get_index_pk()
            .get(&(owner, asset_id, token_id))
    }

    pub fn get_assert(owner: AccountNumber, asset_id: u16, token_id: u32) -> Self {
        Self::get(owner, asset_id, token_id).unwrap_or_else(|| {
            panic!("token relay not found: owner={owner}, asset_id={asset_id}, token_id={token_id}")
        })
    }

    fn pair_sub(&self) -> String {
        relay_sub(self.owner, self.asset_id, self.token_id)
    }

    fn held_tokens(&self) -> Quantity {
        Self::token_reserve(self.owner, self.asset_id, self.token_id)
    }

    /// Post a new pool. Pulls `reserve_tokens` from the shared credit into the
    /// pair's sub-account. A second post of the same pair is rejected: one
    /// owner, one pool.
    pub fn post(
        owner: AccountNumber,
        asset_id: u16,
        token_id: u32,
        reserve_favor: Quantity,
        reserve_tokens: Quantity,
    ) {
        assert!(reserve_favor.value > 0, "relay reserve must be positive");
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
        debit_into_sub(
            owner,
            token_id,
            relay_sub(owner, asset_id, token_id),
            reserve_tokens,
            RELAY_MEMO,
        );
        Self {
            owner,
            asset_id,
            token_id,
            reserve_favor,
        }
        .save();
    }

    /// Return whatever tokens are still in the pair, then erase the row.
    pub fn remove(&self) {
        let left = self.held_tokens();
        if left.value > 0 {
            pay_from_sub(self.pair_sub(), self.owner, self.token_id, left, RELAY_MEMO);
        }
        TokenRelayTable::read_write().erase(&(self.owner, self.asset_id, self.token_id));
    }

    /// Favor a taker owes for drawing `face` from the owner's pool, once the
    /// owner's live global forward is grossed on. The curve prices `face`; the
    /// forward is on top. With no live forward it is `face`. A direct path pay
    /// does not call this.
    pub fn owed_with_forward(owner: AccountNumber, asset_id: u16, face: Quantity) -> Quantity {
        let Some(fwd) = ForwardOffer::get(owner, ForwardOffer::GLOBAL, asset_id) else {
            return face;
        };
        if !fwd.is_live() {
            return face;
        }
        invert_hop_fee(face, fwd.fee_fixed, fwd.fee_percent)
    }

    /// Favor the owner owes a taker who sells into the pool, after the same
    /// forward is taken off `face`. The curve still prices `face`.
    pub fn owed_after_forward(owner: AccountNumber, asset_id: u16, face: Quantity) -> Quantity {
        let Some(fwd) = ForwardOffer::get(owner, ForwardOffer::GLOBAL, asset_id) else {
            return face;
        };
        if !fwd.is_live() {
            return face;
        }
        apply_hop_fee(face, fwd.fee_fixed, fwd.fee_percent)
    }

    /// `owed` is the Favor this call books before netting. A claim it unwinds counts.
    pub fn assert_max_owed(owed: Quantity, max_owed: Quantity) {
        assert!(owed.value <= max_owed.value, "relay favor above max_owed");
    }

    /// Favor in, tokens out. No curve fee. Returns the tokens out; does not
    /// move them.
    pub fn swap_favor_in(&mut self, amount_favor: Quantity) -> Quantity {
        let tokens = self.held_tokens();
        let out = try_swap_out(
            self.reserve_favor.value,
            tokens.value,
            amount_favor.value,
            0,
        )
        .expect("relay swap produced nothing");
        self.reserve_favor = Quantity::new(
            self.reserve_favor
                .value
                .checked_add(amount_favor.value)
                .expect("relay reserve overflow"),
        );
        self.save();
        Quantity::new(out)
    }

    /// Tokens in, Favor out. No curve fee. Does not move tokens or change the
    /// reserve; follow it with [`Self::release_favor`].
    pub fn quote_favor_out(&self, amount_tokens: Quantity) -> Quantity {
        let tokens = self.held_tokens();
        let out = try_swap_out(
            tokens.value,
            self.reserve_favor.value,
            amount_tokens.value,
            0,
        )
        .expect("relay swap produced nothing");
        Quantity::new(out)
    }

    /// Take `amount_out` of Favor off the virtual reserve, after a swap that
    /// [`Self::quote_favor_out`] priced.
    pub fn release_favor(&mut self, amount_out: Quantity) {
        assert!(
            amount_out.value < self.reserve_favor.value,
            "relay favor reserve exceeded"
        );
        self.reserve_favor = self.reserve_favor - amount_out;
        self.save();
    }

    fn pay_tokens(&self, to: AccountNumber, amount: Quantity) {
        if amount.value == 0 {
            return;
        }
        pay_from_sub(self.pair_sub(), to, self.token_id, amount, RELAY_MEMO);
    }

    /// Path already drew `amount_favor` on `owner`. Pay the curve's tokens to `recipient`.
    pub fn pay_tokens_for_favor(
        owner: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_favor: Quantity,
        recipient: AccountNumber,
        min_tokens: Quantity,
    ) -> Quantity {
        let mut relay = Self::get_assert(owner, asset_id, token_id);
        let tokens_out = relay.swap_favor_in(amount_favor);
        assert!(
            tokens_out.value >= min_tokens.value,
            "relay tokens below min_tokens"
        );
        relay.pay_tokens(recipient, tokens_out);
        // The path already recorded the Favor draw. Recipient holds tokens,
        // not a claim on `owner`, so this is not another liability row.
        tokens_out
    }

    /// Taker draws `amount_favor` on the owner and receives tokens from the pair.
    ///
    /// The curve prices the face. A live global forward grosses it into the
    /// Favor booked on the taker. `max_owed` caps that amount before netting.
    pub fn relay_out(
        owner: AccountNumber,
        taker: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_favor: Quantity,
        min_tokens: Quantity,
        max_owed: Quantity,
    ) -> Quantity {
        assert!(taker != owner, "cannot swap with self");
        assert!(amount_favor.value > 0, "relay amount must be positive");
        // The owner can replace the forward before inclusion. Check the cap
        // before the curve or the claim moves.
        let owed = Self::owed_with_forward(owner, asset_id, amount_favor);
        Self::assert_max_owed(owed, max_owed);
        let mut relay = Self::get_assert(owner, asset_id, token_id);
        let tokens_out = relay.swap_favor_in(amount_favor);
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

    /// Taker sells tokens into the owner's pair. Owner owes the taker Favor.
    ///
    /// The taker signs, so the tokens come straight from the credit they gave
    /// Favor (`tokens.credit` first), the same way a pool is funded. They do
    /// not need to be in the cash vault, which is for orders other people take
    /// while the poster is away.
    pub fn relay_in(
        owner: AccountNumber,
        taker: AccountNumber,
        asset_id: u16,
        token_id: u32,
        amount_tokens: Quantity,
        min_favor: Quantity,
    ) -> Quantity {
        assert!(taker != owner, "cannot swap with self");
        assert!(amount_tokens.value > 0, "relay amount must be positive");
        let mut relay = Self::get_assert(owner, asset_id, token_id);
        let favor = relay.quote_favor_out(amount_tokens);
        let owed = Self::owed_after_forward(owner, asset_id, favor);
        assert!(owed.value >= min_favor.value, "relay favor below min_favor");
        debit_into_sub(taker, token_id, relay.pair_sub(), amount_tokens, RELAY_MEMO);
        // The reserve moves by the curve. The forward keeps the rest.
        relay.release_favor(favor);
        let netted = Connection::get_live(taker, owner, asset_id).deposit(owed);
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
