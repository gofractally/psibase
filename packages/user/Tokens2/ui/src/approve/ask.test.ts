import { describe, expect, it } from "vitest";

import {
    type Asking,
    type Words,
    approveLabel,
    askWords,
    asker,
    backAddress,
    balanceText,
    historyWords,
    meaningWords,
    minutesLeft,
    placeWords,
    plain,
    requestId,
    requestUser,
    screenFor,
    sender,
    switchFirst,
    tagName,
} from "./ask";

const HOST = "tokens2.psibase.localhost:8080";
/** A sentence's words as the text a person reads, each account name with its mark. */
const said = <A extends unknown[]>(words: (...args: A) => Words, ...args: A) =>
    plain(words(...args));
const hex = (text: string) =>
    [...text]
        .map((c) => c.charCodeAt(0).toString(16).padStart(2, "0"))
        .join("")
        .padEnd(32, "0");

/** The exchange asks alice to deposit 5.0000 PSI into her account there. */
const deposit = (over: Partial<Asking> = {}): Asking => ({
    id: "k3Jf9aQ2mZx7Lp0Bv4Tn8w",
    app: "exchange",
    origin: "exchange",
    what: "payment",
    status: "waiting",
    token_id: 1,
    token: "PSI",
    each: "",
    total: "",
    days: 0,
    asked_at: 1_800_000_000,
    asked_of: "alice",
    decide_by: 1_800_000_600,
    amount: "5.0000",
    from: { trustee: "alice", beneficiary: "alice", kind: 0, tag: "" },
    to: { trustee: "exchange", beneficiary: "alice", kind: 16, tag: "" },
    memo: "",
    first_time: true,
    first_approved: null,
    back: null,
    ...over,
});

describe("the request the address names", () => {
    it("is the id and nothing else", () => {
        expect(requestId("?request=k3Jf9aQ2mZx7Lp0Bv4Tn8w")).toBe(
            "k3Jf9aQ2mZx7Lp0Bv4Tn8w",
        );
        expect(
            requestId("?request=k3Jf9aQ2mZx7Lp0Bv4Tn8w&amount=9&to=mallory"),
        ).toBe("k3Jf9aQ2mZx7Lp0Bv4Tn8w");
    });

    it("is nothing when there is none, or what could not be one", () => {
        expect(requestId("")).toBeUndefined();
        expect(requestId("?request=")).toBeUndefined();
        expect(requestId("?request=short")).toBeUndefined();
        expect(requestId("?request=<script>alert(1)</script>")).toBeUndefined();
        expect(requestId("?id=k3Jf9aQ2mZx7Lp0Bv4Tn8w")).toBeUndefined();
    });
});

describe("the account the asking app ran as", () => {
    it("is read from the address as a name, or not at all", () => {
        expect(requestUser("?request=k3Jf9aQ2mZx7Lp0Bv4Tn8w&user=alice")).toBe(
            "alice",
        );
        expect(requestUser("?request=k3Jf9aQ2mZx7Lp0Bv4Tn8w")).toBeUndefined();
        expect(requestUser("?user=Not%20A%20Name")).toBeUndefined();
        expect(requestUser("?user=<b>alice</b>")).toBeUndefined();
        expect(requestUser("?user=")).toBeUndefined();
    });

    it("asks for a switch before anything is read, and names only an account this device knows", () => {
        // Open as that account, or no hint: nothing to do first.
        expect(switchFirst("alice", "alice", ["alice", "bob"])).toBeUndefined();
        expect(switchFirst(undefined, "bob", ["alice", "bob"])).toBeUndefined();
        // Another account that is connected to the wallet here: named.
        expect(switchFirst("alice", "bob", ["alice", "bob"])).toEqual({
            kind: "another-user",
            askedOf: "alice",
            openAs: "bob",
        });
        expect(switchFirst("alice", null, ["alice"])).toEqual({
            kind: "another-user",
            askedOf: "alice",
            openAs: null,
        });
        // One the device does not know: a link's word is not repeated.
        expect(switchFirst("mallory", "bob", ["alice", "bob"])).toEqual({
            kind: "another-user",
            askedOf: null,
            openAs: "bob",
        });
        expect(switchFirst("alice", "bob", [])).toEqual({
            kind: "another-user",
            askedOf: null,
            openAs: "bob",
        });
    });
});

