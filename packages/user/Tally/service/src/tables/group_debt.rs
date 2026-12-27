use super::{emit_pair_activity, ActivityKind, GroupDebt, GroupDebtTable, Pair, Row};
use psibase::{AccountNumber, Table};
use std::collections::{BTreeMap, VecDeque};

impl GroupDebt {
    fn subtract(&mut self, amount: u64) {
        self.amount = self
            .amount
            .checked_sub(amount)
            .expect("group debt underflow");
        if self.amount == 0 {
            self.erase();
        } else {
            self.save();
        }
    }

    /// A general reduction retires eligible credit first, in group ID order.
    /// A later personal draw must never reactivate repaid group credit.
    pub(super) fn consume(
        debtor: AccountNumber,
        creditor: AccountNumber,
        asset_id: u16,
        mut amount: u64,
    ) {
        if amount == 0 {
            return;
        }
        let key = |group| (debtor, creditor, asset_id, group);
        let table = GroupDebtTable::read();
        let index = table.get_index_pk();
        for mut debt in index.range(key(0)..=key(u32::MAX)) {
            let take = amount.min(debt.amount);
            debt.subtract(take);
            amount -= take;
            if amount == 0 {
                break;
            }
        }
    }

    /// Only a new edge can close a circle. Find return paths from its creditor
    /// to its debtor within this group (at most 16 members) and currency.
    pub(super) fn record(
        group_id: u32,
        asset_id: u16,
        debtor: AccountNumber,
        creditor: AccountNumber,
        amount: u64,
    ) {
        let mut added = Self::by_pk(&(debtor, creditor, asset_id, group_id)).unwrap_or(Self {
            group_id,
            asset_id,
            debtor,
            creditor,
            amount: 0,
        });
        added.amount = added
            .amount
            .checked_add(amount)
            .expect("group debt overflow");
        let key = |n| {
            (
                group_id,
                asset_id,
                AccountNumber::new(n),
                AccountNumber::new(n),
            )
        };
        let mut edges: Vec<_> = GroupDebtTable::read()
            .get_index_by_group()
            .range(key(0)..=key(u64::MAX))
            .collect();
        added.save();
        while added.amount > 0 {
            let Some(path) = return_path(&edges, creditor, debtor) else {
                break;
            };
            let clear = path
                .iter()
                .fold(added.amount, |min, &i| min.min(edges[i].amount));
            added.clear(clear);
            for i in path {
                edges[i].clear(clear);
            }
        }
    }

    fn clear(&mut self, amount: u64) {
        self.subtract(amount);
        Pair::reduce_claim(self.creditor, self.debtor, self.asset_id, amount);
        emit_pair_activity(
            self.debtor,
            self.creditor,
            self.debtor,
            self.asset_id,
            ActivityKind::CycleNet,
            amount.into(),
            amount.into(),
            self.asset_id,
            0,
            &format!("Group #{}", self.group_id),
        );
    }
}

// Breadth-first search chooses a shortest circle, breaking ties in table order.
fn return_path(
    edges: &[GroupDebt],
    start: AccountNumber,
    end: AccountNumber,
) -> Option<Vec<usize>> {
    let mut queue = VecDeque::from([start]);
    let mut previous = BTreeMap::new();
    while let Some(from) = queue.pop_front() {
        for (i, edge) in edges.iter().enumerate() {
            if edge.amount == 0
                || edge.debtor != from
                || edge.creditor == start
                || previous.contains_key(&edge.creditor.value)
            {
                continue;
            }
            previous.insert(edge.creditor.value, i);
            if edge.creditor == end {
                let mut path = vec![];
                let mut current = end;
                while current != start {
                    let index = previous[&current.value];
                    path.push(index);
                    current = edges[index].debtor;
                }
                return Some(path);
            }
            queue.push_back(edge.creditor);
        }
    }
    None
}
