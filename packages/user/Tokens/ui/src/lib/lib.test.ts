import { describe, expect, it } from "vitest";

import { describeActivity, sameAccount } from "./activity";
import {
    byteLength,
    commaHint,
    exampleAmount,
    formatAmount,
    fromUnits,
    isZero,
    largestAmount,
    normalizeAmount,
    notAnAmount,
    plainAmount,
    sumAmounts,
    toUnits,
} from "./decimal";
import { mergeHead } from "./history-merge";
import {
    FROM_WALLET,
    buildRequestLink,
    custodyLink,
    daysText,
    invoiceReturn,
    openedByLink,
    parseCustody,
    parseInvoice,
    parsePermissionRequest,
    parseRequest,
} from "./request-link";
import {
    balancesKeptByIssuer,
    cancellation,
    issuerRights,
    termsUrl,
    PROXY,
    proxyWords,
} from "./issuer";
import type { Wallet } from "./schemas";
import {
    acceptedIn,
    MAX_TOKEN_LABEL_LENGTH,
    TOKEN_NAME_PATTERN,
    notIssuersToken,
    followsToken,
    isFuel,
    listedBalances,
    noteTokens,
    noteWalletTokens,
    tokenCalled,
    spendable,
    stateOf,
    tokenInitial,
    tokenName,
    waitingToClaim,
    withFuelCredit,
} from "./wallet";

describe("amounts", () => {
    it("reads what a person types", () => {
        expect(toUnits("1.5", 4)).toBe(15000n);
        expect(toUnits(" 1,000 ", 2)).toBe(100000n);
        expect(toUnits(".5", 1)).toBe(5n);
        expect(toUnits("7", 0)).toBe(7n);
        expect(toUnits("7.", 0)).toBe(7n);
        expect(toUnits("1,000.5", 2)).toBe(100050n);
        expect(toUnits("12,345,678", 0)).toBe(12345678n);
    });

    it("never reads a comma as anything but a thousands separator", () => {
        // A keyboard that writes decimals with a comma: not fifteen.
        expect(toUnits("1,5", 4)).toBeNull();
        expect(toUnits(",5", 4)).toBeNull();
        expect(toUnits("1,0000", 4)).toBeNull();
        expect(toUnits("1,000,", 4)).toBeNull();
        expect(toUnits("1000,000", 4)).toBeNull();
        expect(toUnits("1.000,5", 4)).toBeNull();
        expect(toUnits("1.5,000", 4)).toBeNull();
        expect(normalizeAmount("1,5", 4)).toBeNull();
        expect(commaHint("1,5")).toMatch(/comma only groups thousands/);
        expect(commaHint("1,000.5")).toBeNull();
        expect(commaHint("1.5")).toBeNull();
        expect(notAnAmount("1,5", 4)).toMatch(/comma/);
        expect(notAnAmount("x", 4)).toBe(
            "Enter a number with at most 4 decimal places.",
        );
        expect(notAnAmount("x", 0)).toBe("Enter a whole number.");
        expect(notAnAmount("x")).toBe("Enter a number.");
    });

    it("reads an amount for a token whose decimal places are not known", () => {
        expect(plainAmount(".1")).toBe("0.1");
        expect(plainAmount("1.")).toBe("1");
        expect(plainAmount(" 1,000.50 ")).toBe("1000.50");
        expect(plainAmount("12")).toBe("12");
        expect(plainAmount(".")).toBeNull();
        expect(plainAmount("")).toBeNull();
        expect(plainAmount("1,5")).toBeNull();
        expect(plainAmount("lots")).toBeNull();
    });

    it("refuses what the token cannot hold", () => {
        expect(toUnits("", 4)).toBeNull();
        expect(toUnits(".", 4)).toBeNull();
        expect(toUnits("-1", 4)).toBeNull();
        expect(toUnits("1e3", 4)).toBeNull();
        expect(toUnits("1.23", 1)).toBeNull();
        expect(toUnits("18446744073709551616", 0)).toBeNull();
        expect(toUnits("18446744073709551615", 0)).toBe(18446744073709551615n);
    });

    it("writes exactly the token's decimal places", () => {
        expect(fromUnits(15000n, 4)).toBe("1.5000");
        expect(fromUnits(5n, 4)).toBe("0.0005");
        expect(fromUnits(0n, 2)).toBe("0.00");
        expect(fromUnits(42n, 0)).toBe("42");
        expect(normalizeAmount("1.5", 4)).toBe("1.5000");
        expect(normalizeAmount("x", 4)).toBeNull();
        expect(largestAmount(18)).toBe("18.446744073709551615");
    });

    it("keeps every digit of a large amount", () => {
        expect(normalizeAmount("12345678901.12345678", 8)).toBe(
            "12345678901.12345678",
        );
    });

    it("formats and recognises zero", () => {
        expect(formatAmount("1234567.8900")).toBe("1,234,567.8900");
        expect(formatAmount("999")).toBe("999");
        expect(exampleAmount(0)).toBe("1,250");
        expect(exampleAmount(4)).toBe("1,250.5000");
        expect(isZero("0.0000")).toBe(true);
        expect(isZero("0.0100")).toBe(false);
    });

    it("adds amounts of one token exactly, and writes the sum as the token does", () => {
        expect(sumAmounts(["0.1000", "0.2000"], 4)).toBe("0.3000");
        expect(sumAmounts(["25.5000", "4.0000", "0.0001"], 4)).toBe("29.5001");
        expect(sumAmounts(["3", "4"], 0)).toBe("7");
        expect(sumAmounts([], 2)).toBe("0.00");
        // More than a double holds exactly.
        expect(sumAmounts(["9007199254740993.01", "0.01"], 2)).toBe(
            "9007199254740993.02",
        );
    });

    it("counts a memo in bytes", () => {
        expect(byteLength("abc")).toBe(3);
        expect(byteLength("é")).toBe(2);
    });
});

describe("payment request links", () => {
    it("round-trips", () => {
        const link = buildRequestLink("https://tokens.example.com", {
            to: "alice",
            token: 3,
            amount: "1.50",
            memo: "lunch & coffee",
        });
        const url = new URL(link);
        expect(url.pathname).toBe("/send");
        expect(parseRequest(url.searchParams)).toEqual({
            to: "alice",
            token: 3,
            amount: "1.50",
            memo: "lunch & coffee",
        });
    });

    it("takes an amount written without the zero before the point", () => {
        const amount = (text: string) =>
            parseRequest(new URLSearchParams({ amount: text })).amount;
        expect(amount(".1")).toBe("0.1");
        expect(amount(".0500")).toBe("0.0500");
        expect(amount("0.1")).toBe("0.1");
        expect(amount("12")).toBe("12");
        // Not amounts: a point alone, nothing after the point, two points.
        expect(amount(".")).toBeUndefined();
        expect(amount("1.")).toBeUndefined();
        expect(amount("1..2")).toBeUndefined();
        expect(amount(".1.2")).toBeUndefined();
    });

    it("drops what does not have the right form", () => {
        expect(
            parseRequest(
                new URLSearchParams({
                    to: "Not An Account",
                    token: "-1",
                    amount: "lots",
                    memo: "x".repeat(81),
                }),
            ),
        ).toEqual({});
        expect(parseRequest(new URLSearchParams({ token: "0" }))).toEqual({});
    });

    it("takes a token by its number only: a name in a link is dropped", () => {
        expect(parseRequest(new URLSearchParams({ token: "7" }))).toEqual({
            token: 7,
        });
        for (const token of ["alice.gold", "psi", "#7", "7x", "4294967296"]) {
            expect(parseRequest(new URLSearchParams({ token })), token).toEqual({});
        }
    });
});