describe("which screen", () => {
    it("is the decision for a payment that waits, asked of the account the wallet is open as", () => {
        expect(screenFor(deposit(), "alice")).toEqual({
            kind: "decide",
            ask: deposit(),
        });
    });

    it("is 'not known' for no answer", () => {
        expect(screenFor(null, "alice")).toEqual({ kind: "unknown" });
        expect(screenFor(undefined, null)).toEqual({ kind: "unknown" });
    });

    it("shows nothing of a request made as another account, or with nobody signed in", () => {
        const another = {
            kind: "another-user",
            askedOf: "alice",
            openAs: "bob",
        };
        expect(screenFor(deposit(), "bob")).toEqual(another);
        // As the plugin answers it for another account: the name and nothing else.
        const bare = deposit({
            status: "asked-of-another",
            amount: null,
            from: null,
            to: null,
        });
        expect(screenFor(bare, "bob")).toEqual(another);
        expect(screenFor(deposit(), null)).toEqual({
            kind: "another-user",
            askedOf: "alice",
            openAs: null,
        });
        expect(
            screenFor(
                deposit({ status: "asked-of-another", asked_of: null }),
                "bob",
            ),
        ).toEqual({ kind: "unknown" });
    });

    it("says how a request ended", () => {
        for (const how of [
            "allowed",
            "declined",
            "expired",
            "overtaken",
        ] as const) {
            expect(screenFor(deposit({ status: how }), "alice")).toEqual({
                kind: "over",
                ask: deposit({ status: how }),
                how,
            });
        }
    });

    it("never shows a kind it does not know as a payment", () => {
        expect(screenFor(deposit({ what: "permission" }), "alice")).toEqual({
            kind: "unsupported",
            app: "exchange",
        });
        expect(screenFor(deposit({ to: null }), "alice")).toEqual({
            kind: "unsupported",
            app: "exchange",
        });
        expect(
            screenFor(deposit({ status: "something-new" }), "alice"),
        ).toEqual({ kind: "unknown" });
    });
});

describe("who is asking", () => {
    it("is the app whose view started it; another app's plugin is named beside it", () => {
        expect(asker(deposit())).toBe("exchange");
        expect(sender(deposit())).toBeUndefined();
        const through = deposit({ app: "bridge", origin: "exchange" });
        expect(asker(through)).toBe("exchange");
        expect(sender(through)).toBe("bridge");
    });

    it("is on the button with the amount", () => {
        expect(approveLabel(deposit())).toBe(
            "Approve 5.0000 PSI for @exchange",
        );
    });
});

describe("what is asked, in words", () => {
    it("says where the funds are and where they go, for the user", () => {
        expect(said(askWords, deposit(), "alice")).toBe(
            "Move 5.0000 PSI from your balance to your account at @exchange.",
        );
        expect(said(meaningWords, deposit(), "alice")).toBe(
            "It stays yours: @exchange holds it for you and gives it back under its own rules.",
        );
        // The names are marked as names, for the page to show them as such.
        expect(askWords(deposit(), "alice")).toEqual([
            "Move 5.0000 PSI from ",
            "your balance",
            " to ",
            "your account at ",
            { account: "exchange" },
            ".",
        ]);
    });

    it("says when the funds become somebody else's", () => {
        const pay = deposit({
            to: { trustee: "shop", beneficiary: "shop", kind: 0, tag: "" },
        });
        expect(said(askWords, pay, "alice")).toBe(
            "Move 5.0000 PSI from your balance to @shop.",
        );
        // Never a name in the possessive: the sentence is turned.
        expect(said(meaningWords, pay, "alice")).toBe("@shop will own it.");
        const held = deposit({
            to: { trustee: "exchange", beneficiary: "bob", kind: 16, tag: "" },
        });
        expect(said(placeWords, held.to!, "alice")).toBe(
            "the account @exchange holds for @bob",
        );
        expect(said(meaningWords, held, "alice")).toBe("@bob will own it.");
    });

    it("names the user's own accounts by the name kept in the tag", () => {
        const savings = {
            trustee: "alice",
            beneficiary: "alice",
            kind: 16,
            tag: hex("savings"),
        };
        expect(said(placeWords, savings, "alice")).toBe(
            "your account “savings”",
        );
        const move = deposit({ to: savings });
        expect(said(askWords, move, "alice")).toBe(
            "Move 5.0000 PSI from your balance to your account “savings”.",
        );
        expect(said(meaningWords, move, "alice")).toBe("It stays yours.");
        const unnamed = { ...savings, tag: "00ff".padEnd(32, "0") };
        expect(said(placeWords, unnamed, "alice")).toBe("an account of yours");
    });
});

