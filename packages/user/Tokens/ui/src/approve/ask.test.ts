import { describe, expect, it } from "vitest";

import { nameToNumber } from "../../../../../../external/psio/js/src/compress-name";

import {
    type Asking,
    type Words,
    approveLabel,
    headingWords,
    askWords,
    asker,
    backAddress,
    balanceText,
    historyWords,
    isNoRequest,
    labelOf,
    mayApprove,
    meaningWords,
    minutesLeft,
    placeWords,
    plain,
    requestId,
    READ_SCOPE,
    readDecidedWords,
    requestUser,
    screenFor,
    sender,
    settleLeft,
    standingLabel,
    standingOffer,
    standingWords,
    switchFirst,
    mayDraw,
    notOpenAs,
    knownHere,
    notOpenAsScreen,
} from "./ask";

const HOST = "tokens.psibase.localhost:8080";
/** A sentence's words as the text a person reads, each account name with its mark. */
const said = <A extends unknown[]>(words: (...args: A) => Words, ...args: A) =>
    plain(words(...args));
const code = (name: string): string => nameToNumber(name).toString();

/** The exchange asks alice to deposit 5.0000 psi into her account there. */
const deposit = (over: Partial<Asking> = {}): Asking => ({
    id: "5f2c9a1e0b7d4c3a8e6f1d2b9c0a7e54",
    asker: "exchange",
    sender: "exchange",
    user: "alice",
    what: "payment",
    token: 1,
    label: "psi",
    amount: "5.0000",
    units: "50000",
    from: {
        trustee: "alice",
        beneficiary: "alice",
        kind: 0,
        tag: 0,
        name: "",
    },
    to: {
        trustee: "exchange",
        beneficiary: "alice",
        kind: 16,
        tag: 0,
        name: "",
    },
    memo: "",
    standing: null,
    made: 1_800_000_000,
    expires: 1_800_000_600,
    state: "pending",
    first_time: true,
    first_approved: null,
    back: null,
    ...over,
});
const NOW = 1_800_000_000;

describe("the request the address names", () => {
    it("is the id and nothing else", () => {
        expect(requestId("?request=5f2c9a1e0b7d4c3a8e6f1d2b9c0a7e54")).toBe(
            "5f2c9a1e0b7d4c3a8e6f1d2b9c0a7e54",
        );
        expect(
            requestId(
                "?request=5f2c9a1e0b7d4c3a8e6f1d2b9c0a7e54&amount=9&to=mallory",
            ),
        ).toBe("5f2c9a1e0b7d4c3a8e6f1d2b9c0a7e54");
    });

    it("is nothing when there is none, or what could not be one", () => {
        expect(requestId("")).toBeUndefined();
        expect(requestId("?request=")).toBeUndefined();
        expect(requestId("?request=short")).toBeUndefined();
        expect(requestId("?request=<script>alert(1)</script>")).toBeUndefined();
        expect(
            requestId("?id=5f2c9a1e0b7d4c3a8e6f1d2b9c0a7e54"),
        ).toBeUndefined();
    });
});