describe("describeActivity", () => {
    type Effect = "neither" | "incoming" | "outgoing";
    /** A place: who held it, and for whom. One name: that account's balance. */
    type Place = string | [holder: string, owner: string];
    const place = (p: Place) => (typeof p === "string" ? [p, p] : p);
    const entry = (
        kind: string,
        from: Place,
        to: Place,
        effect: Effect = "neither",
    ) => ({
        kind,
        fromHolder: place(from)[0],
        fromOwner: place(from)[1],
        toHolder: place(to)[0],
        toOwner: place(to)[1],
        effect,
        amount: "5.0000",
    });
    // The token's own two addresses (unissued, retired) are its issuer's.
    const issuers: Place = ["carol", "carol"];
    /** As alice reads it. */
    const say = (...args: Parameters<typeof entry>) =>
        describeActivity(entry(...args), "alice");
    const title = (...args: Parameters<typeof entry>) => say(...args).title;

    it("says who and which way", () => {
        expect(say("transferred", "alice", "bob", "outgoing")).toEqual({
            title: "Sent to bob",
            effect: "out",
        });
        expect(say("transferred", "bob", "alice", "incoming")).toEqual({
            title: "Received from bob",
            effect: "in",
        });
        expect(say("minted", issuers, "alice", "incoming").title).toBe(
            "Minted",
        );
        expect(say("burned", "alice", issuers, "outgoing").title).toBe(
            "Burned",
        );
        // As the issuer reads a holder's burn.
        expect(
            describeActivity(entry("burned", "bob", issuers), "carol").title,
        ).toBe("Burned by bob");
    });

    // gofractally/psibase#2608. An account whose name is hashed has two
    // texts: its spelling, and the `#` text of its number. The fault this
    // catches: an entry's accounts held to the user by their LETTERS, so
    // that a user signed in under a hashed name reads what they sent as
    // "Received from #...": seen so before `sameAccount`.
    it("tells what is a hashed user's own by the account's number", () => {
        // The same account (the chain's coder hashes this name).
        const [spelling, number] = ["tkbznonku", "#lahl5g6q6hxia"];
        // Another hashed account, which nothing has a spelling for.
        const other = "#jadqsqvdfy6aa";
        expect(sameAccount(spelling, number)).toBe(true);
        expect(sameAccount(number, spelling)).toBe(true);
        expect(sameAccount(spelling, other)).toBe(false);
        expect(sameAccount(number, other)).toBe(false);
        expect(sameAccount("alice", "bob")).toBe(false);
        expect(sameAccount("", "")).toBe(true);
        expect(sameAccount("", number)).toBe(false);

        const mine = (...args: Parameters<typeof entry>) =>
            describeActivity(entry(...args), spelling).title;
        // An entry that holds the user as the text of its number.
        expect(mine("transferred", number, "bob", "outgoing")).toBe(
            "Sent to bob",
        );
        expect(mine("transferred", "bob", number, "incoming")).toBe(
            "Received from bob",
        );
        expect(mine("credited", number, [number, "bob"], "outgoing")).toBe(
            "Sent to bob, for them to accept",
        );
        expect(mine("held", number, [other, number])).toBe(
            `Deposited with ${other}`,
        );
        expect(mine("burned", number, issuers, "outgoing")).toBe("Burned");
        // And as the plugin's live answers hold it: as the spelling.
        expect(mine("transferred", spelling, other, "outgoing")).toBe(
            `Sent to ${other}`,
        );
        // Somebody else's stays somebody else's.
        expect(mine("transferred", other, "bob")).toBe(
            `Received from ${other}`,
        );
    });

    it("words a transfer that waits from each side", () => {
        // alice sent bob one that waits: alice holds it for bob.
        const hers: Place = ["alice", "bob"];
        expect(say("credited", "alice", hers, "outgoing")).toEqual({
            title: "Sent to bob, for them to accept",
            effect: "out",
        });
        expect(say("debited", hers, "bob")).toEqual({
            title: "bob accepted your transfer",
            effect: "none",
        });
        expect(say("returned", hers, "alice", "incoming")).toEqual({
            title: "Transfer to bob came back",
            effect: "in",
        });
        // bob sent alice one.
        const his: Place = ["bob", "alice"];
        expect(say("credited", "bob", his)).toEqual({
            title: "bob sent this, for you to accept",
            effect: "none",
        });
        expect(say("debited", his, "alice", "incoming")).toEqual({
            title: "Received from bob",
            effect: "in",
        });
        expect(say("returned", his, "bob")).toEqual({
            title: "Transfer from bob went back",
            effect: "none",
        });
    });

    it("does not tell a bystander that a transfer was sent to them", () => {
        // The exchange pays carol out of what it holds for alice, and
        // carol has yet to accept: alice is told because it was hers.
        expect(
            title("credited", ["exchange", "alice"], ["exchange", "carol"]),
        ).toBe(
            "exchange sent carol 5.0000 out of what it held for you, for them to accept",
        );
        // bob passes on, to carol, a transfer alice sent him that waited.
        expect(title("credited", ["alice", "bob"], ["bob", "carol"])).toBe(
            "bob sent carol 5.0000 out of what you held for them, for them to accept",
        );
    });

    it("words what the issuer took by where it was taken from", () => {
        expect(say("taken", "alice", issuers, "outgoing")).toEqual({
            title: "Taken by the issuer",
            effect: "out",
        });
        expect(title("taken", "bob", issuers)).toBe("Taken from bob");
        // Not from a balance: nobody's balance moves.
        expect(say("taken", ["alice", "bob"], issuers)).toEqual({
            title: "The issuer took 5.0000 you held for bob",
            effect: "none",
        });
        expect(title("taken", ["exchange", "alice"], issuers)).toBe(
            "The issuer took 5.0000 that exchange held for you",
        );
        expect(title("taken", ["exchange", "bob"], issuers)).toBe(
            "Taken from what exchange held for bob",
        );
    });

    it("says fuel is fuel: bought, given, and paid from", () => {
        const hers: Place = ["vserver", "alice"];
        expect(say("fueled", "alice", hers, "outgoing")).toEqual({
            title: "Fuel refill",
            effect: "out",
        });
        expect(say("fueled", "genesis", hers)).toEqual({
            title: "Fuel refill from genesis",
            effect: "none",
        });
        // Not from a balance: who paid is not known.
        expect(title("fueled", ["exchange", "alice"], hers)).toBe(
            "Fuel refill",
        );
        const bobs: Place = ["vserver", "bob"];
        expect(title("fueled", "alice", bobs, "outgoing")).toBe(
            "Bought fuel for bob",
        );
        expect(title("fueled", "carol", bobs)).toBe(
            "carol bought fuel for bob",
        );
        expect(say("fuel-used", hers, "vserver")).toEqual({
            title: "vserver took your fuel into your credit with it",
            effect: "none",
        });
        expect(title("fuel-used", bobs, "vserver")).toBe(
            "vserver took the fuel of bob into its credit",
        );
        expect(say("fuel-returned", "vserver", hers)).toEqual({
            title: "vserver gave fuel back",
            effect: "none",
        });
        expect(title("fuel-returned", "vserver", bobs)).toBe(
            "vserver gave fuel back to bob",
        );
    });

    it("tells a deposit from each side", () => {
        const hers: Place = ["exchange", "alice"];
        // alice deposits her own with the exchange.
        expect(say("held", "alice", hers, "outgoing")).toEqual({
            title: "Deposited with exchange",
            effect: "out",
        });
        // The exchange sets its own aside for alice.
        expect(say("held", "exchange", hers)).toEqual({
            title: "exchange now holds 5.0000 for you",
            effect: "none",
        });
        // carol pays into what the exchange holds for alice.
        expect(title("held", "carol", hers)).toBe(
            "carol added 5.0000 to what exchange holds for you",
        );
        // alice pays into what the resource service holds for bob.
        expect(say("held", "alice", ["vserver", "bob"], "outgoing")).toEqual({
            title: "Paid into what vserver holds for bob",
            effect: "out",
        });
        // alice is the one who holds.
        const forBob: Place = ["alice", "bob"];
        expect(title("held", "alice", forBob, "outgoing")).toBe(
            "You set aside 5.0000 as held for bob",
        );
        expect(title("held", "bob", forBob)).toBe(
            "bob deposited 5.0000 with you",
        );
        expect(title("held", "carol", forBob)).toBe(
            "carol added 5.0000 to what you hold for bob",
        );
        // And her own savings.
        expect(title("held", "alice", ["alice", "alice"], "outgoing")).toBe(
            "You set aside 5.0000 for yourself",
        );
    });

    it("says where what left an escrow went, and not who moved it", () => {
        const hers: Place = ["exchange", "alice"];
        // Into alice's own balance: a withdrawal, or a payout.
        expect(say("released", hers, "alice", "incoming")).toEqual({
            title: "Taken into your balance from exchange",
            effect: "in",
        });
        // Into the exchange's balance: it took it, or she gave it up.
        expect(say("released", hers, "exchange")).toEqual({
            title: "5.0000 that exchange held for you went to exchange's own balance",
            effect: "none",
        });
        // What was held for alice went to carol; what was held for bob
        // came to alice.
        expect(title("released", hers, "carol")).toBe(
            "5.0000 that exchange held for you went to carol",
        );
        expect(
            say("released", ["exchange", "bob"], "alice", "incoming"),
        ).toEqual({
            title: "Received from what exchange held for bob",
            effect: "in",
        });
        // alice is the one who held.
        const forBob: Place = ["alice", "bob"];
        expect(say("released", forBob, "alice", "incoming")).toEqual({
            title: "5.0000 you held for bob came back to your balance",
            effect: "in",
        });
        expect(title("released", forBob, "bob")).toBe(
            "5.0000 you held for bob went to their balance",
        );
        expect(title("released", forBob, "carol")).toBe(
            "5.0000 you held for bob went to carol",
        );
        expect(title("released", ["alice", "alice"], "alice", "incoming")).toBe(
            "5.0000 you had set aside came back to your balance",
        );
    });

    it("says what a person saw after 7 arrived through the bridge, with nothing of the bridge's own holdings", () => {
        // The bridge pays an arrival from what it holds for itself and
        // from what it newly issues: either way, to the person, the
        // bridge now holds that much for them.
        expect(title("moved", ["bridge", "bridge"], ["bridge", "alice"])).toBe(
            "bridge now holds 5.0000 for you",
        );
        expect(title("held", "bridge", ["bridge", "alice"])).toBe(
            "bridge now holds 5.0000 for you",
        );
        // And taking it: into their balance, from the app by its name.
        expect(title("released", ["bridge", "alice"], "alice", "incoming")).toBe(
            "Taken into your balance from bridge",
        );
        for (const [kind, from, to] of [
            ["moved", ["bridge", "bridge"], ["bridge", "alice"]],
            ["held", "bridge", ["bridge", "alice"]],
            ["released", ["bridge", "alice"], "alice"],
        ] as const)
            expect(title(kind, from as Place, to as Place)).not.toMatch(
                /held for bridge|bridge held for bridge/,
            );
    });

    it("tells a move between two escrows, of one holder or of two", () => {
        // One holder: an exchange fills a trade.
        expect(
            say("moved", ["exchange", "bob"], ["exchange", "alice"]),
        ).toEqual({
            title: "5.0000 that exchange held for bob is now held for you",
            effect: "none",
        });
        expect(title("moved", ["exchange", "alice"], ["exchange", "bob"])).toBe(
            "5.0000 that exchange held for you is now held for bob",
        );
        expect(title("moved", ["alice", "bob"], ["alice", "carol"])).toBe(
            "5.0000 you held for bob is now held for carol",
        );
        expect(
            title("moved", ["exchange", "alice"], ["exchange", "alice"]),
        ).toBe(
            "5.0000 that exchange held for you was moved between two escrows",
        );
        // Two holders: bob puts a transfer alice sent him, still waiting,
        // into what the exchange holds for him. Each of the three reads
        // something true.
        const entryOf = entry("moved", ["alice", "bob"], ["exchange", "bob"]);
        expect(describeActivity(entryOf, "alice").title).toBe(
            "5.0000 you held for bob is now held by exchange for bob",
        );
        expect(describeActivity(entryOf, "bob").title).toBe(
            "5.0000 that alice held for you is now held by exchange for you",
        );
        expect(describeActivity(entryOf, "exchange").title).toBe(
            "5.0000 that alice held for bob is now held by you for bob",
        );
    });
});

