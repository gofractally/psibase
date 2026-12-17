import { describe, expect, it } from "vitest";

import {
    type Ticket,
    amountText,
    durationText,
    formatUnits,
    memoBytes,
    newSeed,
    newestOpened,
    statesOf,
    stepsOf,
    termSeconds,
    ticketName,
    ticketNumber,
} from "./deal";

const ticket = (over: Partial<Ticket> = {}): Ticket => ({
    id: "12",
    open: true,
    tokenId: 7,
    buyer: "alice",
    seller: "bob",
    agent: "carol",
    expires: 1000,
    roles: [],
    full: true,
    seed: 7,
    window: 100,
    releasedAt: 0,
    disputed: false,
    proposer: null,
    proposalToSeller: null,
    proposalToBuyer: null,
    held: "1000",
    releasedToSeller: "0",
    releasedToBuyer: "0",
    heldTerms: 1,
    token: { precision: 2, label: "alice.GOLD", cancelled: false, issuerRun: false },
    ...over,
});

describe("amounts", () => {
    it("are shown with the token's decimal places", () => {
        expect(formatUnits("1250", 2)).toBe("12.50");
        expect(formatUnits("5", 2)).toBe("0.05");
        expect(formatUnits("0", 2)).toBe("0.00");
        expect(formatUnits("7", 0)).toBe("7");
        expect(formatUnits("18446744073709551615", 4)).toBe(
            "1844674407370955.1615",
        );
        expect(amountText("1250", ticket())).toBe("12.50 alice.GOLD");
        expect(amountText(null, ticket({ token: null }))).toBe("0 token 7");
    });
});

describe("a ticket's state", () => {
    it("is read from the rows and the ticket", () => {
        expect(statesOf(ticket())).toEqual(["open"]);
        expect(statesOf(ticket({ disputed: true }))).toEqual(["disputed"]);
        expect(
            statesOf(ticket({ disputed: true, proposer: "bob" })),
        ).toEqual(["disputed", "proposal"]);
        expect(
            statesOf(ticket({ held: "0", releasedToSeller: "1000" })),
        ).toEqual(["paid"]);
        expect(statesOf(ticket({ open: false, held: "0" }))).toEqual(["over"]);
        expect(
            statesOf(ticket({ full: false, held: null, disputed: null })),
        ).toEqual(["agent-waiting"]);
    });
});

describe("the steps an account may take", () => {
    it("the buyer", () => {
        expect(stepsOf(ticket(), "alice", 500)).toEqual([
            "release",
            "dispute",
            "propose",
        ]);
        // After the expiry the buyer no longer disputes.
        expect(stepsOf(ticket(), "alice", 1000)).toEqual([
            "release",
            "propose",
        ]);
        // Its own proposal: withdrawn, not accepted.
        const own = ticket({
            proposer: "alice",
            proposalToSeller: "600",
            proposalToBuyer: "400",
        });
        expect(stepsOf(own, "alice", 500)).toContain("withdraw");
        expect(stepsOf(own, "alice", 500)).not.toContain("accept");
        expect(stepsOf(own, "bob", 500)).toContain("accept");
        // A proposal that no longer adds up to what is held cannot be accepted.
        expect(stepsOf({ ...own, held: "900" }, "bob", 500)).not.toContain(
            "accept",
        );
    });
    it("the buyer takes back a release the seller did not collect in its time", () => {
        const paid = ticket({
            held: "0",
            releasedToSeller: "1000",
            releasedAt: 2000,
        });
        expect(stepsOf(paid, "alice", 2099)).toEqual([]);
        expect(stepsOf(paid, "alice", 2100)).toEqual(["reclaim"]);
        expect(stepsOf(paid, "bob", 2100)).toEqual(["dispute", "collect"]);
    });
    it("the seller", () => {
        expect(stepsOf(ticket(), "bob", 500)).toEqual([
            "refund",
            "dispute",
            "propose",
        ]);
        expect(stepsOf(ticket(), "bob", 1000)).toEqual([
            "refund",
            "dispute",
            "propose",
            "claim",
        ]);
        expect(
            stepsOf(ticket({ disputed: true }), "bob", 1000),
        ).not.toContain("claim");
        expect(
            stepsOf(ticket({ held: "700", releasedToSeller: "300" }), "bob", 5),
        ).toContain("collect");
        // Nothing held and nothing to collect (the issuer took it): finish.
        expect(stepsOf(ticket({ held: "0" }), "bob", 5)).toContain("finish");
    });
    it("the agent only once disputed, and a stranger never", () => {
        expect(stepsOf(ticket(), "carol", 500)).toEqual([]);
        expect(stepsOf(ticket({ disputed: true }), "carol", 500)).toEqual([
            "resolve",
        ]);
        expect(
            stepsOf(ticket({ disputed: true, held: "0" }), "carol", 500),
        ).toEqual([]);
        expect(
            stepsOf(ticket({ full: false, held: null }), "carol", 500),
        ).toEqual([]);
        expect(stepsOf(ticket({ disputed: true }), "dave", 500)).toEqual([]);
    });
    it("a ticket that is over: collecting what waits, and nothing else", () => {
        const over = ticket({ open: false, held: "0", releasedToBuyer: "1000" });
        expect(stepsOf(over, "alice", 5)).toEqual(["collect"]);
        expect(stepsOf(over, "bob", 5)).toEqual([]);
        expect(stepsOf(over, "carol", 5)).toEqual([]);
    });
    it("a cancelled token: abandon", () => {
        const dead = ticket({
            token: { precision: 2, label: "alice.GOLD", cancelled: true, issuerRun: false },
        });
        for (const who of ["alice", "bob", "carol"])
            expect(stepsOf(dead, who, 5)).toEqual(["abandon"]);
        expect(stepsOf(dead, "dave", 5)).toEqual([]);
    });
});