describe("the account the asking app ran as", () => {
    it("is read from the address as a name, or not at all", () => {
        expect(
            requestUser("?request=5f2c9a1e0b7d4c3a8e6f1d2b9c0a7e54&user=alice"),
        ).toBe("alice");
        expect(
            requestUser("?request=5f2c9a1e0b7d4c3a8e6f1d2b9c0a7e54"),
        ).toBeUndefined();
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
    it("is the decision for a payment that waits, made as the account the wallet is open as", () => {
        expect(screenFor(deposit(), "alice", NOW)).toEqual({
            kind: "decide",
            ask: deposit(),
        });
    });

    it("is 'not known' for no answer", () => {
        expect(screenFor(null, "alice", NOW)).toEqual({ kind: "unknown" });
        expect(screenFor(undefined, null, NOW)).toEqual({ kind: "unknown" });
    });

    it("shows nothing of a request made as another account, or with nobody signed in", () => {
        // The plugin does not answer these; if a record came all the same, nothing of it is shown.
        expect(screenFor(deposit(), "bob", NOW)).toEqual({ kind: "unknown" });
        expect(screenFor(deposit(), null, NOW)).toEqual({ kind: "unknown" });
    });

    it("says how a request ended", () => {
        for (const how of ["approved", "declined"] as const) {
            expect(screenFor(deposit({ state: how }), "alice", NOW)).toEqual({
                kind: "over",
                ask: deposit({ state: how }),
                how,
            });
        }
    });

    it("says that a request ran out while the page had it", () => {
        expect(screenFor(deposit(), "alice", 1_800_000_599).kind).toBe(
            "decide",
        );
        expect(screenFor(deposit(), "alice", 1_800_000_600)).toEqual({
            kind: "over",
            ask: deposit(),
            how: "expired",
        });
        // A decision that was given stands, whatever the hour.
        expect(
            screenFor(deposit({ state: "approved" }), "alice", 1_900_000_000),
        ).toMatchObject({ kind: "over", how: "approved" });
    });

    it("never shows a kind it does not know as a payment", () => {
        expect(
            screenFor(deposit({ what: "permission" }), "alice", NOW),
        ).toEqual({
            kind: "unsupported",
            app: "exchange",
        });
        expect(screenFor(deposit({ amount: "" }), "alice", NOW)).toEqual({
            kind: "unsupported",
            app: "exchange",
        });
        expect(
            screenFor(deposit({ state: "something-new" }), "alice", NOW),
        ).toEqual({ kind: "unknown" });
    });

    it("tells the plugin's 'no such request here' from no answer at all", () => {
        expect(
            isNoRequest("no-request: there is no such request to decide here"),
        ).toBe(true);
        expect(isNoRequest("the host did not answer")).toBe(false);
        expect(isNoRequest("no-request")).toBe(false);
        expect(isNoRequest("decided: no-request: it was decided")).toBe(false);
    });
});

describe("who is asking", () => {
    it("is the app whose view started it; another app's plugin is named beside it", () => {
        expect(asker(deposit())).toBe("exchange");
        expect(sender(deposit())).toBeUndefined();
        const through = deposit({ sender: "bridge", asker: "exchange" });
        expect(asker(through)).toBe("exchange");
        expect(sender(through)).toBe("bridge");
    });

    it("is on the button with the amount", () => {
        expect(approveLabel(deposit())).toBe(
            "Approve 5.0000 psi for @exchange",
        );
    });

    it("calls a token by its label as given, or by its number when it has none", () => {
        expect(labelOf({ label: "psi" }, 1)).toBe("psi");
        expect(labelOf({ label: "" }, 7)).toBe("#7");
        expect(labelOf({}, 7)).toBe("#7");
        expect(labelOf(null, 7)).toBe("#7");
    });
});

describe("what is asked, in words", () => {
    it("says where the funds are and where they go, for the user", () => {
        expect(said(askWords, deposit(), "alice")).toBe(
            "Move 5.0000 psi from your balance to your account at @exchange.",
        );
        expect(said(meaningWords, deposit(), "alice")).toBe(
            "It stays yours: @exchange holds it for you and gives it back under its own rules.",
        );
        // The names are marked as names, for the page to show them as such.
        expect(askWords(deposit(), "alice")).toEqual([
            "Move 5.0000 psi from ",
            "your balance",
            " to ",
            "your account at ",
            { account: "exchange" },
            ".",
        ]);
    });

    it("says when the funds become somebody else's", () => {
        const pay = deposit({
            to: {
                trustee: "shop",
                beneficiary: "shop",
                kind: 0,
                tag: 0,
                name: "",
            },
        });
        expect(said(askWords, pay, "alice")).toBe(
            "Move 5.0000 psi from your balance to @shop.",
        );
        // Never a name in the possessive: the sentence is turned.
        expect(said(meaningWords, pay, "alice")).toBe("@shop will own it.");
        const held = deposit({
            to: {
                trustee: "exchange",
                beneficiary: "bob",
                kind: 16,
                tag: 0,
                name: "",
            },
        });
        expect(said(placeWords, held.to, "alice")).toBe(
            "the account @exchange holds for @bob",
        );
        expect(said(meaningWords, held, "alice")).toBe("@bob will own it.");
    });

    it("asks to hold a token by saying who asks, what holding it means, and what the wallet itself read of the token", () => {
        const hold = deposit({ asker: "bridge", sender: "bridge", what: "accept", token: 12, label: "#12", amount: "", units: "" });
        const none = { trustee: "", beneficiary: "", kind: 0, tag: 0, name: "" };
        const ask = { ...hold, from: none, to: none, facts: { issuer: "bridge", unrecallable: true, unfreezable: false } };
        expect(screenFor(ask, "alice", 0)).toEqual({ kind: "decide", ask });
        expect(screenFor({ ...ask, state: "approved" }, "alice", 0)).toEqual({ kind: "over", ask: { ...ask, state: "approved" }, how: "approved" });
        expect(said(askWords, ask, "alice")).toBe("Hold #12 in your balance? @bridge asks, so that it can give you what it has for you.");
        expect(said(meaningWords, ask, "alice")).toBe(
            "You do not hold it yet. Nothing is moved by this. Once you hold it, anyone can send it to you. It is issued by @bridge: a name alone proves nothing. Its issuer can freeze what you hold.",
        );
        expect(said(meaningWords, { ...ask, facts: { issuer: "carol", unrecallable: false, unfreezable: false } }, "alice")).toContain("Its issuer can take it back from you and freeze what you hold.");
        expect(said(meaningWords, { ...ask, facts: { issuer: "carol", unrecallable: true, unfreezable: true } }, "alice")).toContain("Its issuer can neither take it back from you nor freeze what you hold.");
        expect(said(meaningWords, { ...ask, facts: undefined }, "alice")).toContain("The wallet could not read who issued it: a name alone proves nothing.");
        expect(approveLabel(ask)).toBe("Hold #12, asked by @bridge");
        // The line over the app's name says what kind of thing is asked: nothing is moved here.
        expect(headingWords(ask)).toBe("This app asks you to hold a token");
        expect(headingWords(deposit())).toBe("This app asks to move your tokens");
        expect(headingWords(deposit({ what: "balances" }))).toBe("This app asks to read your balances");
        // A kind the page does not know is still never shown.
        expect(screenFor({ ...ask, what: "something" }, "alice", 0)).toEqual({ kind: "unsupported", app: "bridge" });
    });

    it("says a movement home as taking it out of what the app holds, into the balance", () => {
        const home = deposit({
            from: { trustee: "bridge", beneficiary: "alice", kind: 16, tag: 0, name: "" },
            to: { trustee: "alice", beneficiary: "alice", kind: 0, tag: 0, name: "" },
        });
        expect(said(askWords, home, "alice")).toBe(
            "Take 5.0000 psi out of your account at @bridge into your balance.",
        );
        expect(said(meaningWords, home, "alice")).toBe(
            "It is yours already: @bridge holds it for you. After this it is in your own balance.",
        );
    });

    it("names an account by the name the plugin read from its tag", () => {
        const savings = {
            trustee: "alice",
            beneficiary: "alice",
            kind: 16,
            tag: code("savings"),
            name: "savings",
        };
        expect(said(placeWords, savings, "alice")).toBe(
            "your account “savings”",
        );
        const move = deposit({ to: savings });
        expect(said(askWords, move, "alice")).toBe(
            "Move 5.0000 psi from your balance to your account “savings”.",
        );
        expect(said(meaningWords, move, "alice")).toBe("It stays yours.");
        // A tag the plugin does not call a name is told apart by its number,
        // whole and in decimal digits, and never read as text here: which
        // tags are names is the plugin's rule.
        const unnamed = { ...savings, name: "" };
        expect(said(placeWords, unnamed, "alice")).toBe(
            `your account tagged ${code("savings")}`,
        );
        // A TAG IS 64 BITS: one past what a JavaScript number holds comes
        // as its digits in a string, and two that differ in the last digit
        // are said as two accounts (as floats they would be one number).
        const big = { ...unnamed, tag: "18369338455114121223" };
        const next = { ...unnamed, tag: "18369338455114121224" };
        expect(Number(big.tag)).toBe(Number(next.tag));
        expect(said(placeWords, big, "alice")).toBe(
            "your account tagged 18369338455114121223",
        );
        expect(said(placeWords, next, "alice")).toBe(
            "your account tagged 18369338455114121224",
        );
        // A small one comes as a bare number, and is the same tag.
        expect(said(placeWords, { ...unnamed, tag: 7 }, "alice")).toBe(
            "your account tagged 7",
        );
        // No tag is 0, however written: the account's own balance.
        const own = { trustee: "alice", beneficiary: "alice", kind: 0, name: "" };
        expect(said(placeWords, { ...own, tag: 0 }, "alice")).toBe("your balance");
        expect(said(placeWords, { ...own, tag: "0" }, "alice")).toBe("your balance");
        // The same for an account an app keeps for the user, and for another's.
        const trading = {
            trustee: "exchange",
            beneficiary: "alice",
            kind: 16,
            tag: code("trading"),
            name: "trading",
        };
        expect(said(placeWords, trading, "alice")).toBe(
            "your account “trading” at @exchange",
        );
        expect(
            said(
                placeWords,
                { ...savings, trustee: "bob", beneficiary: "bob" },
                "alice",
            ),
        ).toBe("the account “savings” of @bob");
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

describe("what else was asked", () => {
    it("is said and not given: a permission for the future", () => {
        expect(standingWords(deposit())).toEqual([]);
        expect(
            plain(
                standingWords(
                    deposit({
                        standing: {
                            each: "5.0000",
                            total: "50.0000",
                            days: 30,
                        },
                    }),
                ),
            ),
        ).toBe(
            "@exchange also asked to make payments like this one without asking again. That is not given here: you approve this one payment.",
        );
    });
});

describe("what else was asked, where the page may give it", () => {
    it("is the app's proposal in words, and a button of its own", () => {
        expect(standingOffer(deposit())).toEqual([]);
        const asked = deposit({
            standing: { each: "5.0000", total: "50.0000", days: 30 },
        });
        expect(plain(standingOffer(asked))).toBe(
            "@exchange also asks to make payments like this one without asking again: up to 5.0000 psi each, and 50.0000 psi in any 30 days.",
        );
        expect(
            plain(
                standingOffer(
                    deposit({
                        standing: { each: "1.0000", total: "2.0000", days: 1 },
                    }),
                ),
            ),
        ).toContain("2.0000 psi in any one day.");
        expect(standingLabel(asked)).toBe(
            "Approve, and allow @exchange this in future",
        );
    });

    it("is said only while the request waits: once decided, the record's limits are what the user gave", () => {
        const given = deposit({
            state: "approved",
            standing: { each: "1.0000", total: "3.0000", days: 7 },
        });
        expect(standingWords(given)).toEqual([]);
        expect(standingOffer(given)).toEqual([]);
    });
});

describe("when Approve is live", () => {
    // Readings of one clock, in milliseconds.
    const SHOWN = 5_000;
    const LOADED = 4_200; // the page had focus from its load

    it("is not for the first second the request is on screen, and is after it", () => {
        expect(mayApprove(SHOWN, SHOWN, LOADED, true)).toBe(false);
        expect(mayApprove(SHOWN + 400, SHOWN, LOADED, true)).toBe(false);
        expect(mayApprove(SHOWN + 999, SHOWN, LOADED, true)).toBe(false);
        expect(mayApprove(SHOWN + 1_000, SHOWN, LOADED, true)).toBe(true);
        expect(mayApprove(SHOWN + 60_000, SHOWN, LOADED, true)).toBe(true);
        expect(settleLeft(SHOWN + 400, SHOWN, LOADED)).toBe(600);
        expect(settleLeft(SHOWN + 5_000, SHOWN, LOADED)).toBe(0);
    });

    it("starts its second again when the page comes back into view or regains focus", () => {
        const back = SHOWN + 30_000;
        expect(mayApprove(back - 1, SHOWN, LOADED, true)).toBe(true);
        expect(mayApprove(back, SHOWN, back, true)).toBe(false);
        expect(mayApprove(back + 999, SHOWN, back, true)).toBe(false);
        expect(mayApprove(back + 1_000, SHOWN, back, true)).toBe(true);
        expect(settleLeft(back + 250, SHOWN, back)).toBe(750);
    });

    it("is never while the page is not visible, nor with no request on screen", () => {
        expect(mayApprove(SHOWN + 60_000, SHOWN, LOADED, false)).toBe(false);
        expect(mayApprove(SHOWN + 60_000, null, LOADED, true)).toBe(false);
        expect(settleLeft(SHOWN + 60_000, null, LOADED)).toBe(1_000);
    });
});

describe("time left", () => {
    it("is whole minutes, zero when it is over", () => {
        expect(minutesLeft(deposit(), 1_800_000_000)).toBe(10);
        expect(minutesLeft(deposit(), 1_800_000_541)).toBe(1);
        expect(minutesLeft(deposit(), 1_800_000_600)).toBe(0);
        expect(minutesLeft(deposit(), 1_800_009_999)).toBe(0);
    });
});

describe("where the user is sent back", () => {
    const back = (path: string | null, app = "exchange") =>
        backAddress(path, app, HOST);

    it("is the path the plugin kept, on the asking app's own site", () => {
        expect(back("/trade?draft=7")).toBe(
            "https://exchange.psibase.localhost:8080/trade?draft=7",
        );
        expect(back("/")).toBe("https://exchange.psibase.localhost:8080/");
        expect(back("/a/../b#c")).toBe(
            "https://exchange.psibase.localhost:8080/b#c",
        );
    });

    it("is nowhere else, whatever the record says", () => {
        expect(back(null)).toBeUndefined();
        expect(back("")).toBeUndefined();
        expect(back("trade")).toBeUndefined();
        // Anything that names a site is not a path.
        expect(back("//evil.example/")).toBeUndefined();
        expect(back("/\\evil.example/")).toBeUndefined();
        expect(back("\\\\evil.example/")).toBeUndefined();
        expect(back("https://evil.example/")).toBeUndefined();
        expect(
            back("https://exchange.psibase.localhost:8080/"),
        ).toBeUndefined();
        expect(back("javascript:alert(1)")).toBeUndefined();
        expect(back(" /trade")).toBeUndefined();
        // No app, no site.
        expect(back("/trade", "")).toBeUndefined();
        // A page that is not on a subdomain has no sibling sites.
        expect(backAddress("/trade", "exchange", "localhost")).toBeUndefined();
    });
});

describe("what is left", () => {
    it("is said when the payment comes out of the user's own balance", () => {
        expect(balanceText(deposit(), "alice", "12.0000", 4)).toEqual({
            text: "You have 12.0000 psi. After this: 7.0000 psi.",
            enough: true,
        });
        expect(balanceText(deposit(), "alice", "5.0000", 4)?.text).toBe(
            "You have 5.0000 psi. After this: 0.0000 psi.",
        );
    });

    it("says when there is not enough", () => {
        expect(balanceText(deposit(), "alice", "3.0000", 4)).toEqual({
            text: "You have 3.0000 psi: not enough for this.",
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
                tag: 0,
                name: "",
            },
        });
        // The count that moves is the record's, never a reading of the decimal.
        expect(
            balanceText(deposit({ units: "" }), "alice", "12.0000", 4),
        ).toBeUndefined();
        expect(
            balanceText(deposit({ units: "130000" }), "alice", "12.0000", 4)
                ?.enough,
        ).toBe(false);
        expect(balanceText(fromEscrow, "alice", "12.0000", 4)).toBeUndefined();
    });
});

describe("an app asks to read the user's balances and accepted tokens", () => {
    const EMPTY = { trustee: "", beneficiary: "", kind: 0, tag: 0, name: "" };
    /** The exchange asks alice for the read grant: no token, no amount. */
    const read = (over: Partial<Asking> = {}): Asking =>
        deposit({
            what: "balances",
            token: 0,
            label: "",
            amount: "",
            units: "",
            from: EMPTY,
            to: EMPTY,
            ...over,
        });

    it("is decided on this page while it waits, and is nothing to show afterwards", () => {
        expect(screenFor(read(), "alice", NOW)).toEqual({
            kind: "decide",
            ask: read(),
        });
        expect(screenFor(read(), "alice", NOW + 601)).toEqual({
            kind: "over",
            ask: read(),
            how: "expired",
        });
        // Decided: the plugin keeps the answer, not the request.
        expect(screenFor(read({ state: "approved" }), "alice", NOW).kind).toBe(
            "unknown",
        );
        // Another account's is nothing here, as any request.
        expect(screenFor(read(), "bob", NOW).kind).toBe("unknown");
    });

    it("names the app and what is shared, in plain words", () => {
        expect(said(askWords, read(), "alice")).toBe(
            "@exchange wants to read, on this device: your balances; what waits for you to accept; which tokens you have accepted or rejected.",
        );
        expect(READ_SCOPE).toBe(
            "your balances; what waits for you to accept; which tokens you have accepted or rejected",
        );
        expect(approveLabel(read())).toBe("Let @exchange read these");
        const meaning = said(meaningWords, read(), "alice");
        expect(meaning).toContain("Nothing is moved");
        expect(meaning).toContain("not what others hold for you");
        // It is the app whose view asked that is named, and the plugin
        // that carried it is said too.
        expect(said(askWords, read({ sender: "helper" }), "alice")).toContain(
            "@exchange wants to read",
        );
    });

    it("promises nothing about where the data goes afterwards", () => {
        const all = [
            said(askWords, read(), "alice"),
            said(meaningWords, read(), "alice"),
            plain(readDecidedWords(read(), true)),
        ]
            .join(" ")
            .toLowerCase();
        for (const promise of ["never leave", "cannot leave", "stays on", "private", "safe"])
            expect(all).not.toContain(promise);
    });

    it("says what was decided, and where it is taken back", () => {
        expect(plain(readDecidedWords(read(), true))).toBe(
            '@exchange can now read, on this device: your balances; what waits for you to accept; which tokens you have accepted or rejected. You take this back in the wallet\'s Settings, under "Apps that can read your balances".',
        );
        expect(plain(readDecidedWords(read(), false))).toContain(
            "@exchange reads nothing of yours.",
        );
    });
});

describe("what the approval page calls a token", () => {
    it("is what the wallet's plugin worked out: an unnamed token of another issuer is <issuer>.#<number>, never the number alone", () => {
        // (The owner's case: the Exchange's page showed `maker.#3`, and
        // the wallet's approval page must say the same.)
        expect(labelOf({ label: "maker.#3" }, 3)).toBe("maker.#3");
        expect(labelOf({ label: "bridge-a.btc-main" }, 4)).toBe("bridge-a.btc-main");
        // Only a token the plugin could not read is called by its number.
        expect(labelOf(null, 9)).toBe("#9");
        expect(labelOf(undefined, 9)).toBe("#9");
    });
    it("is in the question itself", () => {
        const words = `${"1.5000"} ${labelOf({ label: "maker.#3" }, 3)}`;
        expect(words).toBe("1.5000 maker.#3");
    });
});

describe("whose session the approval page is under", () => {
    it("draws a request only when the wallet's own host is entered as the account the request was made as", () => {
        expect(mayDraw("alice", "alice")).toBe(true);
        // Another account, nobody, a host that could not be asked, an address that names nobody.
        expect(mayDraw("bob", "alice")).toBe(false);
        expect(mayDraw(null, "alice")).toBe(false);
        expect(mayDraw(undefined, "alice")).toBe(false);
        expect(mayDraw("", "alice")).toBe(false);
        expect(mayDraw("alice", undefined)).toBe(false);
        expect(mayDraw(null, undefined)).toBe(false);
        // Exact: no case folding, no prefix.
        expect(mayDraw("alice", "Alice")).toBe(false);
        expect(mayDraw("alice2", "alice")).toBe(false);
    });
    it("says one line instead: who the wallet is open as here, and who was asked for", () => {
        const text = (words: ReturnType<typeof notOpenAs>) =>
            words.map((w) => (typeof w === "string" ? w : `@${w.account}`)).join("");
        expect(text(notOpenAs("bob", "alice"))).toBe("The wallet is open as @bob here, not as @alice.");
        expect(text(notOpenAs(null, "alice"))).toBe("The wallet is open as nobody here, not as @alice.");
        expect(text(notOpenAs(undefined, "alice"))).toBe("The wallet is open as nobody here, not as @alice.");
        expect(text(notOpenAs(null, undefined))).toBe("The wallet is open as nobody here.");
    });
});

// gofractally/psibase#3337: the account in the address (`&user=`) is anybody's word. The page that may draw nothing
// of a request repeated it in its line and on its button ("Open the wallet as @<the name>") for any well-formed
// name. It is named only if this device knows it: the same test `switchFirst` asks (`knownHere`).
describe("an account from the address is named only if this device knows it", () => {
    /** That screen as a person reads it: the line, the button's label (null: nothing to press) and where the button leads. */
    const screen = (...args: Parameters<typeof notOpenAsScreen>) => {
        const { line, button } = notOpenAsScreen(...args);
        return { line: plain(line), button: button?.label ?? null, ...(button ? { switchTo: button.switchTo } : {}) };
    };
    const CHOOSER = { button: "Choose the account", switchTo: undefined };

    it("THE TEST: the account this page's plugin runs as, or one connected to the wallet on this device, and no other", () => {
        expect(knownHere("bob", "alice", ["alice", "bob"])).toBe(true);
        expect(knownHere("alice", "alice", [])).toBe(true);
        expect(knownHere("mallory", "alice", ["alice", "bob"])).toBe(false);
        // (Exact: a longer name that holds a known one is not it, nor a shorter one.)
        expect(knownHere("bob2", "alice", ["bob"])).toBe(false);
        expect(knownHere("bo", "alice", ["bob"])).toBe(false);
    });

    it("AN ACCOUNT THE DEVICE DOES NOT KNOW IS NOT REPEATED: the line says only who the wallet is open as, and the button opens the ordinary chooser", () => {
        expect(screen("alice", "mallory", "alice", ["alice", "bob"], false)).toEqual({ line: "The wallet is open as @alice here.", ...CHOOSER });
    });

    it("an account connected to the wallet on this device is named and offered: as it was", () => {
        expect(screen("alice", "bob", "alice", ["alice", "bob"], false)).toEqual({
            line: "The wallet is open as @alice here, not as @bob.",
            button: "Open the wallet as @bob",
            switchTo: "bob",
        });
    });

    it("the page's own account is known without any list: named and offered where the wallet's host is entered as another", () => {
        expect(screen("bob", "alice", "alice", [], false)).toEqual({
            line: "The wallet is open as @bob here, not as @alice.",
            button: "Open the wallet as @alice",
            switchTo: "alice",
        });
    });

    it("no account at all (none in the address, and the page is nobody's): no account is put in its place, and the button opens the ordinary chooser, as it was", () => {
        expect(screen("alice", undefined, null, ["bob"], false)).toEqual({ line: "The wallet is open as @alice here.", ...CHOOSER });
    });

    it("THE LIST NOT TO BE HAD IS NO ACCOUNT KNOWN BY IT: an account that may well be connected is not named", () => {
        expect(screen("alice", "bob", "alice", [], false)).toEqual({ line: "The wallet is open as @alice here.", ...CHOOSER });
    });

    it("IN THE DOCK the line follows the same rule, and nothing is offered to press", () => {
        expect(screen("alice", "mallory", "alice", ["alice", "bob"], true)).toEqual({ line: "The wallet is open as @alice here.", button: null });
        expect(screen("alice", "bob", "alice", ["alice", "bob"], true)).toEqual({ line: "The wallet is open as @alice here, not as @bob.", button: null });
    });

    it("the screen that asks for a switch first names the same accounts and no other: one test for both screens", () => {
        const cases = [
            ["bob", ["alice", "bob"], "bob"],
            ["mallory", ["alice", "bob"], null],
            ["bob", [], null],
        ] as const;
        for (const [hinted, connected, named] of cases) {
            expect(switchFirst(hinted, "alice", [...connected])).toEqual({ kind: "another-user", askedOf: named, openAs: "alice" });
            expect(screen("carol", hinted, "alice", connected, false).switchTo).toBe(named ?? undefined);
        }
    });
});