describe("mergeHead", () => {
    const item = (cursor: string) => ({ cursor });
    const page = (cursors: string[], next = "") => ({
        items: cursors.map(item),
        next,
    });

    it("puts new entries in front and keeps the later pages", () => {
        const old = {
            pages: [page(["c", "b"], "b"), page(["a"])],
            pageParams: ["", "b"],
        };
        const merged = mergeHead(old, page(["e", "d", "c"], "c"));
        expect(merged.pages[0].items.map((i) => i.cursor)).toEqual([
            "e",
            "d",
            "c",
            "b",
        ]);
        expect(merged.pages[0].next).toBe("b");
        expect(merged.pages[1]).toBe(old.pages[1]);
    });

    it("changes nothing when there is nothing new", () => {
        const old = { pages: [page(["b", "a"])], pageParams: [""] };
        expect(mergeHead(old, page(["b", "a"]))).toBe(old);
    });

    it("starts over when the new page does not reach what is shown", () => {
        const old = { pages: [page(["b", "a"])], pageParams: [""] };
        const fresh = page(["z", "y"], "y");
        expect(mergeHead(old, fresh)).toEqual({
            pages: [fresh],
            pageParams: [""],
        });
    });

    it("fills an empty list", () => {
        const old = { pages: [page([])], pageParams: [""] };
        expect(
            mergeHead(old, page(["a"])).pages[0].items.map((i) => i.cursor),
        ).toEqual(["a"]);
        expect(mergeHead(undefined, page(["a"])).pages).toHaveLength(1);
    });
});