describe("small things", () => {
    it("durations and terms", () => {
        expect(durationText(90)).toBe("1 minute 30 seconds");
        expect(durationText(14 * 86400)).toBe("14 days");
        expect(durationText(0)).toBe("0 seconds");
        expect(termSeconds("14", "days")).toBe(14 * 86400);
        expect(termSeconds("30", "seconds")).toBe(30);
        expect(termSeconds("0", "days")).toBeNull();
        expect(termSeconds("366", "days")).toBeNull();
        expect(termSeconds("1.5", "days")).toBeNull();
        expect(termSeconds("3", "weeks")).toBeNull();
    });
    it("a seed is 32 bits and never 0", () => {
        const draws = [0, 0, 7];
        expect(newSeed(() => draws.shift()!)).toBe(7);
        expect(newSeed(() => 0xffffffff)).toBe(0xffffffff);
        expect(newSeed(() => -1)).toBe(0xffffffff);
    });
    it("a ticket is named by its number: decimal digits, never 0, never hex text", () => {
        expect(ticketNumber("12")).toBe(12n);
        expect(ticketNumber("18446744073709551615")).toBe(18446744073709551615n);
        // Wider than a JSON number holds exactly: the digits are kept.
        expect(ticketNumber("9223372036854775815")).toBe(9223372036854775815n);
        for (const bad of [
            "",
            "0",
            "012",
            "-1",
            "+1",
            " 1",
            "1.0",
            "1e3",
            "0x1f",
            "1f",
            "000102030405060708090a0b0c0d0e0f",
            "18446744073709551616",
            "111111111111111111111",
        ])
            expect(ticketNumber(bad), bad).toBeNull();
        expect(ticketName("12")).toBe("#12");
    });
    it("the ticket a buyer just opened is the newest of its own under the seed", () => {
        const mine = ticket({ id: "12", buyer: "alice", seed: 7 });
        const later = ticket({ id: "100", buyer: "alice", seed: 7 });
        const theirs = ticket({ id: "13", buyer: "dave", seed: 7 });
        const other = ticket({ id: "200", buyer: "alice", seed: 8 });
        expect(newestOpened([mine, theirs, other], "alice", 7)).toBe(mine);
        expect(newestOpened([theirs, mine], "dave", 7)).toBe(theirs);
        // By the number, not by the text: "100" is after "12".
        expect(newestOpened([later, mine, other], "alice", 7)).toBe(later);
        expect(newestOpened([mine, later], "alice", 7)).toBe(later);
        expect(newestOpened([theirs, other], "alice", 7)).toBeNull();
        expect(newestOpened([ticket({ seed: null })], "alice", 7)).toBeNull();
        expect(newestOpened([], "alice", 7)).toBeNull();
    });
    it("a memo is counted in bytes", () => {
        expect(memoBytes("abc")).toBe(3);
        expect(memoBytes("é")).toBe(2);
    });
});
