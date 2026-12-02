// @vitest-environment node
// THE CHECK before a client plugin's transaction is signed (consent.ts):
// what it signs, and every refusal.
import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { type AutoFill, type AutoFillRead, type Claims, type ConsentStores, FUEL_MEMO, checkHostTransaction, checkSubmit, denied, readAutoFill, sameActions, unitsOf, wholeUnits } from "./consent";
import { fromHex } from "./host";
import fixture from "./transaction.fixture.json";
import { NO_ARGUMENTS, type Transfer, accountNumber, actionsOf, packTransaction, packTransfer } from "./transaction";
import { memoryVouches } from "./vouches";

const n = (name: string) => accountNumber(name)!;
const CHAIN = "c0ffee";
type Act = { sender?: string; service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act", data: Uint8Array = Uint8Array.of(1, 2, 3)): Act => ({ service, method, data });

const refill = (change: Partial<Transfer> = {}, user = "alice"): Transfer => ({
    token: 1,
    from: { trustee: n(user), beneficiary: n(user), kind: 0, tag: "" },
    to: { trustee: n("vserver"), beneficiary: n(user), kind: 2, tag: "" },
    amount: 801n,
    memo: "Refilling resource buffer",
    data: new Uint8Array(0),
    requireAck: false,
    ...change,
});
/** The fuel prefix as the resource app's and the wallet's plugins add it. */
const fuel = (change: Partial<Transfer> = {}): Act[] => [act("tokens2", "transfer", packTransfer(refill(change))), act("vserver", "refresh_res", NO_ARGUMENTS)];

const AUTO: AutoFill = { token: 1, capacity: 1000n, thresholdPercent: 20 };
/** The stores of a browser where alice is entered at every app named, with these vouches. */
const world = async (options: { entered?: Record<string, string | undefined>; vouches?: [string, string, string][]; autoFill?: AutoFillRead | "throws" } = {}) => {
    const vouches = memoryVouches();
    for (const [user, service, app] of options.vouches ?? []) await vouches.put(CHAIN, user, service, app);
    const asked: string[] = [];
    const stores: ConsentStores = {
        enteredAs: async (app) => (asked.push(`entered ${app}`), options.entered ? options.entered[app] : "alice"),
        vouched: (chain, user, service, app) => (asked.push(`vouched ${service} ${app}`), vouches.has(chain, user, service, app)),
        autoFill: async () => {
            asked.push("autoFill");
            if (options.autoFill === "throws") throw new Error("the node did not answer");
            return (options.autoFill as AutoFillRead | undefined) ?? { ok: true, setting: AUTO };
        },
    };
    return { stores, asked, vouches };
};
const claims = (_actions: Act[], change: Partial<Claims> = {}): Claims => ({
    chain: CHAIN,
    user: "alice",
    page: "shop",
    opener: "shop",
    under: undefined,
    fuel: 0,
    confirm: false,
    ...change,
});
const packed = (actions: Act[], user = "alice") => packTransaction(actions.map((a) => ({ sender: user, ...a })));
const check = async (actions: Act[], change: Partial<Claims> = {}, options: Parameters<typeof world>[0] = {}) => {
    const { stores } = await world(options);
    const result = await checkHostTransaction(packed(actions), claims(actions, change), stores);
    return result.ok ? result.checked.branch : result.why;
};

describe("OWN: a page's own app's actions, unasked", () => {
    it("are signed", async () => {
        expect(await check([act("shop"), act("shop", "other")])).toBe("own");
    });
    it("answers exactly the actions that may be signed, read from the bytes", async () => {
        const { stores } = await world();
        const actions = [act("shop", "buy"), act("shop", "ship")];
        const result = await checkHostTransaction(packed(actions), claims(actions), stores);
        expect(result.ok && result.checked.actions).toEqual(actionsOf(packed(actions)));
    });
    it("refused: an action of another service, also last, also the wallet's or the resource app's", async () => {
        expect(await check([act("tokens2")])).toMatch(/another service is not signed for a page of shop unasked/);
        expect(await check([act("shop"), act("shop"), act("tokens2")])).toMatch(/another service/);
        expect(await check([act("shop"), act("vserver", "refresh_res", NO_ARGUMENTS)])).toMatch(/another service/);
    });
    it("refused: the key store has the page's app entered as another account, or as nobody", async () => {
        expect(await check([act("shop")], {}, { entered: { shop: "bob" } })).toMatch(/^not-signed-in: shop is not entered as alice/);
        expect(await check([act("shop")], {}, { entered: {} })).toMatch(/^not-signed-in/);
    });
    it("refused: an action whose sender is not the user (from the bytes), nobody signed in, a page that is no app", async () => {
        const mixed = packTransaction([{ sender: "alice", ...act("shop") }, { sender: "bob", ...act("shop") }]);
        const { stores } = await world();
        const r = await checkHostTransaction(mixed, claims([act("shop"), act("shop")]), stores);
        expect(!r.ok && r.why).toMatch(/sent by another account is not signed as alice/);
        expect(await check([act("shop")], { user: "" })).toMatch(/nobody is signed in/);
        for (const page of ["", "Shop", "shop/view", "x-admin", "a".repeat(11)]) expect(await check([act("shop")], { page })).toMatch(/not an app's/);
    });
    it("refused: bytes that are not a transaction, and one with no action", async () => {
        const { stores } = await world();
        for (const bytes of [new Uint8Array(0), Uint8Array.of(1, 2, 3), fromHex(fixture.signed), fromHex(fixture.transfer)]) {
            const r = await checkHostTransaction(bytes, claims([]), stores);
            expect(!r.ok && r.why).toMatch(/cannot be read/);
        }
        expect(await check([])).toMatch(/no action/);
    });
    it("an account-control service's own page sends its own actions (the denylist is not about OWN)", async () => {
        expect(await check([act("auth-sig", "setKey")], { page: "auth-sig" })).toBe("own");
        expect(await check([act("accounts", "setAuthServ")], { page: "accounts" })).toBe("own");
    });
});

describe("STANDING: under a permission the host saw the user give", () => {
    const VOUCHED: [string, string, string][] = [["alice", "tokens2", "shop"]];
    const pay = [act("tokens2", "transfer")];
    it("is signed when the host's record vouch[user][s][p] exists and s is entered as the user", async () => {
        expect(await check(pay, { under: "tokens2", opener: "tokens2" }, { vouches: VOUCHED })).toBe("standing");
    });
    it("refused: no record (never given, given to another app, by another service, for another user, on another network)", async () => {
        const rx = /tokens2 holds no standing permission the host saw alice give shop/;
        expect(await check(pay, { under: "tokens2" })).toMatch(rx);
        expect(await check(pay, { under: "tokens2" }, { vouches: [["alice", "tokens2", "market"]] })).toMatch(rx);
        expect(await check(pay, { under: "tokens2" }, { vouches: [["alice", "symbol", "shop"]] })).toMatch(rx);
        expect(await check(pay, { under: "tokens2" }, { vouches: [["bob", "tokens2", "shop"]] })).toMatch(rx);
        expect(await check(pay, { under: "tokens2", chain: "another" }, { vouches: VOUCHED })).toMatch(rx);
    });
    it("refused after the record is removed (revocation)", async () => {
        const { stores, vouches } = await world({ vouches: VOUCHED });
        const run = async () => {
            const r = await checkHostTransaction(packed(pay), claims(pay, { under: "tokens2" }), stores);
            return r.ok ? r.checked.branch : r.why;
        };
        expect(await run()).toBe("standing");
        await vouches.remove(CHAIN, "alice", "tokens2", "shop");
        expect(await run()).toMatch(/holds no standing permission/);
        // Removed again, given again: as it says.
        await vouches.remove(CHAIN, "alice", "tokens2", "shop");
        await vouches.put(CHAIN, "alice", "tokens2", "shop");
        await vouches.put(CHAIN, "alice", "tokens2", "shop");
        expect(await run()).toBe("standing");
    });
    it("refused: an action that is not the vouching service's, the page's own included", async () => {
        const rx = /another service is not signed under a standing permission of tokens2/;
        expect(await check([act("tokens2"), act("shop")], { under: "tokens2" }, { vouches: VOUCHED })).toMatch(rx);
        expect(await check([act("symbol")], { under: "tokens2" }, { vouches: VOUCHED })).toMatch(rx);
    });
    it("refused: the service that keeps the permission is entered as another account, or as nobody (a kept grant needs its app's session)", async () => {
        const rx = /^not-signed-in: tokens2, which keeps the permission, is not entered as alice/;
        expect(await check(pay, { under: "tokens2" }, { vouches: VOUCHED, entered: { shop: "alice", tokens2: "bob" } })).toMatch(rx);
        expect(await check(pay, { under: "tokens2" }, { vouches: VOUCHED, entered: { shop: "alice" } })).toMatch(rx);
    });
    it("refused: under the page's own app, and under what is not an app", async () => {
        expect(await check([act("shop")], { under: "shop" }, { vouches: [["alice", "shop", "shop"]] })).toMatch(/another app's/);
        for (const under of ["", "Tokens2", "tokens2/view", "x-admin"]) expect(await check(pay, { under })).toMatch(/what vouches is not an app/);
    });
    it("DENYLIST: never for an account-control service, though the record exists", async () => {
        for (const service of ["auth-sig", "auth-any", "auth-delg", "auth-dyn", "auth-none", "auth-rcovr", "auth-new", "accounts", "setcode", "staged-tx", "packages", "transact"]) {
            expect(denied(service)).toBe(true);
            expect(await check([act(service, "setKey")], { under: service }, { vouches: [["alice", service, "shop"]] })).toMatch(
                new RegExp(`an action of ${service} is never signed under a standing permission`),
            );
        }
        for (const service of ["tokens2", "symbol", "authority", "vserver", "profiles"]) expect(denied(service)).toBe(false);
    });
});

describe("CONFIRMED and the exclusive branches", () => {
    it("refused for now: what needs the user's confirmation, whatever else holds", async () => {
        expect(await check([act("shop")], { confirm: true })).toMatch(/^declined: this needs your confirmation/);
        expect(await check([act("tokens2")], { confirm: true })).toMatch(/^declined/);
    });
    it("refused, not resolved: `under` with confirm true, though the record exists", async () => {
        expect(await check([act("tokens2")], { confirm: true, under: "tokens2" }, { vouches: [["alice", "tokens2", "shop"]] })).toMatch(
            /under a standing permission or to be confirmed, not both/,
        );
    });
    it("refused: whether the user is asked is not said", async () => {
        expect(await check([act("shop")], { confirm: undefined as unknown as boolean })).toMatch(/not said/);
    });
});

describe("FUEL: the one case where another service's action is signed unasked", () => {
    it("is signed as a prefix of an own transaction, and of one under a standing permission", async () => {
        expect(await check([...fuel(), act("shop")], { fuel: 2 })).toBe("own");
        expect(await check([...fuel(), act("tokens2", "transfer")], { fuel: 2, under: "tokens2" }, { vouches: [["alice", "tokens2", "shop"]] })).toBe("standing");
        // A page of the wallet itself: its own actions after its own refill.
        expect(await check([...fuel(), act("tokens2", "transfer")], { fuel: 2, page: "tokens2" })).toBe("own");
        // Up to the whole capacity.
        expect(await check([...fuel({ amount: 1000n }), act("shop")], { fuel: 2 })).toBe("own");
    });
    it("the setting is read only when there is a prefix", async () => {
        const { stores, asked } = await world();
        await checkHostTransaction(packed([act("shop")]), claims([act("shop")]), stores);
        expect(asked).not.toContain("autoFill");
    });
    it("THE SHAPE IS THE ONLY PROTECTION: the claims carry no copy of the prefix to compare it with", async () => {
        // (A copy handed over with the request it is compared with would compare the prefix with itself.)
        expect(Object.keys(claims([])).sort()).toEqual(["chain", "confirm", "fuel", "opener", "page", "under", "user"]);
        // The two actions unmarked are another service's, unasked; marked, they are what the shape says or nothing.
        expect(await check([...fuel(), act("shop")], { fuel: 0 })).toMatch(/another service/);
    });
    it("the memo is EXACTLY the refill plugin's text: no text a page could choose, not even none", async () => {
        expect(FUEL_MEMO).toBe("Refilling resource buffer");
        for (const memo of ["", "Refilling resource buffeR", "Refilling resource buffer ", "pay bob", "x".repeat(80)])
            expect(await check([...fuel({ memo }), act("shop")], { fuel: 2 }), memo).toMatch(/memo is not a refill's/);
    });
    it("refused: the mark is not a prefix of this transaction (all of it, more than it, negative, not a number)", async () => {
        const rx = /not a prefix of this transaction/;
        expect(await check(fuel(), { fuel: 2 })).toMatch(rx);
        for (const count of [3, 9, -1, 1.5, NaN]) expect(await check([...fuel(), act("shop")], { fuel: count })).toMatch(rx);
    });
    it("refused: not the pinned shape", async () => {
        const shaped = (prefix: Act[], rest: Act[] = [act("shop")], options: Parameters<typeof world>[0] = {}) =>
            check([...prefix, ...rest], { fuel: prefix.length }, options);
        // The pairs and their order.
        expect(await shaped([fuel()[0]])).toMatch(/exactly 2 actions/);
        expect(await shaped([...fuel(), fuel()[1]])).toMatch(/exactly 2 actions/);
        expect(await shaped([fuel()[1], fuel()[0]])).toMatch(/fuel action 1 is not tokens2.transfer/);
        expect(await shaped([act("tokens2", "burn", fuel()[0].data), fuel()[1]])).toMatch(/fuel action 1 is not tokens2.transfer/);
        expect(await shaped([act("symbol", "transfer", fuel()[0].data), fuel()[1]])).toMatch(/fuel action 1 is not tokens2.transfer/);
        expect(await shaped([fuel()[0], act("vserver", "conf_buffer", NO_ARGUMENTS)])).toMatch(/fuel action 2 is not vserver.refresh_res/);
        expect(await shaped([fuel()[0], act("tokens2", "refresh_res", NO_ARGUMENTS)])).toMatch(/fuel action 2 is not vserver.refresh_res/);
        // The transfer: from the user's own balance, to the user's OWN fuel escrow.
        expect(await shaped(fuel({ to: { ...refill().to, beneficiary: n("bob") } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ to: { ...refill().to, trustee: n("bob") } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ to: { ...refill().to, kind: 0 } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ to: { ...refill().to, kind: 16 } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ to: { ...refill().to, tag: "00112233445566778899aabbccddeeff" } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ from: { ...refill().from, beneficiary: n("bob") } }))).toMatch(/not from the user's own balance/);
        expect(await shaped(fuel({ from: { ...refill().from, kind: 2 } }))).toMatch(/not from the user's own balance/);
        // Bounded by the user's own auto-fill setting.
        expect(await shaped(fuel({ amount: 1001n }))).toMatch(/more than the user's auto-fill setting allows/);
        expect(await shaped(fuel({ amount: 2n ** 64n - 1n }))).toMatch(/more than the user's auto-fill setting allows/);
        expect(await shaped(fuel({ amount: 0n }))).toMatch(/more than the user's auto-fill setting allows/);
        expect(await shaped(fuel(), undefined, { autoFill: { ok: true, setting: { ...AUTO, thresholdPercent: 0 } } })).toMatch(/has not turned auto-fill on/);
        // Why there is no setting is said as it is: a network that could not be asked is not auto-fill turned off.
        const unasked = await shaped(fuel(), undefined, { autoFill: { ok: false, why: "the network could not be asked for the user's auto-fill setting" } });
        expect(unasked).toMatch(/^fuel: the network could not be asked/);
        expect(unasked).not.toMatch(/turned auto-fill on/);
        expect(await shaped(fuel(), undefined, { autoFill: "throws" })).toMatch(/unexpected/);
        expect(await shaped(fuel({ token: 2 }))).toMatch(/not of the billing token/);
        // Nothing a refill does not carry.
        expect(await shaped(fuel({ data: Uint8Array.of(1) }))).toMatch(/carries what a refill does not/);
        expect(await shaped(fuel({ requireAck: true }))).toMatch(/carries what a refill does not/);
        expect(await shaped([act("tokens2", "transfer", Uint8Array.of(1, 2, 3)), fuel()[1]])).toMatch(/arguments are not a transfer's/);
        expect(await shaped([fuel()[0], act("vserver", "refresh_res", new Uint8Array(0))])).toMatch(/refresh_res has no arguments/);
        expect(await shaped([fuel()[0], act("vserver", "refresh_res", Uint8Array.of(0, 0))])).toMatch(/refresh_res has no arguments/);
        // Nothing else of the resource app later in the list.
        expect(await check([...fuel(), act("vserver", "conf_buffer")], { fuel: 2, page: "vserver" })).toMatch(/an action of vserver follows the fuel prefix/);
    });
    it("refused: a fuel prefix does not excuse what follows it", async () => {
        expect(await check([...fuel(), act("tokens2", "transfer")], { fuel: 2 })).toMatch(/another service is not signed for a page of shop unasked/);
        expect(await check([...fuel(), act("shop")], { fuel: 2, confirm: true })).toMatch(/^declined/);
        expect(await check([...fuel(), act("tokens2")], { fuel: 2, under: "tokens2" })).toMatch(/holds no standing permission/);
    });
});

describe("nothing is added after the check", () => {
    it("the transaction about to be sent has EXACTLY the checked actions, or it is not the one", async () => {
        const actions = [...fuel(), act("shop", "buy"), act("shop", "ship")];
        const { stores } = await world();
        const result = await checkHostTransaction(packed(actions), claims(actions, { fuel: 2 }), stores);
        if (!result.ok) throw new Error(result.why);
        const tapos = { expiration: 1_800_000_000n, refBlockSuffix: 7, flags: 0, refBlockIndex: 3 };
        const signedAs = (list: Act[], user = "alice") => packTransaction(list.map((a) => ({ sender: user, ...a })), tapos);
        // The same actions with the signer's tapos: the one that was checked.
        expect(sameActions(signedAs(actions), result.checked)).toBe(true);
        // One appended (a refill the legacy path would add), one prepended, one missing, two swapped.
        expect(sameActions(signedAs([...actions, ...fuel()]), result.checked)).toBe(false);
        expect(sameActions(signedAs([...actions, act("shop", "tip")]), result.checked)).toBe(false);
        expect(sameActions(signedAs([act("shop", "tip"), ...actions]), result.checked)).toBe(false);
        expect(sameActions(signedAs(actions.slice(0, 3)), result.checked)).toBe(false);
        expect(sameActions(signedAs([actions[0], actions[1], actions[3], actions[2]]), result.checked)).toBe(false);
        // One byte of one action's arguments, its method, its service, its sender.
        expect(sameActions(signedAs([...actions.slice(0, 3), act("shop", "ship", Uint8Array.of(1, 2, 4))]), result.checked)).toBe(false);
        expect(sameActions(signedAs([...actions.slice(0, 3), act("shop", "shop")]), result.checked)).toBe(false);
        expect(sameActions(signedAs([...actions.slice(0, 3), act("market", "ship")]), result.checked)).toBe(false);
        expect(sameActions(signedAs(actions, "bob"), result.checked)).toBe(false);
        // Bytes that are not a transaction.
        expect(sameActions(Uint8Array.of(1, 2, 3), result.checked)).toBe(false);
    });
});

describe("the check as each place that hands a transaction on makes it (`checkSubmit`)", () => {
    it("packs what the host was given, with the user as every sender, and rejects with a failure's text", async () => {
        const { stores } = await world();
        const tx = { actions: [act("shop")], confirm: false, under: undefined, fuel: 0, opener: "shop" };
        const checked = await checkSubmit(tx, "shop", "alice", CHAIN, stores);
        expect(checked.branch).toBe("own");
        expect(checked.actions.every((a) => a.sender === n("alice"))).toBe(true);
        await expect(checkSubmit({ ...tx, actions: [act("tokens2")] }, "shop", "alice", CHAIN, stores)).rejects.toThrow(/^host: an action of another service/);
        await expect(checkSubmit({ ...tx, confirm: true }, "shop", "alice", CHAIN, stores)).rejects.toThrow(/^declined: /);
        await expect(checkSubmit({ ...tx, actions: [act("Not An App")] }, "shop", "alice", CHAIN, stores)).rejects.toThrow(/^host: the transaction cannot be packed/);
        // The fuel prefix is what leads the list the broker handed out.
        const fuelled = { ...tx, actions: [...fuel(), act("shop")], fuel: 2 };
        expect((await checkSubmit(fuelled, "shop", "alice", CHAIN, stores)).actions).toHaveLength(3);
    });
});

describe("the auto-fill setting is read as an INTEGER of the smallest unit (`readAutoFill`)", () => {
    const UNITS = /bufferCapacityUnits autoFillThresholdPercent/;
    /** A node: `units` is its answer to the one query; `before` to the query a node without the field is asked; `token` the wallet's. */
    const node = (answers: { units?: unknown; before?: unknown; token?: unknown }) => {
        const asked: string[] = [];
        const ask = async (service: string, query: string) => {
            asked.push(`${service} ${query}`);
            const answer = service === "tokens2" ? (answers.token ?? { data: { token: { id: 1, precision: 4 } } }) : UNITS.test(query) ? answers.units : answers.before;
            if (answer === "throws") throw new Error("no answer");
            return answer === undefined || answer === "none" ? undefined : JSON.stringify(answer);
        };
        return { ask, asked };
    };
    const row = (fields: Record<string, unknown>, config: unknown = { enabled: true, token: 1 }) => ({
        data: { getBillingConfig: config, userResources: { autoFillThresholdPercent: 20, ...fields } },
    });
    /** What a node whose resource service has no such field answers the one query. */
    const NO_FIELD = { data: null, errors: [{ message: 'Unknown field "bufferCapacityUnits" on type "UserResources".' }] };

    it("ONE query: the capacity is the service's own whole number of units, a string of digits", async () => {
        const { ask, asked } = node({ units: row({ bufferCapacityUnits: "1220000" }) });
        expect(await readAutoFill("alice", ask)).toEqual({ ok: true, setting: { token: 1, capacity: 1220000n, thresholdPercent: 20 } });
        expect(asked).toEqual(['vserver query { getBillingConfig { enabled token } userResources(account: "alice") { bufferCapacityUnits autoFillThresholdPercent } }']);
        expect(wholeUnits("0")).toBe(0n);
        expect(wholeUnits("18446744073709551615")).toBe(2n ** 64n - 1n);
    });
    it("refuses a capacity that is not all digits: never a decimal's text, a number, or more than an amount holds", async () => {
        for (const written of ["122.0000", "1e6", "-1", "+1", " 1", "1 ", "01", "", "0x10", "1_000", 1220000, null, undefined, { value: "1" }, "18446744073709551616", "9".repeat(21)]) {
            expect(wholeUnits(written), String(written)).toBeUndefined();
            const read = await readAutoFill("alice", node({ units: row({ bufferCapacityUnits: written }) }).ask);
            expect(!read.ok && read.why, String(written)).toMatch(/not a whole number of the billing token's smallest unit/);
        }
    });
    it("a node WITHOUT the field: the decimal text is scaled by the token's precision, read explicitly, and exactly", async () => {
        const { ask, asked } = node({ units: NO_FIELD, before: row({ bufferCapacity: "122.0000" }) });
        expect(await readAutoFill("alice", ask)).toEqual({ ok: true, setting: { token: 1, capacity: 1220000n, thresholdPercent: 20 } });
        expect(asked).toHaveLength(3);
        expect(asked[1]).toMatch(/^vserver query \{ getBillingConfig \{ enabled token \} userResources\(account: "alice"\) \{ bufferCapacity autoFillThresholdPercent/);
        expect(asked[2]).toBe("tokens2 query { token(tokenId: 1) { id precision } }");
        // Text that does not have the token's precision is refused there, and says so.
        for (const text of ["122.000", "122", 1220000, null]) {
            const read = await readAutoFill("alice", node({ units: NO_FIELD, before: row({ bufferCapacity: text }) }).ask);
            expect(!read.ok && read.why, String(text)).toMatch(/not written with the billing token's precision/);
        }
        // The wallet does not answer, answers another token, or knows none: the network could not be asked.
        for (const token of ["none", "throws", { data: { token: { id: 2, precision: 4 } } }, { data: { token: null } }]) {
            const read = await readAutoFill("alice", node({ units: NO_FIELD, before: row({ bufferCapacity: "122.0000" }), token }).ask);
            expect(!read.ok && read.why).toMatch(/the network could not be asked/);
        }
    });
    it("the older way is taken ONLY when the node's refusal names the field: any other refusal is a network that could not be asked", async () => {
        for (const units of [{ data: null, errors: [{ message: "unauthorized" }] }, { errors: [] }, "none", "throws"]) {
            const { ask, asked } = node({ units, before: row({ bufferCapacity: "122.0000" }) });
            const read = await readAutoFill("alice", ask);
            expect(!read.ok && read.why).toMatch(/the network could not be asked/);
            expect(asked).toHaveLength(1);
        }
    });
    it("`unitsOf`: digits after the point are exactly the precision, or nothing is read", () => {
        expect(unitsOf("122.0000", 4)).toBe(1220000n);
        expect(unitsOf("0.0001", 4)).toBe(1n);
        expect(unitsOf("7", 0)).toBe(7n);
        expect(unitsOf("18446744073709551615", 0)).toBe(2n ** 64n - 1n);
        for (const [text, precision] of [["122.000", 4], ["122.00000", 4], ["122", 4], ["122.0", 0], ["122.", 4], [".5000", 4]] as const)
            expect(unitsOf(text, precision), text).toBeUndefined();
        for (const text of ["1e3", "-1.0000", "+1.0000", "1,000.0000", " 1.0000", "01.0000", "1.0000 ", "", "NaN"]) expect(unitsOf(text, 4), text).toBeUndefined();
        expect(unitsOf(122, 0)).toBeUndefined();
        expect(unitsOf({ value: 1220000 }, 4)).toBeUndefined();
        expect(unitsOf("1.0000", undefined)).toBeUndefined();
        expect(unitsOf("1.0000", 4.5)).toBeUndefined();
        expect(unitsOf("18446744073709551616", 0)).toBeUndefined();
    });
    it("says the network could not be asked when it could not: never that auto-fill is off", async () => {
        const cases: [string, unknown][] = [
            ["no answer", "none"],
            ["throws", "throws"],
            ["errors", { errors: [{ message: "unauthorized" }], data: null }],
            ["no row", { data: { getBillingConfig: { enabled: true, token: 1 }, userResources: null } }],
            ["no threshold", row({ bufferCapacityUnits: "1", autoFillThresholdPercent: null })],
            ["a threshold that is none", row({ bufferCapacityUnits: "1", autoFillThresholdPercent: 101 })],
            ["no token", row({ bufferCapacityUnits: "1" }, { enabled: true, token: null })],
        ];
        for (const [name, units] of cases) {
            const read = await readAutoFill("alice", node({ units }).ask);
            expect(!read.ok && read.why, name).toMatch(/the network could not be asked/);
        }
        const read = await readAutoFill("Not An Account", node({ units: row({ bufferCapacityUnits: "1" }) }).ask);
        expect(!read.ok && read.why).toMatch(/the network could not be asked/);
    });
    it("says a network that does not bill does not bill", async () => {
        for (const config of [{ enabled: false, token: 1 }, null]) {
            const read = await readAutoFill("alice", node({ units: row({ bufferCapacityUnits: "1" }, config) }).ask);
            expect(!read.ok && read.why).toMatch(/does not bill/);
        }
    });
});

describe("the pinned memo is the resource app's client plugin's ONE constant", () => {
    it("FUEL_MEMO is the text of `REFILL_MEMO` in vserver's client plugin, and its top_up writes that constant", () => {
        const source = readFileSync(new URL("../../../../../system/VirtualServer/client-plugin/src/lib.rs", import.meta.url), "utf8");
        const constant = /^pub const REFILL_MEMO: &str = "([^"\\]*)";$/m.exec(source);
        expect(constant?.[1]).toBe(FUEL_MEMO);
        // The automatic refill passes the constant to the wallet's `refuel`, and no literal.
        const topUp = source.slice(source.indexOf("async fn top_up("));
        expect(topUp.slice(0, topUp.indexOf("\n    }\n"))).toMatch(/wallet\.refuel\(tx, token, missing\.to_string\(\), REFILL_MEMO\.to_string\(\)\)/);
    });
});