describe("the wallet a plugin answers with", () => {
    const token = (id: number, name: string) => ({
        id,
        precision: 4,
        // (As the plugin answers: what its issuer named it, and what it
        // is called.)
        name,
        label: name ? `carol.${name}` : `carol.#${id}`,
        issuer: "carol",
        unrecallable: false,
        unfreezable: false,
        approvesHolders: false,
        openToAll: false,
        issuerSeesAll: false,
        keepsHistory: false,
        uncancellable: false,
        proxies: 0,
        mayProxy: 0,
        cancelled: 0,
        issued: "100.0000",
        retired: "0.0000",
        maxIssued: "1000.0000",
        icon: "",
    });
    const balance = (tokenId: number, amount: string, state: string) => ({
        tokenId,
        amount,
        heldForMe: "0.0000",
        heldForOthers: "0.0000",
        state,
        frozen: false,
        accepted: true,
    });
    const answer = (balances: unknown[]) => ({
        user: "alice",
        block: 7,
        tokens: [token(1, "cfe"), token(2, "")],
        balances,
        pending: [],
        heldForMe: [],
        moreBalances: false,
        morePending: false,
        moreHeld: false,
    });
    const parse = (balances: unknown[]): Wallet =>
        answer(balances) as Wallet;

    it("says what the user does with each token", () => {
        const wallet = parse([
            balance(1, "5.0000", "accept"),
            balance(2, "0.0000", "reject"),
        ]);
        expect(stateOf(wallet, 1)).toBe("accept");
        expect(stateOf(wallet, 2)).toBe("reject");
        // No record of a token: its transfers wait to be accepted.
        expect(stateOf(wallet, 3)).toBe("ask");
    });

    it("lists the tokens the user has or chose to accept, and sends only what they have", () => {
        const wallet = parse([
            balance(1, "5.0000", "ask"),
            // Chosen, none yet: listed, nothing to send.
            balance(2, "0.0000", "accept"),
            // Only something waiting, and only a refusal: neither is listed.
            {
                ...balance(3, "0.0000", "ask"),
                heldForMe: "2.0000",
                accepted: false,
            },
            balance(4, "0.0000", "reject"),
        ]);
        expect(listedBalances(wallet).map((b) => b.tokenId)).toEqual([1, 2]);
        expect(spendable(wallet).map((b) => b.tokenId)).toEqual([1]);
    });

    it("knows which tokens the user has accepted: those it has a balance of, empty or not", () => {
        const wallet = parse([
            balance(1, "5.0000", "ask"),
            // Accepted, and nothing in it yet.
            balance(2, "0.0000", "ask"),
            // Something waits, and the token is not accepted.
            {
                ...balance(3, "0.0000", "ask"),
                heldForMe: "2.0000",
                accepted: false,
            },
        ]);
        expect(acceptedIn(wallet, 1)).toBe(true);
        expect(acceptedIn(wallet, 2)).toBe(true);
        expect(acceptedIn(wallet, 3)).toBe(false);
        // No line of the token at all: not accepted.
        expect(acceptedIn(wallet, 9)).toBe(false);
    });

    it("says each right of a token's issuer, held or given up, in the same six sentences", () => {
        const plain = token(1, "cfe");
        const rights = (t: typeof plain) =>
            Object.fromEntries(issuerRights(t).map((r) => [r.key, r]));
        expect(issuerRights(plain).map((r) => r.key)).toEqual([
            "proxies",
            "take",
            "freeze",
            "cancel",
            "holders",
            "sees",
        ]);
        const all = rights(plain);
        expect(all.take.held && all.freeze.held && all.holders.held).toBe(true);
        expect(all.take.text).toContain("can take funds from any address");
        expect(all.freeze.text).toContain("can freeze");
        expect(all.holders.text).toContain("Anyone may hold it");
        expect(all.sees.held).toBe(false);
        expect(all.sees.text).toContain(
            "cannot see your balance and transfers",
        );

        const given = rights({
            ...plain,
            unrecallable: true,
            unfreezable: true,
            openToAll: true,
            issuerSeesAll: true,
        });
        expect(given.take.held || given.freeze.held || given.holders.held).toBe(
            false,
        );
        expect(given.take.text).toContain("gave up taking funds");
        expect(given.freeze.text).toContain("gave up freezing");
        expect(given.holders.text).toContain(
            "no say over who may hold it, for good",
        );
        expect(given.sees.text).toBe(
            "The issuer can see your balance and transfers of this token.",
        );
        expect(
            rights({ ...plain, approvesHolders: true }).holders.text,
        ).toContain("The issuer chooses who may hold it");
    });

    it("says of a proxied token that only its interface is guaranteed, and what is asked of its issuer", () => {
        const plain = token(1, "cfe");
        const rights = (t: typeof plain) =>
            Object.fromEntries(issuerRights(t).map((r) => [r.key, r]));
        const all = rights(plain);
        expect(all.proxies.held).toBe(false);
        expect(all.proxies.text).toContain("network's own rules run this token");
        expect(all.cancel.text).toBe(
            "The issuer can cancel this token; balances are then gone.",
        );
        expect(rights({ ...plain, uncancellable: true }).cancel.text).toContain(
            "gave up cancelling",
        );
        const run = rights({
            ...plain,
            issuerSeesAll: true,
            proxies: PROXY.transfer,
            mayProxy: PROXY.transfer | PROXY.read,
        });
        expect(run.proxies.held).toBe(true);
        expect(run.proxies.text).toContain(
            "this token is run by its issuer's contract; the network guarantees only its interface",
        );
        expect(run.proxies.text).toContain("Asked now about: transfers.");
        expect(run.proxies.text).toContain(
            "May come to be asked about: transfers, balances.",
        );
        expect(proxyWords(0)).toBe("nothing");
        expect(balancesKeptByIssuer({ ...plain, proxies: PROXY.read })).toBe(
            true,
        );
        expect(balancesKeptByIssuer(plain)).toBe(false);
    });

    it("lets the issuer remove a cancelled token at once and anyone from the deadline", () => {
        const plain = token(1, "cfe");
        const rights = (t: typeof plain) =>
            Object.fromEntries(issuerRights(t).map((r) => [r.key, r]));
        const gone = { ...plain, cancelled: 1000 };
        expect(cancellation(plain, "bob", 2000).cancelled).toBe(false);
        expect(cancellation(gone, "bob", 999).canRemove).toBe(false);
        expect(cancellation(gone, "bob", 1000).canRemove).toBe(true);
        expect(cancellation(gone, plain.issuer, 5).canRemove).toBe(true);
        expect(cancellation(gone, null, 5).canRemove).toBe(false);
        expect(rights(gone).cancel.text).toContain("has cancelled this token");
    });

    it("builds a token's terms address on its issuer's host, by the token's own name or else its number, keeping the port", () => {
        // The network's token: `psi`, issued by the account `psi`.
        expect(
            termsUrl(
                "psi",
                { id: 1, name: "psi" },
                "https://tokens.psibase.localhost:8080/token/1",
            ),
        ).toBe("https://psi.psibase.localhost:8080/token/psi/terms");
        // The token's own name, not what it is called (its label).
        const savings = {
            ...parse([]).tokens[0],
            id: 5,
            name: "usd-savings",
            label: "mybank.usd-savings",
        };
        expect(termsUrl("mybank", savings, "https://tokens.net.test/")).toBe(
            "https://mybank.net.test/token/usd-savings/terms",
        );
        // A token its issuer has not named: by its number. Nothing of the
        // page it is built on is carried along.
        expect(
            termsUrl("carol", { id: 3, name: "" }, "https://tokens.example.org/send?to=x#y"),
        ).toBe("https://carol.example.org/token/3/terms");
        expect(
            termsUrl("fee-issuer", { ...parse([]).tokens[1], id: 9 }, "https://tokens.net.test/"),
        ).toBe("https://fee-issuer.net.test/token/9/terms");
    });

    it("names a token as the plugin does: by its label, exactly as given", () => {
        noteTokens(parse([]).tokens);
        expect(tokenName(1)).toBe("carol.cfe");
        expect(tokenName(2)).toBe("carol.#2");
        // (The disc's letter is the name's first, as written: nothing is
        // put in capitals. A token with no name has none.)
        expect([tokenInitial(1), tokenInitial(2)]).toEqual(["c", ""]);
        noteTokens([
            { ...parse([]).tokens[1], id: 5, name: "usd-savings", label: "mybank.usd-savings" },
            // (The token `psi` of the account `psi` is called `psi`.)
            { ...parse([]).tokens[1], id: 6, name: "psi", label: "psi", issuer: "psi" },
        ]);
        expect([tokenName(5), tokenInitial(5)]).toEqual(["mybank.usd-savings", "u"]);
        expect([tokenName(6), tokenInitial(6)]).toEqual(["psi", "p"]);
        // Never told about it.
        expect(tokenName(77)).toBe("Token #77");
    });

    it("follows the labels of the wallet's own tokens, and of no others", () => {
        noteWalletTokens(parse([]).tokens);
        expect([followsToken(1), followsToken(2), followsToken(9)]).toEqual([
            true,
            true,
            false,
        ]);
        // A token read on its own is named, and has to be read again to
        // know that it is still called that.
        noteTokens([
            { ...parse([]).tokens[0], id: 9, name: "tea", label: "dave.tea" },
        ]);
        expect(tokenName(9)).toBe("dave.tea");
        expect(followsToken(9)).toBe(false);
        // The next wallet no longer mentions token 2.
        noteWalletTokens([parse([]).tokens[0]]);
        expect(followsToken(2)).toBe(false);
    });

    it("knows what a person may type for a token", () => {
        for (const ok of [
            "3",
            "#3",
            // One word: the token of that name issued by the account of
            // that name. Capitals are the plugin's to read as small.
            "psi",
            "PSI",
            "alice.gold",
            "mybank.usd-savings",
            "bridge-a.btc-main",
            "alice.#7",
            // (The longest name: 18 characters.)
            "alice.abcdefghijklmnopqr",
            // An issuer that is a sub-account, and THE LONGEST LABEL: an
            // account's longest spelling (24 characters), "+255", the
            // dot, a name of 18.
            "psi+1.gold",
            "psi+1.#7",
            "abcdefghijk.gold",
            "abcdefghijklmnopqrstuvwx+255.abcdefghijklmnopqr",
        ]) {
            expect(TOKEN_NAME_PATTERN.test(ok), ok).toBe(true);
        }
        for (const bad of [
            "",
            "0",
            "#0",
            "#cfe",
            "3 ",
            "alice.",
            ".gold",
            "alice.gold!",
            "not a name",
            "alice.#0",
            "alice.1gold",
            "a.b.c",
            // (19 characters.)
            "alice.abcdefghijklmnopqrs",
            // (An account's spelling has at most 24 characters; a sub-account is 1 to 255.)
            "abcdefghijklmnopqrstuvwxy.gold",
            "abcdefghijklmnopqrstuvwxy.#7",
            "psi+0.gold",
            "psi+256.gold",
            "psi+1000.gold",
            "psi+.gold",
            "psi+1+2.gold",
        ]) {
            expect(TOKEN_NAME_PATTERN.test(bad), bad).toBe(false);
        }
        // A NUMBER WRITTEN WITH AN ACCOUNT THAT IS NOT ITS ISSUER is the
        // plugin's to refuse; its sentence is shown as it is, however the
        // failure carries it, and no other failure is taken for it.
        const said = "bob.#3 is not a token: token 3 is alice.gold.";
        expect(notIssuersToken(new Error(said))).toBe(said);
        expect(notIssuersToken(new Error(`refused: ${said}`))).toBe(said);
        expect(notIssuersToken(new Error("psi+1.#12 is not a token: token 12 is psi."))).toBe("psi+1.#12 is not a token: token 12 is psi.");
        for (const other of [new Error("Query failed: 500"), new Error("There is no token 0"), new Error("That is not a token. Write what it is called, like psi or alice.gold, or its number."), null, undefined, "x"]) {
            expect(notIssuersToken(other)).toBeNull();
        }
        // THE LONGEST LABEL is 47 characters (24, "+255", the dot, 18): each part from its own rule.
        expect(MAX_TOKEN_LABEL_LENGTH).toBe(47);
        expect("abcdefghijklmnopqrstuvwx+255.abcdefghijklmnopqr").toHaveLength(MAX_TOKEN_LABEL_LENGTH);
    });

    it("an address names a token by what it is called in the query only: a path names it by its number", () => {
        // /token?token=<label>: the label, as written.
        expect(tokenCalled("", "alice.gold")).toBe("alice.gold");
        expect(tokenCalled("", " psi ")).toBe("psi");
        expect(tokenCalled("", "alice.#7")).toBe("alice.#7");
        // (A number there is found like a label, and goes on to its screen.)
        expect(tokenCalled("", "3")).toBe("3");
        // /token/<anything>: the path is a number's place. A label there
        // is not read (the site would answer "Not found" for a dotted one
        // opened as a document, so no address is made that way).
        expect(tokenCalled("alice.gold", "")).toBe("");
        expect(tokenCalled("psi", "")).toBe("");
        expect(tokenCalled("3", "alice.gold")).toBe("");
        // Nothing named, or no token's form.
        expect(tokenCalled("", "")).toBe("");
        expect(tokenCalled("", "not a name")).toBe("");
    });
});

