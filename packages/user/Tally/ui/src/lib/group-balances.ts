import type { ExpenseGroup } from "@/hooks/use-expense-groups";

export const groupInvoiceNotice =
    "By paying, you allow Tally to automatically clear circular debts created by direct invoice payments in this group and currency. Personal debts are excluded. No extra fee or approval.";

export function mostUsedExpenseAsset(expenses: ExpenseGroup["expenses"]) {
    const counts = new Map<number, number>();
    let mostUsed: number | undefined;
    let highest = 0;
    for (const { assetId } of expenses) {
        const count = (counts.get(assetId) ?? 0) + 1;
        counts.set(assetId, count);
        // Expenses are in insertion order, so the latest use wins a tie.
        if (count >= highest) {
            mostUsed = assetId;
            highest = count;
        }
    }
    return mostUsed;
}

export function groupBalances(group: ExpenseGroup) {
    const settlements =
        group.finalized || group.cancelled ? [] : group.settlements;
    const currencies = new Set(group.expenses.map((e) => e.assetId));
    for (const payment of settlements) currencies.add(payment.assetId);

    return Array.from(currencies, (asset) => {
        const rows = group.members.map((member) => ({
            member,
            paid: 0n,
            share: 0n,
            net: 0n,
        }));
        let total = 0n;
        for (const expense of group.expenses) {
            if (expense.assetId !== asset) continue;
            const payer = rows[group.members.indexOf(expense.payer)];
            expense.shares.forEach((raw, i) => {
                const share = BigInt(raw);
                payer.paid += share;
                rows[i].share += share;
                total += share;
            });
        }
        for (const row of rows) row.net = row.paid - row.share;

        // Only completed transfers affect balances. The plan is already net of these.
        const transfers = settlements.filter((s) => s.assetId === asset);
        let settled = 0n;
        for (const { debtor, creditor, amount } of transfers) {
            const value = BigInt(amount);
            rows[group.members.indexOf(debtor)].net += value;
            rows[group.members.indexOf(creditor)].net -= value;
            settled += value;
        }
        return { asset, rows, total, settled, transfers };
    });
}
