use psibase::{
    get_sender,
    services::{
        invite,
        token_types::Quantity,
        tokens::{Address, Terms, Wrapper as Tokens},
        virtual_server,
    },
    AccountNumber, ServiceWrapper, Table,
};

use crate::tables::{
    emit_pair_activity,
    tables::{Asset, Pair, TallyInvite, TallyInviteTable},
    ActivityKind, Connection, Row,
};

use super::vault::{funding, pay, transfer, INVITE_FUNDING};

fn billing_token() -> u32 {
    virtual_server::Wrapper::call()
        .get_billing_token()
        .expect("missing invite billing token")
}

fn invite_deposit() -> Address {
    Address::held(invite::SERVICE, crate::SERVICE, invite::KIND_DEPOSIT)
}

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

    /// Fund the entire batch from this inviter before creating any links.
    /// Never apply an existing balance in Tally's Invite deposit to a new fee.
    pub(super) fn fund_links(inviter: AccountNumber, count: usize) -> Quantity {
        let cost = psibase::services::invite::Wrapper::call().getInvCost(1);
        let total = cost
            .value
            .checked_mul(count as u64)
            .expect("invite cost overflow");
        if total > 0 {
            let token = billing_token();
            let source = funding(inviter, INVITE_FUNDING);
            Tokens::call().accept(token);
            invite::Wrapper::call().openDeposits();
            transfer(
                token,
                source,
                invite_deposit(),
                total.into(),
                "Invite fee",
                Terms::NONE,
            );
            // Invite's quote includes a price buffer. Release the unused
            // set-aside back to its trustee only after funding every link.
            let unused = Tokens::call().getEscrow(token, source).amount;
            if unused.value > 0 {
                pay(source, inviter, token, unused, "Unused invite fee");
            }
        }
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

        let now = super::now();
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
        // delInvite returns only this link's remaining resources to the
        // deposit. Other links' refunds are not this inviter's to spend.
        if refund.value > 0 {
            pay(
                invite_deposit(),
                inviter,
                billing_token(),
                refund,
                "Invite refund",
            );
        }
    }
}