describe("a new account's welcome payment: it waits until the token is accepted", () => {
    // gofractally/psibase#2404: the sign-up accepts nothing for the
    // account. Its 100 psi wait under genesis; its own balance is 0.
    const psi = {
        id: 1,
        precision: 4,
        name: "psi",
        label: "psi",
        issuer: "psi",
        unrecallable: true,
        unfreezable: true,
        approvesHolders: false,
        openToAll: true,
        issuerSeesAll: false,
        keepsHistory: false,
        uncancellable: true,
        proxies: 0,
        mayProxy: 0,
        cancelled: 0,
        issued: "1000000000.0000",
        retired: "0.0000",
        maxIssued: "1000000000.0000",
        icon: "",
    };
    const waits = (creditor: string, amount: string, tag: string) => ({
        tokenId: 1,
        creditor,
        debitor: "alice",
        amount,
        memo: "Welcome",
        tag,
        frozen: false,
    });
    const line = (accepted: boolean, amount = "0.0000") => ({
        tokenId: 1,
        amount,
        heldForMe: "0.0000",
        heldForOthers: "0.0000",
        state: "ask",
        frozen: false,
        accepted,
    });
    const wallet = (balances: unknown[], pending: unknown[]): Wallet =>
        ({
            user: "alice",
            block: 7,
            since: 5,
            moves: 0,
            tokens: [psi],
            balances,
            pending,
            heldForMe: [],
            moreBalances: false,
            morePending: false,
            moreHeld: false,
        }) as Wallet;

    it("says what waits, from whom, and what claims it", () => {
        noteTokens([psi]);
        const welcome = waits("genesis", "100.0000", "170");
        // No line of psi at all, or a line that says not accepted.
        for (const balances of [[], [line(false)]]) {
            const w = wallet(balances, [welcome]);
            expect(acceptedIn(w, 1)).toBe(false);
            expect(spendable(w)).toEqual([]);
            expect(waitingToClaim(w, "alice", 1)).toBe(
                "100.0000 waiting from @genesis: accept psi's terms to claim it",
            );
        }
        // From two senders: the total, and no one name.
        expect(
            waitingToClaim(
                wallet([], [welcome, waits("bob", "2.5000", "18369338455114121223")]),
                "alice",
                1,
            ),
        ).toBe("102.5000 waiting: accept psi's terms to claim it");
    });

    it("says nothing once the token is accepted, of what the user sent, or with nothing waiting", () => {
        noteTokens([psi]);
        const welcome = waits("genesis", "100.0000", "170");
        // Accepted: what waits is taken with a plain Accept.
        expect(
            waitingToClaim(wallet([line(true)], [welcome]), "alice", 1),
        ).toBeUndefined();
        expect(waitingToClaim(wallet([], []), "alice", 1)).toBeUndefined();
        // What alice sent that waits for somebody else is not hers to claim.
        const sent = { ...welcome, creditor: "alice", debitor: "bob" };
        expect(waitingToClaim(wallet([], [sent]), "alice", 1)).toBeUndefined();
    });
});

