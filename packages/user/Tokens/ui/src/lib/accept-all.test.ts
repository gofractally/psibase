// "ACCEPT ALL" (gofractally/psibase#2549): which waiting transfers the one
// button covers, and its words. The button is shown in both places a
// waiting transfer is (Activity, a token's own screen) from these two
// functions; what is accepted is the plugin's to say (`accept_all`), and
// the bound here must be the plugin's.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { ACCEPT_ALL_MOST, acceptAllLabel, acceptable } from "./accept-all";
import type { Wallet } from "./schemas";

const transfer = (tag: string, over: Partial<Wallet["pending"][number]> = {}) => ({
    tokenId: 1,
    creditor: "bob",
    debitor: "alice",
    amount: "1.0000",
    memo: "",
    tag,
    frozen: false,
    settling: false,
    ...over,
});

const balance = (tokenId: number, accepted: boolean) => ({
    tokenId,
    amount: "0.0000",
    heldForMe: "0.0000",
    heldForOthers: "0.0000",
    state: "ask" as const,
    frozen: false,
    accepted,
});

const wallet = (pending: Wallet["pending"]): Wallet => ({
    user: "alice",
    block: 1,
    since: 0,
    moves: 0,
    tokens: [],
    balances: [balance(1, true), balance(7, true), balance(9, false)],
    pending,
    heldForMe: [],
    moreBalances: false,
    morePending: false,
    moreHeld: false,
});

describe("the words of the button", () => {
    // FAULT: a button for one row (the row's own Accept is that), or for none.
    it("is not shown for none or for one", () => {
        expect(acceptAllLabel(0)).toBeUndefined();
        expect(acceptAllLabel(1)).toBeUndefined();
    });
    // FAULT: "all" said of a part; a count that is not the count.
    it("says how many, and says the first of more than one transaction takes", () => {
        expect(acceptAllLabel(2)).toBe("Accept all (2)");
        expect(acceptAllLabel(ACCEPT_ALL_MOST)).toBe("Accept all (16)");
        expect(acceptAllLabel(ACCEPT_ALL_MOST + 1)).toBe("Accept the first 16 of 17");
        expect(acceptAllLabel(40)).toBe("Accept the first 16 of 40");
    });
    // FAULT: a token's screen, whose rows say "Claim", with a button that
    // says "Accept" (or Activity, whose rows say "Accept", with "Claim").
    it("uses the verb of the screen it is on", () => {
        expect(acceptAllLabel(1, "Claim")).toBeUndefined();
        expect(acceptAllLabel(2, "Claim")).toBe("Claim all (2)");
        expect(acceptAllLabel(ACCEPT_ALL_MOST, "Claim")).toBe("Claim all (16)");
        expect(acceptAllLabel(ACCEPT_ALL_MOST + 1, "Claim")).toBe("Claim the first 16 of 17");
        expect(acceptAllLabel(3, "Accept")).toBe("Accept all (3)");
    });
    // FAULT: the page counts with another bound than the plugin sends with.
    it("has the plugin's bound", () => {
        const api = fs.readFileSync(path.join(__dirname, "../../../client-plugin/api/src/lib.rs"), "utf8");
        expect(/pub const ACCEPT_ALL_MOST: u32 = (\d+);/.exec(api)?.[1]).toBe(String(ACCEPT_ALL_MOST));
    });
});

describe("the transfers the button covers", () => {
    const all = wallet([
        transfer("18369338455114121221"),
        transfer("18369338455114121222", { creditor: "carol" }),
        transfer("18369338455114121223", { tokenId: 7 }),
        // Not covered: frozen; of a token not accepted; one the user sent;
        // one already in a transaction (the plugin's pending state).
        transfer("18369338455114121224", { frozen: true }),
        transfer("18369338455114121225", { tokenId: 9 }),
        transfer("18369338455114121226", { creditor: "alice", debitor: "bob" }),
        transfer("18369338455114121227", { settling: true }),
    ]);
    // FAULT: a count that includes a first payment of a token, a frozen
    // row, the user's own send, or a row already being accepted: the
    // button then promises more than the approval names.
    it("are those sent to the user, not frozen, not being accepted, of a token the user has accepted", () => {
        expect(acceptable(all, "alice").map((p) => p.tag)).toEqual([
            "18369338455114121221",
            "18369338455114121222",
            "18369338455114121223",
        ]);
    });
    // FAULT: a token's screen counts every token's rows.
    it("are one token's on that token's screen", () => {
        expect(acceptable(all, "alice", 7).map((p) => p.tag)).toEqual(["18369338455114121223"]);
        expect(acceptable(all, "alice", 9)).toEqual([]);
    });
});
