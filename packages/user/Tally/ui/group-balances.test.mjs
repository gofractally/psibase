import assert from "node:assert/strict";
import { test } from "node:test";

import { groupBalances, mostUsedExpenseAsset } from "./src/lib/group-balances.ts";

const expense = { payer: "alice", assetId: 1, shares: ["25", "75"] };
const transfer = { debtor: "bob", creditor: "alice", assetId: 1, amount: "50" };
const group = {
    members: ["alice", "bob"],
    expenses: [expense],
    settlements: [transfer],
    payments: [{ ...transfer, amount: "25" }],
};

test("new expenses favor the most frequent currency, then the latest tied use", () => {
    const aud = { ...expense, assetId: 2 };
    const usd = { ...expense, assetId: 1 };
    assert.equal(mostUsedExpenseAsset([]), undefined);
    assert.equal(mostUsedExpenseAsset([aud, aud]), 2);
    assert.equal(mostUsedExpenseAsset([aud, aud, usd]), 2);
    assert.equal(mostUsedExpenseAsset([aud, aud, usd, usd]), 1);
});

test("only cumulative payments reduce balances, not the outstanding plan", () => {
    const [balance] = groupBalances(group);
    assert.equal(balance.total, 100n);
    assert.equal(balance.settled, 50n);
    assert.deepEqual(
        balance.rows.map((r) => r.net),
        [25n, -25n],
    );
});

test("removing all expenses leaves a reverse balance for each paid currency", () => {
    const balances = groupBalances({
        ...group,
        expenses: [],
        settlements: [
            transfer,
            { ...transfer, assetId: 2, amount: "9007199254740993" },
        ],
    });
    assert.deepEqual(
        balances.map((b) => [b.asset, b.total, ...b.rows.map((r) => r.net)]),
        [
            [1, 0n, -50n, 50n],
            [2, 0n, -9007199254740993n, 9007199254740993n],
        ],
    );
});

test("legacy balances reflect expenses only", () => {
    for (const status of ["finalized", "cancelled"]) {
        const [balance] = groupBalances({ ...group, [status]: true });
        assert.equal(balance.settled, 0n);
        assert.deepEqual(
            balance.rows.map((r) => r.net),
            [75n, -75n],
        );
    }
});
