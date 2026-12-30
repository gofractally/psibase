use super::{
    assert_account_exists, Asset, ExpenseGroup, GroupExpense, GroupInvoice, GroupMember,
    GroupPayments, GroupTransfer, InitRow, PayRequest, RequestKind, Row, GLOBAL,
};
use psibase::{services::token_types::Quantity, AccountNumber, Memo, TimePointSec};
use std::collections::BTreeMap;

impl ExpenseGroup {
    pub(crate) fn create(owner: AccountNumber, name: Memo, members: Vec<AccountNumber>) -> u32 {
        Self::create_with_invites(owner, name, members, vec![], vec![], vec![])
    }

    pub(crate) fn create_with_invites(
        owner: AccountNumber,
        name: Memo,
        members: Vec<AccountNumber>,
        labels: Vec<Memo>,
        invite_ids: Vec<u32>,
        payloads: Vec<Vec<u8>>,
    ) -> u32 {
        assert!(!name.to_string().trim().is_empty(), "group name required");
        assert!(
            (2..=16).contains(&(members.len() + labels.len())),
            "expected 2–16 members"
        );
        assert!(
            labels.len() == invite_ids.len() && labels.len() == payloads.len(),
            "one link per invite required"
        );
        assert!(members.contains(&owner), "include the group owner");
        for (i, &member) in members.iter().enumerate() {
            assert!(
                member != GLOBAL && !members[..i].contains(&member),
                "invalid or duplicate member"
            );
            assert_account_exists(member);
        }
        // Share the monotonic request sequence without changing existing InitRow records.
        let id = InitRow::alloc_request_id();
        for &account in &members {
            GroupMember {
                account,
                group_id: id,
            }
            .save();
        }
        let mut group = Self {
            id,
            owner,
            name,
            members,
            revision: 1,
            expenses: vec![],
            approvals: vec![],
            cancelled: false,
            invoice_ids: vec![],
        };
        if !labels.is_empty() {
            let cost = super::TallyInvite::fund_links(owner, labels.len());
            for ((label, invite_id), payload) in labels.into_iter().zip(invite_ids).zip(payloads) {
                group.reserve_seat(label, invite_id, payload, cost);
            }
        }
        group.save();
        id
    }

    pub fn finalized(&self) -> bool {
        self.approvals.len() == self.members.len()
    }

    pub(crate) fn editable(id: u32, revision: u32, sender: AccountNumber) -> Self {
        let group = Self::by_pk(&id)
            .filter(|g| sender != GLOBAL && g.members.contains(&sender))
            .expect("group unavailable");
        assert!(!group.cancelled && !group.finalized(), "group closed");
        assert_eq!(group.revision, revision, "group changed; review again");
        group
    }

    pub(super) fn changed(mut self) {
        self.revision = self
            .revision
            .checked_add(1)
            .expect("group revision overflow");
        self.approvals.clear();
        self.save();
    }

    pub(crate) fn add(
        mut self,
        author: AccountNumber,
        payer: AccountNumber,
        memo: Memo,
        asset_id: u16,
        shares: Vec<Quantity>,
    ) {
        self.expenses.push(GroupExpense {
            author,
            payer,
            memo,
            asset_id,
            shares,
        });
        let index = self.expenses.len() - 1;
        self.validate_change(author, index);
    }

    fn author_for_change(&self, sender: AccountNumber, index: u32) -> AccountNumber {
        let expense = self.expenses.get(index as usize).expect("unknown expense");
        assert!(
            sender == self.owner || sender == expense.author,
            "only owner or author can change an expense"
        );
        expense.author
    }

    pub(crate) fn edit(
        mut self,
        sender: AccountNumber,
        index: u32,
        payer: AccountNumber,
        memo: Memo,
        asset_id: u16,
        shares: Vec<Quantity>,
    ) {
        let author = self.author_for_change(sender, index);
        self.expenses[index as usize] = GroupExpense {
            author,
            payer,
            memo,
            asset_id,
            shares,
        };
        self.validate_change(sender, index as usize);
    }

    fn validate_change(self, sender: AccountNumber, index: usize) {
        let GroupExpense {
            asset_id,
            payer,
            memo,
            shares,
            ..
        } = &self.expenses[index];
        Asset::get_assert(*asset_id);
        assert!(
            *payer != GLOBAL && self.members.contains(payer),
            "payer must be a joined member"
        );
        assert!(
            !memo.to_string().trim().is_empty(),
            "expense description required"
        );
        assert_eq!(
            shares.len(),
            self.members.len(),
            "one share per member required"
        );
        assert!(
            shares.iter().any(|s| s.value > 0),
            "expense must be positive"
        );
        let mut totals = BTreeMap::<u16, u64>::new();
        for payment in self.settlements() {
            totals.entry(payment.asset_id).or_default();
        }
        for expense in &self.expenses {
            let total = totals.entry(expense.asset_id).or_default();
            for share in &expense.shares {
                *total = total
                    .checked_add(share.value)
                    .expect("group currency total overflow");
            }
        }
        assert!(totals.len() <= 4, "at most four currencies per group");
        self.expenses_changed(sender);
    }

    pub(crate) fn remove(mut self, sender: AccountNumber, index: u32) {
        self.author_for_change(sender, index);
        self.expenses.remove(index as usize);
        self.expenses_changed(sender);
    }

