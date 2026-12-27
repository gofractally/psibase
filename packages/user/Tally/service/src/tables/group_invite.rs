use super::{
    assert_account_exists, ExpenseGroup, GroupLink, GroupMember, GroupSeat, GroupSeatTable, Row,
    TallyInvite, GLOBAL,
};
use psibase::{
    get_sender,
    services::{invite, token_types::Quantity},
    AccountNumber, Memo, ServiceWrapper, Table,
};

impl GroupSeat {
    pub fn for_group(id: u32) -> Vec<Self> {
        GroupSeatTable::read()
            .get_index_pk()
            .range((id, 0)..=(id, u32::MAX))
            .collect()
    }

    fn issue(&mut self, invite_id: u32, payload: Vec<u8>, cost: Quantity) {
        // The native registry enforces unique IDs across applications and invite kinds.
        invite::Wrapper::call().createInvite(invite_id, payload, 1, true, cost);
        GroupLink {
            invite_id,
            group_id: self.group_id,
            index: self.index,
        }
        .save();
        self.invite_id = Some(invite_id);
        self.save();
    }

    fn revoke(&mut self, owner: AccountNumber) {
        let id = self.invite_id.take().expect("no active invitation");
        TallyInvite::refund_link(owner, id);
        GroupLink::by_pk(&id).expect("missing group link").erase();
        self.save();
    }
}

impl ExpenseGroup {
    pub(crate) fn owned(id: u32, revision: u32) -> Self {
        let group = Self::editable(id, revision, get_sender());
        assert_eq!(
            group.owner,
            get_sender(),
            "only the owner can manage members"
        );
        group
    }

    fn join(&mut self, index: usize, account: AccountNumber) {
        assert!(
            account != GLOBAL && !self.members.contains(&account),
            "invalid or duplicate member"
        );
        assert_account_exists(account);
        assert_eq!(self.members[index], GLOBAL, "seat already claimed");
        self.members[index] = account;
        GroupMember {
            account,
            group_id: self.id,
        }
        .save();
    }

    // Only positions, not placeholder account names, identify unclaimed shares.
    fn append_seat(&mut self) -> usize {
        let index = self.members.len();
        assert!(index < 16, "group is full");
        self.members.push(GLOBAL);
        for expense in &mut self.expenses {
            expense.shares.push(0.into());
        }
        index
    }

    pub(crate) fn add_member(mut self, account: AccountNumber) {
        let index = self.append_seat();
        self.join(index, account);
        self.changed();
    }

    pub(super) fn reserve_seat(
        &mut self,
        label: Memo,
        invite_id: u32,
        payload: Vec<u8>,
        cost: Quantity,
    ) {
        let text = label.to_string();
        assert!(
            text == text.trim() && (1..=40).contains(&text.len()),
            "invalid invite label"
        );
        let key = text.to_lowercase();
        assert!(
            GroupSeat::for_group(self.id)
                .iter()
                .all(|s| s.label.to_string().to_lowercase() != key),
            "duplicate invite label"
        );
        let index = self.append_seat() as u32;
        GroupSeat {
            group_id: self.id,
            index,
            label,
            invite_id: None,
        }
        .issue(invite_id, payload, cost);
    }

    pub(crate) fn add_invite(mut self, label: Memo, invite_id: u32, payload: Vec<u8>) {
        let cost = TallyInvite::fund_links(self.owner, 1);
        self.reserve_seat(label, invite_id, payload, cost);
        self.changed();
    }

    pub(crate) fn change_link(self, index: u32, replacement: Option<(u32, Vec<u8>)>) {
        let mut seat = GroupSeat::by_pk(&(self.id, index)).expect("unknown invite seat");
        if let Some((id, payload)) = replacement {
            assert_eq!(self.members[index as usize], GLOBAL, "seat already claimed");
            assert_ne!(seat.invite_id, Some(id), "use a new invitation");
            let cost = TallyInvite::fund_links(self.owner, 1);
            if seat.invite_id.is_some() {
                seat.revoke(self.owner);
            }
            seat.issue(id, payload, cost);
        } else {
            // Reclaiming unused native resources never removes a joined account.
            seat.revoke(self.owner);
        }
        self.changed();
    }

    pub(super) fn close_invites(&self) {
        for mut seat in GroupSeat::for_group(self.id) {
            if seat.invite_id.is_some() {
                seat.revoke(self.owner);
            }
        }
    }
}

impl GroupLink {
    pub(crate) fn accept(self, account: AccountNumber) {
        let mut group = ExpenseGroup::by_pk(&self.group_id).expect("missing group");
        let index = self.index as usize;
        // Fail the native acceptance transaction too: a successful no-op would
        // mark the invitation as accepted on the device without joining.
        assert!(!group.cancelled && !group.finalized(), "group closed");
        // The native service authenticated the link and expiry. Never call back
        // into it from this hook. Keep the link for later resource reclamation.
        group.join(index, account);
        group.changed();
    }
}