describe("a name kept in a tag", () => {
    it("is the tag's bytes as text, padded with zeros", () => {
        expect(tagName(hex("savings"))).toBe("savings");
        expect(tagName(hex("vacation 2027"))).toBe("vacation 2027");
        expect(tagName(hex("sixteen bytes ok"))).toBe("sixteen bytes ok");
    });

    it("is nothing for a tag that is not text", () => {
        expect(tagName("")).toBeUndefined();
        expect(tagName("0".repeat(32))).toBeUndefined();
        expect(tagName("9f".repeat(16))).toBeUndefined();
        expect(tagName("zz".repeat(16))).toBeUndefined();
        expect(tagName(hex(" padded"))).toBeUndefined();
        // A zero byte inside is not padding.
        expect(tagName("6100620000000000".padEnd(32, "0"))).toBeUndefined();
    });
});

describe("what the user approved before", () => {
    it("is said from the plugin's record alone", () => {
        expect(plain(historyWords(deposit()))).toBe(
            "You have not approved anything for @exchange on this device before.",
        );
        // Midday UTC: the same day in whichever time zone the test runs.
        const before = deposit({
            first_time: false,
            first_approved: Date.UTC(2026, 11, 2, 12) / 1000,
        });
        expect(plain(historyWords(before, "en-GB"))).toBe(
            "You first approved @exchange here on 2 December 2026.",
        );
        // No date is no claim.
        expect(
            plain(
                historyWords(
                    deposit({ first_time: false, first_approved: null }),
                ),
            ),
        ).toBe(
            "You have not approved anything for @exchange on this device before.",
        );
    });
});

describe("time left", () => {
    it("is whole minutes, none when the request has no end, zero when it is over", () => {
        expect(minutesLeft(deposit(), 1_800_000_000)).toBe(10);
        expect(minutesLeft(deposit(), 1_800_000_541)).toBe(1);
        expect(minutesLeft(deposit(), 1_800_000_600)).toBe(0);
        expect(minutesLeft(deposit(), 1_800_009_999)).toBe(0);
        expect(
            minutesLeft(deposit({ decide_by: null }), 1_800_000_000),
        ).toBeUndefined();
    });
});

describe("where the user is sent back", () => {
    const back = (address: string | null, over: Partial<Asking> = {}) =>
        backAddress(
            deposit({ status: "allowed", back: address, ...over }),
            HOST,
        );

    it("is the address the plugin kept, on the asking app's own site", () => {
        expect(
            back("https://exchange.psibase.localhost:8080/trade?draft=7"),
        ).toBe("https://exchange.psibase.localhost:8080/trade?draft=7");
    });

    it("is nowhere else, whatever the record says", () => {
        expect(back(null)).toBeUndefined();
        expect(back("not an address")).toBeUndefined();
        expect(back("http://exchange.psibase.localhost:8080/")).toBeUndefined();
        expect(
            back("https://exchnage.psibase.localhost:8080/"),
        ).toBeUndefined();
        expect(
            back("https://exchange.psibase.localhost:8080.evil.example/"),
        ).toBeUndefined();
        expect(
            back(
                "https://evil.example/?https://exchange.psibase.localhost:8080/",
            ),
        ).toBeUndefined();
        expect(back("javascript:alert(1)")).toBeUndefined();
        // Another app's plugin sent it: back goes to the app whose view the user was in.
        expect(
            back("https://bridge.psibase.localhost:8080/", {
                app: "bridge",
                origin: "exchange",
            }),
        ).toBeUndefined();
    });
});

describe("what is left", () => {
    it("is said when the payment comes out of the user's own balance", () => {
        expect(balanceText(deposit(), "alice", "12.0000", 4)).toEqual({
            text: "You have 12.0000 PSI. After this: 7.0000 PSI.",
            enough: true,
        });
        expect(balanceText(deposit(), "alice", "5.0000", 4)?.text).toBe(
            "You have 5.0000 PSI. After this: 0.0000 PSI.",
        );
    });

    it("says when there is not enough", () => {
        expect(balanceText(deposit(), "alice", "3.0000", 4)).toEqual({
            text: "You have 3.0000 PSI: not enough for this.",
            enough: false,
        });
    });

    it("says nothing when it does not know", () => {
        expect(balanceText(deposit(), "alice", undefined, 4)).toBeUndefined();
        expect(
            balanceText(deposit(), "alice", "12.0000", undefined),
        ).toBeUndefined();
        const fromEscrow = deposit({
            from: {
                trustee: "exchange",
                beneficiary: "alice",
                kind: 16,
                tag: "",
            },
        });
        expect(balanceText(fromEscrow, "alice", "12.0000", 4)).toBeUndefined();
    });
});