describe("an invoice from another app", () => {
    const ROOT = "psibase.localhost:8080";
    const read = (query: string) =>
        parseInvoice(new URLSearchParams(query), ROOT);

    it("says who is paid, which token, how much and what for", () => {
        const got = read("to=storeapp&token=3&amount=12.50&memo=order+17");
        expect(got).toEqual({
            invoice: {
                to: "storeapp",
                token: 3,
                amount: "12.50",
                memo: "order 17",
            },
        });
        // A token is named by its number: a name is not one.
        expect(read("to=storeapp&token=alice.gold&amount=1")).toEqual({
            problem: "It does not say which token.",
        });
    });

    it("is not an invoice without a payee, a token and an amount", () => {
        expect(read("token=3&amount=1")).toEqual({
            problem: "It does not say who is to be paid.",
        });
        expect(read("to=NOT+AN+ACCOUNT&token=3&amount=1")).toEqual({
            problem: "It does not say who is to be paid.",
        });
        expect(read("to=storeapp&amount=1")).toEqual({
            problem: "It does not say which token.",
        });
        expect(read("to=storeapp&token=3")).toEqual({
            problem: "It does not say how much.",
        });
        expect(read("to=storeapp&token=3&amount=0.00")).toEqual({
            problem: "It does not say how much.",
        });
        expect(read("to=storeapp&token=3&amount=-5")).toEqual({
            problem: "It does not say how much.",
        });
    });

    it("goes back only to the site of the account that is paid", () => {
        const back = (address: string) => {
            const got = read(
                `to=storeapp&token=3&amount=1&return=${encodeURIComponent(address)}`,
            );
            if (!("invoice" in got)) throw new Error("not an invoice");
            return got.invoice;
        };
        const ok = back(`https://storeapp.${ROOT}/thanks?order=17`);
        expect(ok.returnTo).toBe(`https://storeapp.${ROOT}/thanks?order=17`);
        expect(ok.refusedReturn).toBeUndefined();
        for (const elsewhere of [
            `https://otherapp.${ROOT}/thanks`, // another app of this network
            `https://storeapp.${ROOT}.evil.example/thanks`, // the name inside another site's
            `https://evil.example/?x=storeapp.${ROOT}`,
            `http://storeapp.${ROOT}/thanks`, // not https
            `https://${ROOT}/thanks`, // the network's own page
            "javascript:alert(1)",
            "/thanks",
            "not an address",
        ]) {
            const refused = back(elsewhere);
            expect(refused.returnTo, elsewhere).toBeUndefined();
            expect(refused.refusedReturn, elsewhere).toBe(elsewhere);
        }
    });

    it("says on the way back what the user did, and keeps what the app put in the address", () => {
        expect(
            invoiceReturn("https://storeapp.x/thanks?order=17", "paid"),
        ).toBe("https://storeapp.x/thanks?order=17&status=paid");
        expect(
            invoiceReturn("https://storeapp.x/thanks?status=paid", "declined"),
        ).toBe("https://storeapp.x/thanks?status=declined");
    });
});

