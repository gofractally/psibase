import type { AddressRow } from "./schemas";

import { describe, expect, it } from "vitest";

import {
    actionsOf,
    groupAddresses,
    labelOf,
    marksOf,
    myOrder,
    nameOfTag,
    tagOfName,
} from "./addresses";

const TERMS = {
    trusteeWithdraws: true,
    beneficiaryWithdraws: true,
    strangersDeposit: false,
    keptAtZero: false,
    allOrNothing: false,
};

const row = (
    trustee: string,
    beneficiary: string,
    kind: number,
    amount: string,
    more: Partial<AddressRow> = {},
): AddressRow => ({
    tokenId: 1,
    trustee,
    beneficiary,
    kind,
    tag: "",
    amount,
    terms: TERMS,
    frozen: false,
    trusteeProves: false,
    beneficiaryProves: false,
    memo: "",
    ...more,
});

const WAITING = { ...TERMS, allOrNothing: true };
const FUEL = {
    ...TERMS,
    beneficiaryWithdraws: false,
    strangersDeposit: true,
    keptAtZero: true,
};
const TAG = "000000000000000000000000000000a7";

describe("one token's addresses, as the page lays them out", () => {
    const rows = [
        row("alice", "alice", 0, "969.2000"),
        row("vserver", "alice", 31, "0.3000", { terms: FUEL }),
        row("exchange", "alice", 16, "5.0000"),
        row("exchange", "alice", 16, "1.0000", { tag: TAG }),
        row("bob", "alice", 1, "2.5000", { tag: TAG, terms: WAITING, memo: "rent" }),
        row("alice", "carol", 1, "25.5000", { tag: TAG, terms: WAITING }),
        row("alice", "carol", 20, "0.0000", { trusteeProves: true }),
        row("alice", "alice", 17, "3.0000"),
    ];
    const grouped = groupAddresses(rows, "alice", 4);

    it("sets the balance and the fuel apart from what is held", () => {
        expect(grouped.own?.amount).toBe("969.2000");
        // Fuel is the billing service's escrow of its own kind, and is
        // not counted among what is held to take back.
        expect(grouped.fuel?.amount).toBe("0.3000");
        expect(
            grouped.heldForMe.flatMap((g) => g.rows).includes(grouped.fuel!),
        ).toBe(false);
        // The same kind under another trustee is not fuel.
        const other = groupAddresses(
            [row("bridge", "alice", 31, "1.0000")],
            "alice",
            4,
        );
        expect(other.fuel).toBeUndefined();
        expect(other.heldForMe[0].account).toBe("bridge");
    });

    it("groups what is held for the account by who holds it, with a total of each", () => {
        expect(
            grouped.heldForMe.map((g) => [g.account, g.total, g.rows.length]),
        ).toEqual([
            // (A pocket of her own is held by herself, for herself.)
            ["alice", "3.0000", 1],
            ["bob", "2.5000", 1],
            ["exchange", "6.0000", 2],
        ]);
    });

    it("groups what the account holds for others by whom it is for", () => {
        expect(
            grouped.heldForOthers.map((g) => [g.account, g.total, g.rows.length]),
        ).toEqual([["carol", "25.5000", 2]]);
        // A payment that waits comes before the escrows of its group.
        expect(grouped.heldForOthers[0].rows.map((r) => r.kind)).toEqual([1, 20]);
    });
});