    fn expenses_changed(mut self, sender: AccountNumber) {
        // Check that each resulting invoice fits a Quantity before saving the change.
        self.plan();
        // A new plan can reassign even unrelated debtors. Retire only unpaid remainders.
        for id in self.invoice_ids.drain(..).filter(|&id| id != 0) {
            GroupInvoice::by_pk(&id)
                .expect("missing group invoice")
                .erase();
            PayRequest::get_assert(id).cancel_open(sender);
        }
        self.changed();
    }

    pub(crate) fn cancel(mut self, sender: AccountNumber) {
        assert_eq!(sender, self.owner, "only owner can cancel the group");
        assert!(
            self.expenses.is_empty() && self.settlements().is_empty(),
            "only empty groups can be cancelled"
        );
        self.close_invites();
        self.cancelled = true;
        self.changed();
    }

    pub fn settlements(&self) -> Vec<GroupTransfer> {
        GroupPayments::by_pk(&self.id)
            .map(|p| p.transfers)
            .unwrap_or_default()
    }

    pub fn plan(&self) -> Vec<(u16, AccountNumber, AccountNumber, u64)> {
        self.plan_with(&self.settlements())
            .into_iter()
            .map(|(asset, debtor, creditor, amount)| {
                (asset, self.members[debtor], self.members[creditor], amount)
            })
            .collect()
    }

    pub fn plan_with(&self, transfers: &[GroupTransfer]) -> Vec<(u16, usize, usize, u64)> {
        let mut balances = BTreeMap::new();
        for t in transfers {
            let net = balances
                .entry(t.asset_id)
                .or_insert_with(|| vec![0i128; self.members.len()]);
            let amount = i128::from(t.amount);
            net[self.members.iter().position(|&m| m == t.debtor).unwrap()] += amount;
            net[self.members.iter().position(|&m| m == t.creditor).unwrap()] -= amount;
        }
        for expense in &self.expenses {
            let net = balances
                .entry(expense.asset_id)
                .or_insert_with(|| vec![0i128; self.members.len()]);
            let payer = self
                .members
                .iter()
                .position(|&m| m == expense.payer)
                .unwrap();
            for (i, share) in expense.shares.iter().enumerate() {
                net[i] -= i128::from(share.value);
                net[payer] += i128::from(share.value);
            }
        }
        let mut plan = Vec::new();
        for (asset, mut net) in balances {
            let mut creditor = 0;
            for debtor in 0..net.len() {
                while net[debtor] < 0 {
                    while net[creditor] <= 0 {
                        creditor += 1;
                    }
                    let amount = net[creditor].min(-net[debtor]);
                    net[debtor] += amount;
                    net[creditor] -= amount;
                    plan.push((
                        asset,
                        debtor,
                        creditor,
                        u64::try_from(amount).expect("group balance overflow"),
                    ));
                }
            }
        }
        plan
    }

    pub(crate) fn settle(mut self, sender: AccountNumber, index: u32) -> u32 {
        let plan = self.plan();
        let index = index as usize;
        let &(asset, debtor, creditor, amount) = plan.get(index).expect("unknown settlement");
        assert!(
            debtor != GLOBAL && creditor != GLOBAL,
            "member has not joined yet"
        );
        assert!(
            sender == debtor || sender == creditor,
            "only settlement parties can invoice"
        );
        self.invoice_ids.resize(plan.len(), 0);
        assert_eq!(self.invoice_ids[index], 0, "invoice already open");
        let invoice_id = PayRequest::create(
            sender,
            RequestKind::Invoice(()),
            creditor,
            debtor,
            asset,
            amount.into(),
            self.name.clone(),
            TimePointSec::from_ticks(0),
            false,
            GLOBAL,
            0,
        );
        GroupInvoice {
            invoice_id,
            group_id: self.id,
        }
        .save();
        self.invoice_ids[index] = invoice_id;
        self.changed();
        invoice_id
    }
}

impl GroupInvoice {
    /// Called in the same transaction as fulfillment or cancellation. Never infer
    /// a payment from a missing request: both paths erase the request row.
    pub(super) fn update(row: &PayRequest, delivered: Option<Quantity>) -> Option<u32> {
        let link = Self::by_pk(&row.id)?;
        let mut group = ExpenseGroup::by_pk(&link.group_id).expect("missing expense group");
        let index = group
            .invoice_ids
            .iter()
            .position(|&id| id == row.id)
            .expect("unlinked invoice");
        if let Some(delivered) = delivered {
            let mut payments = GroupPayments::by_pk(&group.id).unwrap_or_else(|| GroupPayments {
                group_id: group.id,
                transfers: vec![],
            });
            let amount = delivered.value;
            if let Some(t) = payments.transfers.iter_mut().find(|t| {
                t.asset_id == row.asset_id
                    && t.debtor == row.counterparty
                    && t.creditor == row.poster
                    && t.amount.checked_add(amount).is_some()
            }) {
                t.amount += amount;
            } else {
                payments.transfers.push(GroupTransfer {
                    debtor: row.counterparty,
                    creditor: row.poster,
                    asset_id: row.asset_id,
                    amount,
                });
            }
            payments.save();
            // Paying one edge of the ordered matching leaves all other edges unchanged.
            if row.remaining.value == 0 {
                group.invoice_ids.remove(index);
                link.erase();
            }
        } else {
            group.invoice_ids[index] = 0;
            link.erase();
        }
        group.changed();
        Some(link.group_id)
    }
}