describe("an app's request to take payments without asking", () => {
    const ROOT = "psibase.localhost:8080";
    const read = (query: string) =>
        parsePermissionRequest(new URLSearchParams(query), ROOT);
    const ALL = "app=storeapp&token=3&each=5.00&total=50&days=30";

    it("says which app, which token, both limits and over how many days", () => {
        expect(read(`${ALL}&user=alice`)).toEqual({
            request: {
                app: "storeapp",
                token: 3,
                each: "5.00",
                total: "50",
                days: 30,
                user: "alice",
            },
        });
        // A token is named by its number: a name is not one.
        expect(read("app=storeapp&token=alice.gold&each=1&total=2&days=1")).toEqual({
            problem: "It does not say which token.",
        });
    });

    it("is not a request unless it says everything", () => {
        const without = (name: string) =>
            read(
                ALL.split("&")
                    .filter((part) => !part.startsWith(`${name}=`))
                    .join("&"),
            );
        expect(without("app")).toEqual({
            problem: "It does not say which app asks.",
        });
        expect(read(ALL.replace("storeapp", "Store+App"))).toEqual({
            problem: "It does not say which app asks.",
        });
        expect(without("token")).toEqual({
            problem: "It does not say which token.",
        });
        expect(without("each")).toEqual({
            problem: "It does not say how much one payment may be.",
        });
        expect(without("total")).toEqual({
            problem: "It does not say how much may be taken in all.",
        });
        for (const total of ["0", "0.00", "-5", "lots", "1e9"])
            expect(
                read(ALL.replace("total=50", `total=${total}`)),
                total,
            ).toEqual({
                problem: "It does not say how much may be taken in all.",
            });
        for (const days of ["", "0", "367", "1000", "30.5", "-1", "many"])
            expect(read(ALL.replace("days=30", `days=${days}`)), days).toEqual({
                problem: "It does not say over how many days, from 1 to 366.",
            });
        expect(read(ALL.replace("days=30", "days=366"))).toHaveProperty(
            "request.days",
            366,
        );
        expect(read(`${ALL}&user=NOT+ONE`)).toEqual({
            problem: "It does not say whose account it asks about.",
        });
    });

    it("goes back only to the site of the app that asks", () => {
        const back = (address: string) => {
            const got = read(`${ALL}&return=${encodeURIComponent(address)}`);
            if (!("request" in got)) throw new Error("not a request");
            return got.request;
        };
        expect(back(`https://storeapp.${ROOT}/account`).returnTo).toBe(
            `https://storeapp.${ROOT}/account`,
        );
        for (const elsewhere of [
            `https://otherapp.${ROOT}/account`,
            `https://storeapp.${ROOT}.evil.example/`,
            `http://storeapp.${ROOT}/account`,
            "javascript:alert(1)",
        ]) {
            expect(back(elsewhere).returnTo, elsewhere).toBeUndefined();
            expect(back(elsewhere).refusedReturn, elsewhere).toBe(elsewhere);
        }
        expect(
            invoiceReturn(
                `https://storeapp.${ROOT}/account?tab=pay`,
                "allowed",
            ),
        ).toBe(`https://storeapp.${ROOT}/account?tab=pay&status=allowed`);
    });

    it("writes a stretch of days as a person does", () => {
        expect(daysText(1)).toBe("1 day");
        expect(daysText(30)).toBe("30 days");
    });
});

describe("a deposit with a custodian, or a withdrawal from one", () => {
    const ROOT = "psibase.localhost:8080";
    const read = (query: string) =>
        parseCustody(new URLSearchParams(query), ROOT);

    it("says who holds it, in which of its holdings, and which token; the amount is a suggestion", () => {
        expect(read("custodian=exchange&kind=16&token=3&amount=12.50")).toEqual(
            {
                request: {
                    custodian: "exchange",
                    kind: 16,
                    token: 3,
                    amount: "12.50",
                },
            },
        );
        // Without an amount the user types one.
        const bare = read("custodian=exchange&kind=255&token=3");
        expect("request" in bare && bare.request).toEqual({
            custodian: "exchange",
            kind: 255,
            token: 3,
            amount: undefined,
        });
        // A token is named by its number: a name is not one.
        expect(read("custodian=exchange&kind=255&token=alice.gold")).toEqual({
            problem: "It does not say which token.",
        });
        // An amount that is not one is dropped, not shown.
        const odd = read("custodian=exchange&kind=16&token=3&amount=1e9");
        expect("request" in odd && odd.request.amount).toBeUndefined();
    });

    it("reads nothing else from the address: no memo, no tag, nobody else to hold it for", () => {
        const got = read(
            "custodian=exchange&kind=16&token=3&memo=hello&tag=161&beneficiary=mallory&to=mallory",
        );
        expect(got).toEqual({
            request: {
                custodian: "exchange",
                kind: 16,
                token: 3,
                amount: undefined,
            },
        });
    });

    it("is not one without a custodian, one of its holdings and a token", () => {
        expect(read("kind=16&token=3")).toEqual({
            problem: "It does not say who holds it.",
        });
        expect(read("custodian=NOT+AN+ACCOUNT&kind=16&token=3")).toEqual({
            problem: "It does not say who holds it.",
        });
        for (const kind of ["", "x", "016", "256", "1000", "-1", "16.0"]) {
            expect(
                read(`custodian=exchange&kind=${kind}&token=3`),
                kind,
            ).toEqual({ problem: "It does not say in which of its holdings." });
        }
        expect(read("custodian=exchange&kind=16")).toEqual({
            problem: "It does not say which token.",
        });
    });

    it("refuses the network's own holdings: a transfer that waits, fuel, anything below a custodian's types", () => {
        for (const kind of [0, 1, 2, 15]) {
            const got = read(`custodian=exchange&kind=${kind}&token=3`);
            expect("problem" in got && got.problem, String(kind)).toMatch(
                /not a custodian's/,
            );
        }
    });

    it("goes back only to the site of the custodian", () => {
        const back = (address: string) => {
            const got = read(
                `custodian=exchange&kind=16&token=3&return=${encodeURIComponent(address)}`,
            );
            if (!("request" in got)) throw new Error("not read");
            return got.request;
        };
        const ok = back(`https://exchange.${ROOT}/market/7`);
        expect(ok.returnTo).toBe(`https://exchange.${ROOT}/market/7`);
        for (const elsewhere of [
            `https://otherapp.${ROOT}/market/7`,
            `https://exchange.${ROOT}.evil.example/`,
            `http://exchange.${ROOT}/`,
            "javascript:alert(1)",
            "/market/7",
        ]) {
            const refused = back(elsewhere);
            expect(refused.returnTo, elsewhere).toBeUndefined();
            expect(refused.refusedReturn, elsewhere).toBe(elsewhere);
        }
        expect(
            invoiceReturn(`https://exchange.${ROOT}/market/7`, "deposited"),
        ).toBe(`https://exchange.${ROOT}/market/7?status=deposited`);
    });

    it("is linked to from the wallet's own list by the same address it reads", () => {
        const link = custodyLink("withdraw", {
            custodian: "exchange",
            kind: 16,
            tokenId: 3,
        });
        expect(link).toBe("/withdraw?custodian=exchange&kind=16&token=3");
        expect(read(link.slice(link.indexOf("?") + 1))).toEqual({
            request: {
                custodian: "exchange",
                kind: 16,
                token: 3,
                amount: undefined,
            },
        });
    });
});

