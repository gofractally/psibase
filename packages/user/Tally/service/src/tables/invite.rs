use psibase::{
    get_sender,
    services::tokens::{Quantity, Wrapper as Tokens},
    AccountNumber, Memo, ServiceWrapper, Table,
};

use crate::tables::{
    emit_pair_activity,
    tables::{Asset, Pair, TallyInvite, TallyInviteTable},
    ActivityKind, Connection, Row,
};

impl TallyInvite {
    pub fn get(id: u32) -> Option<Self> {
        Self::by_pk(&id)
    }

    pub fn get_assert(id: u32) -> Self {
        Self::get(id).unwrap_or_else(|| panic!("tally invite {id} does not exist"))
    }

    pub fn list_by_inviter(inviter: AccountNumber) -> Vec<Self> {
        TallyInviteTable::read()
            .get_index_by_inviter()
            .range((inviter, 0)..=(inviter, u32::MAX))
            .collect()
    }

    /// The plugin prepays all links in one transaction. Debit the batch before
    /// returning any unused buffer, otherwise the first link refunds the rest.
    pub(super) fn fund_links(inviter: AccountNumber, count: usize) -> Quantity {
        let cost = psibase::services::invite::Wrapper::call().getInvCost(1);
        let total = cost
            .value
            .checked_mul(count as u64)
            .expect("invite cost overflow");
        Self::debit_then_credit(
            (inviter, "Invite fee".into()),
            (psibase::services::invite::SERVICE, Memo::empty()),
            total.into(),
        );
        cost
    }

    pub fn add(
        invite_id: u32,
        invite_payload: Vec<u8>,
        num_accounts: u16,
        asset_id: u16,
        amount: Quantity,
        deplete_on_debit: bool,
        deposit: Quantity,
    ) {
        assert!(
            Self::get(invite_id).is_none(),
            "tally invite {invite_id} already exists"
        );
        assert!(
            num_accounts == 1,
            "tally invites are single-use (num_accounts must be 1)"
        );
        assert!(
            amount.value > 0 || deposit.value > 0,
            "invite needs a credit line or a deposit"
        );
        // The claim hook books this. A failure there would block the claim, so
        // refuse anything the ledger could not hold now.
        assert!(
            i64::try_from(deposit.value).is_ok(),
            "invite deposit is too large"
        );
        Asset::get_assert(asset_id);

        let inviter = get_sender();
        let cost = Self::fund_links(inviter, 1);

        psibase::services::invite::Wrapper::call().createInvite(
            invite_id,
            invite_payload,
            num_accounts,
            true,
            cost,
        );

        let now = psibase::services::transact::Wrapper::call()
            .currentBlock()
            .time
            .seconds();
        Self {
            id: invite_id,
            inviter,
            asset_id,
            limit: amount,
            deplete_on_debit,
            created_at: now,
            claimed_by: None,
            deposit: (deposit.value > 0).then_some(deposit),
        }
        .save();
    }

    /// First successful claimee: extend a line if none exists, book the
    /// deposit if there is one, and record `claimed_by` so the inviter can
    /// nickname them. A second claimee is ignored, so the deposit is booked at
    /// most once. Inviter and unknown accounts do not consume the seat.
    ///
    /// The deposit is the inviter owing the claimee, the same book as the
    /// `deposit` action: the inviter's signature on `cr_invite` is the consent.
    /// It nets against anything the claimee already owes the inviter.
    ///
    /// Does not erase the row or call `invite.delInvite` (this runs from the
    /// accept hook; invite cannot reenter itself). The inviter can `rm_invite`
    /// later for a refund.
    pub fn accept(&self, accepter: AccountNumber) {
        if self.claimed_by.is_some() {
            return;
        }
        if accepter == self.inviter {
            return;
        }
        if !psibase::services::accounts::Wrapper::call().exists(accepter) {
            return;
        }
        if self.limit.value > 0 && Pair::line(self.inviter, accepter, self.asset_id).is_none() {
            Pair::set_line(
                self.inviter,
                accepter,
                self.asset_id,
                self.limit,
                self.deplete_on_debit,
            );
            // The hook sender is the invite service. The line is the inviter's.
            emit_pair_activity(
                self.inviter,
                self.inviter,
                accepter,
                self.asset_id,
                ActivityKind::CreditLine,
                self.limit,
                0.into(),
                self.asset_id,
                0,
                "",
            );
        }
        if let Some(deposit) = self.deposit.filter(|d| d.value > 0) {
            let netted =
                Connection::get_live(accepter, self.inviter, self.asset_id).deposit(deposit);
            // Same row a `deposit` action writes: the receiver is the actor.
            emit_pair_activity(
                self.inviter,
                accepter,
                self.inviter,
                self.asset_id,
                ActivityKind::Deposit,
                deposit,
                netted,
                self.asset_id,
                0,
                "Invite deposit",
            );
        }
        let mut row = self.clone();
        row.claimed_by = Some(accepter);
        row.save();
    }

    pub fn delete(&self) {
        assert_eq!(
            get_sender(),
            self.inviter,
            "only inviter can delete invites"
        );
        self.consume();
    }

    fn consume(&self) {
        Self::refund_link(self.inviter, self.id);
        self.erase();
    }

    pub(super) fn refund_link(inviter: AccountNumber, id: u32) {
        let refund = psibase::services::invite::Wrapper::call().delInvite(id);
        Self::debit_then_credit(
            (psibase::services::invite::SERVICE, Memo::empty()),
            (inviter, "Invite refund".into()),
            refund,
        );
    }

    fn debit_then_credit(from: (AccountNumber, Memo), to: (AccountNumber, Memo), amount: Quantity) {
        if amount.value == 0 {
            return;
        }
        let tokens = Tokens::call();
        let system_token = tokens
            .getSysToken()
            .expect("expected system token to pay invite fee")
            .id;
        tokens.debit(system_token, from.0, amount, from.1);
        tokens.credit(system_token, to.0, amount, to.1);
        tokens.reject(system_token, from.0, "Unused amount".into());
    }
}