describe("a row's terms in plain words", () => {
    const texts = (r: AddressRow, me = "alice") =>
        marksOf(r, me).map((mark) => mark.text);

    it("says who may take funds out, and never a bit's number", () => {
        expect(texts(row("exchange", "alice", 16, "5"))).toEqual([
            "You and exchange may withdraw",
        ]);
        expect(
            texts(row("vserver", "alice", 31, "5", { terms: FUEL })),
        ).toEqual([
            "Only vserver may withdraw",
            "Anyone may deposit",
            "Kept when empty",
        ]);
        expect(
            texts(
                row("alice", "carol", 20, "5", {
                    terms: { ...TERMS, beneficiaryWithdraws: false, allOrNothing: true },
                }),
            ),
        ).toEqual(["Only you may withdraw", "All or nothing"]);
        expect(texts(row("alice", "alice", 17, "5"))).toEqual([
            "You may withdraw",
        ]);
        for (const text of texts(row("vserver", "alice", 31, "5", { terms: FUEL })))
            expect(text).not.toMatch(/\d/);
    });

    it("says frozen first, and whose standing orders are on it", () => {
        const marks = marksOf(
            row("exchange", "alice", 16, "5", {
                frozen: true,
                trusteeProves: true,
                beneficiaryProves: true,
            }),
            "alice",
        );
        expect(marks.map((m) => [m.text, m.tone])).toEqual([
            ["Frozen", "frozen"],
            ["You and exchange may withdraw", "plain"],
            ["exchange's standing order", "order"],
            ["Your standing order", "order"],
        ]);
    });

    it("says of an own balance how what others send arrives", () => {
        expect(texts(row("alice", "alice", 0, "5"))).toEqual([
            "What others send waits for you",
        ]);
        expect(
            texts(
                row("alice", "alice", 0, "5", {
                    terms: { ...TERMS, strangersDeposit: true },
                }),
            ),
        ).toEqual(["What others send lands"]);
    });
});

describe("what the account can do with a row", () => {
    it("claims what waits for it and recalls what it sent", () => {
        const forMe = row("bob", "alice", 1, "2.5", { terms: WAITING, tag: TAG });
        expect(actionsOf(forMe, "alice")).toMatchObject({
            claim: true,
            recall: false,
            withdraw: false,
            deposit: false,
            order: false,
        });
        expect(actionsOf(forMe, "bob")).toMatchObject({
            claim: false,
            recall: true,
        });
        // Frozen, neither of its two accounts moves it.
        const frozen = { ...forMe, frozen: true };
        expect(actionsOf(frozen, "alice").claim).toBe(false);
        expect(actionsOf(frozen, "bob").recall).toBe(false);
    });

    it("withdraws only where its own part may, and deposits as a party", () => {
        const fuel = row("vserver", "alice", 31, "5", { terms: FUEL });
        expect(actionsOf(fuel, "alice")).toMatchObject({
            withdraw: false,
            deposit: true,
        });
        expect(actionsOf(fuel, "vserver").withdraw).toBe(true);
        const whole = row("exchange", "alice", 19, "5", { terms: WAITING });
        expect(actionsOf(whole, "alice")).toMatchObject({
            withdraw: true,
            whole: true,
        });
        // Nothing to take from an empty one; nothing at all from a frozen one.
        expect(actionsOf(row("exchange", "alice", 16, "0.0000"), "alice").withdraw).toBe(false);
        expect(
            actionsOf(row("exchange", "alice", 16, "5", { frozen: true }), "alice"),
        ).toMatchObject({ withdraw: false, deposit: false, order: true });
    });

    it("knows whose standing order is whose", () => {
        const r = row("exchange", "alice", 16, "5", { trusteeProves: true });
        expect(myOrder(r, "exchange")).toBe(true);
        expect(myOrder(r, "alice")).toBe(false);
    });
});

describe("a tag that is a name", () => {
    it("is the name's bytes padded with zeros, and reads back", () => {
        const tag = tagOfName("savings");
        expect(tag).toBe("736176696e6773000000000000000000");
        expect(nameOfTag(tag!)).toBe("savings");
        expect(tagOfName("")).toBe("");
        expect(tagOfName(TAG)).toBe(TAG);
        expect(tagOfName("seventeen bytes!!")).toBeUndefined();
        // A tag that is not text is shown by its digits.
        expect(nameOfTag(TAG)).toBeUndefined();
        expect(labelOf(row("exchange", "alice", 16, "1", { tag: TAG }))).toBe(
            "Kind 16 00000000…",
        );
        expect(labelOf(row("exchange", "alice", 16, "1", { tag: tag! }))).toBe(
            "Kind 16 “savings”",
        );
        expect(labelOf(row("bob", "alice", 1, "1", { tag: TAG }))).toBe(
            "Payment waiting",
        );
        expect(labelOf(row("vserver", "alice", 31, "1"))).toBe("Fuel");
    });
});