// Fuel is the account's credit with the billing service and what waits in
// its fuel escrow (gofractally/psibase#2408). The live wallet knows the
// escrow; the billing service says the credit. WHICH ACCOUNT THAT IS is
// given (the chain names it): here `fuel`, as on a chain whose billing
// service is not the base's own; and `vserver` once, where the chain
// names that.
describe("the fuel the billing service holds", () => {
    const base: Wallet = {
        user: "alice",
        block: 7,
        tokens: [],
        balances: [],
        pending: [],
        heldForMe: [],
        moreBalances: false,
        morePending: false,
        moreHeld: false,
    };
    const BILLS = "fuel";
    const escrow = (amount: string, tokenId = 1, custodian = BILLS) => ({
        custodian,
        account: "alice",
        tokenId,
        amount,
        kind: 31,
        tag: "0",
        withdrawable: false,
        wholeOnly: false,
        frozen: false,
    });
    const said = (credit: string, waiting: string) => ({
        token: 1,
        total: "0.0000",
        credit,
        waiting,
        billingEvents: 0,
    });

    it("is the credit and what waits, each said", () => {
        const wallet = { ...base, heldForMe: [escrow("2.5000")] };
        const [fuel] = withFuelCredit(wallet, said("10.0001", "2.5000"), BILLS).heldForMe;
        expect(fuel).toMatchObject({
            amount: "12.5001",
            credit: "10.0001",
            waiting: "2.5000",
            kind: 31,
        });
    });

    it("takes what waits from the live wallet, which is current", () => {
        // The billing service said 2.5 waited; since then 4 more arrived.
        const wallet = { ...base, heldForMe: [escrow("6.5000")] };
        const [fuel] = withFuelCredit(wallet, said("10.0000", "2.5000"), BILLS).heldForMe;
        expect(fuel).toMatchObject({ amount: "16.5000", waiting: "6.5000" });
    });

    it("is there when the escrow is empty or was never opened", () => {
        const emptied = { ...base, heldForMe: [escrow("0.0000")] };
        expect(withFuelCredit(emptied, said("10.0000", "0.0000"), BILLS).heldForMe).toMatchObject([
            { amount: "10.0000", credit: "10.0000", waiting: "0.0000" },
        ]);
        expect(withFuelCredit(base, said("3.0000", "0.0000"), BILLS).heldForMe).toMatchObject([
            { custodian: "fuel", account: "alice", tokenId: 1, amount: "3.0000", withdrawable: false },
        ]);
    });

    it("leaves everything else, and a wallet nothing was said about, as it is", () => {
        const other = { ...escrow("9.0000", 2) };
        const exchange = { ...escrow("1.0000"), custodian: "exchange", kind: 16 };
        const wallet = { ...base, heldForMe: [other, exchange, escrow("2.0000")] };
        const merged = withFuelCredit(wallet, said("1.0000", "2.0000"), BILLS).heldForMe;
        expect(merged[0]).toEqual(other);
        expect(merged[1]).toEqual(exchange);
        expect(merged[2].amount).toBe("3.0000");
        expect(withFuelCredit(wallet, undefined, BILLS)).toBe(wallet);
        expect(withFuelCredit(wallet, null, BILLS)).toBe(wallet);
    });

    // The fault this catches: an account written into the page. The fuel
    // is what THE ACCOUNT THE CHAIN NAMES holds; the same escrow under
    // another account (the base's own billing service, where the chain
    // names `fuel`) is an escrow as any other, and the other way round.
    it("is the escrow of the account that bills, whichever that is, and of no other", () => {
        const theirs = escrow("2.0000", 1, "vserver");
        const wallet = { ...base, heldForMe: [theirs, escrow("5.0000")] };
        const named = withFuelCredit(wallet, said("1.0000", "5.0000"), BILLS).heldForMe;
        expect(named[0]).toEqual(theirs);
        expect(named[1]).toMatchObject({ custodian: "fuel", amount: "6.0000" });
        const base_s = withFuelCredit(wallet, said("1.0000", "2.0000"), "vserver").heldForMe;
        expect(base_s[0]).toMatchObject({ custodian: "vserver", amount: "3.0000" });
        expect(base_s[1]).toEqual(wallet.heldForMe[1]);
        expect(isFuel(theirs, BILLS)).toBe(false);
        expect(isFuel(theirs, "vserver")).toBe(true);
        // (The kind alone is not fuel either.)
        expect(isFuel({ custodian: "fuel", kind: 16 }, BILLS)).toBe(false);
    });

    it("is nothing where nobody bills: the wallet is given as it is", () => {
        const wallet = { ...base, heldForMe: [escrow("2.0000")] };
        for (const nobody of [undefined, null, ""]) {
            expect(withFuelCredit(wallet, said("1.0000", "2.0000"), nobody)).toBe(wallet);
            expect(isFuel(wallet.heldForMe[0], nobody)).toBe(false);
        }
    });
});

describe("how much a token is used, in plain words", () => {
    it("says the holders, the transfers and their amount, and what went into or out of an app's keeping apart", async () => {
        const { useLines, zTokenStats } = await import("./stats");
        const stats = zTokenStats.parse({
            transfers: "1204",
            volume: "34028236692093846346337460743176821.1455",
            custody_moves: "1",
            custody_volume: "0.0400",
            holders: 5,
            issued: "1000.0000",
            retired: "0.0000",
            day: 20002,
        });
        expect(useLines(stats).map((line) => [line.label, line.value])).toEqual([
            ["Accounts holding it", "5"],
            ["Transfers between accounts", "1,204"],
            ["Amount transferred", "34,028,236,692,093,846,346,337,460,743,176,821.1455"],
            ["Moved into or out of an app\u2019s keeping", "1 time, 0.0400"],
        ]);
        expect(useLines({ ...stats, custody_moves: "3", custody_volume: "12.5000" })[3].value).toBe("3 times, 12.5000");
        // An answer that lacks a figure is refused, not shown with a gap.
        expect(zTokenStats.safeParse({ transfers: "1" }).success).toBe(false);
    });
});

describe("how a deposit's or a withdrawal's page was opened", () => {
    // THE FAULT: a page an address filled (which holding, how much) looked the same as one the wallet's own press led to.
    it("is by a link unless the wallet's own press said so in the router's state", () => {
        expect(openedByLink(FROM_WALLET)).toBe(false);
        for (const state of [null, undefined, {}, { fromWallet: false }, { fromWallet: "true" }, "fromWallet", []]) expect(openedByLink(state), JSON.stringify(state)).toBe(true);
    });
});
