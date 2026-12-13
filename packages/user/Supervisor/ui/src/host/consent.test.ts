// @vitest-environment node
// THE CHECK before a client plugin's transaction is signed (consent.ts):
// what it signs, and every refusal.
import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { type AutoFill, type AutoFillRead, type Claims, type ConsentStores, FUEL_MEMO, checkHostTransaction, checkSubmit, denied, readAutoFill, sameActions, wholeUnits } from "./consent";
import { fromHex } from "./host";
import fixture from "./transaction.fixture.json";
import { AUTO_FILL_KEY, AUTO_FILL_TABLE, NO_ARGUMENTS, type Transfer, accountNumber, autoFillRowOf, actionsOf, packSetAppPath, packTransaction, packTransfer, setAppPathOf } from "./transaction";
import { memoryVouches } from "./vouches";

const n = (name: string) => accountNumber(name)!;
const CHAIN = "c0ffee";
type Act = { sender?: string; service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act", data: Uint8Array = Uint8Array.of(1, 2, 3)): Act => ({ service, method, data });

const refill = (change: Partial<Transfer> = {}, user = "alice"): Transfer => ({
    token: 1,
    from: { trustee: n(user), beneficiary: n(user), kind: 0, tag: "" },
    to: { trustee: n("vserver"), beneficiary: n(user), kind: 31, tag: "" },
    amount: 801n,
    memo: "Refilling resource buffer",
    data: new Uint8Array(0),
    flags: 0,
    terms: 0,
    ...change,
});
/** The fuel prefix as the resource app's and the wallet's plugins add it. */
const fuel = (change: Partial<Transfer> = {}): Act[] => [act("tokens", "transfer", packTransfer(refill(change))), act("vserver", "refresh_res", NO_ARGUMENTS)];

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
        expect(await check([act("tokens")])).toMatch(/another service is not signed for a page of shop unasked/);
        expect(await check([act("shop"), act("shop"), act("tokens")])).toMatch(/another service/);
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
    const VOUCHED: [string, string, string][] = [["alice", "tokens", "shop"]];
    const pay = [act("tokens", "transfer")];
    it("is signed when the host's record vouch[user][s][p] exists and s is entered as the user", async () => {
        expect(await check(pay, { under: "tokens", opener: "tokens" }, { vouches: VOUCHED })).toBe("standing");
    });
    it("refused: no record (never given, given to another app, by another service, for another user, on another network)", async () => {
        const rx = /tokens holds no standing permission the host saw alice give shop/;
        expect(await check(pay, { under: "tokens" })).toMatch(rx);
        expect(await check(pay, { under: "tokens" }, { vouches: [["alice", "tokens", "market"]] })).toMatch(rx);
        expect(await check(pay, { under: "tokens" }, { vouches: [["alice", "symbol", "shop"]] })).toMatch(rx);
        expect(await check(pay, { under: "tokens" }, { vouches: [["bob", "tokens", "shop"]] })).toMatch(rx);
        expect(await check(pay, { under: "tokens", chain: "another" }, { vouches: VOUCHED })).toMatch(rx);
    });
    it("refused after the record is removed (revocation)", async () => {
        const { stores, vouches } = await world({ vouches: VOUCHED });
        const run = async () => {
            const r = await checkHostTransaction(packed(pay), claims(pay, { under: "tokens" }), stores);
            return r.ok ? r.checked.branch : r.why;
        };
        expect(await run()).toBe("standing");
        await vouches.remove(CHAIN, "alice", "tokens", "shop");
        expect(await run()).toMatch(/holds no standing permission/);
        // Removed again, given again: as it says.
        await vouches.remove(CHAIN, "alice", "tokens", "shop");
        await vouches.put(CHAIN, "alice", "tokens", "shop");
        await vouches.put(CHAIN, "alice", "tokens", "shop");
        expect(await run()).toBe("standing");
    });
    it("refused: an action that is not the vouching service's, the page's own included", async () => {
        const rx = /another service is not signed under a standing permission of tokens/;
        expect(await check([act("tokens"), act("shop")], { under: "tokens" }, { vouches: VOUCHED })).toMatch(rx);
        expect(await check([act("symbol")], { under: "tokens" }, { vouches: VOUCHED })).toMatch(rx);
    });
    it("refused: the service that keeps the permission is entered as another account, or as nobody (a kept grant needs its app's session)", async () => {
        const rx = /^not-signed-in: tokens, which keeps the permission, is not entered as alice/;
        expect(await check(pay, { under: "tokens" }, { vouches: VOUCHED, entered: { shop: "alice", tokens: "bob" } })).toMatch(rx);
        expect(await check(pay, { under: "tokens" }, { vouches: VOUCHED, entered: { shop: "alice" } })).toMatch(rx);
    });
    it("refused: under the page's own app, and under what is not an app", async () => {
        expect(await check([act("shop")], { under: "shop" }, { vouches: [["alice", "shop", "shop"]] })).toMatch(/another app's/);
        for (const under of ["", "Tokens", "tokens/view", "x-admin"]) expect(await check(pay, { under })).toMatch(/what vouches is not an app/);
    });
    it("DENYLIST: never for an account-control service, though the record exists", async () => {
        for (const service of ["auth-sig", "auth-any", "auth-delg", "auth-dyn", "auth-none", "auth-rcovr", "auth-new", "accounts", "setcode", "staged-tx", "packages", "transact"]) {
            expect(denied(service)).toBe(true);
            expect(await check([act(service, "setKey")], { under: service }, { vouches: [["alice", service, "shop"]] })).toMatch(
                new RegExp(`an action of ${service} is never signed under a standing permission`),
            );
        }
        for (const service of ["tokens", "symbol", "authority", "vserver", "profiles"]) expect(denied(service)).toBe(false);
    });
});

describe("AN APP'S FOLDER: a write into the page's own app's folder of the user's files, under the grant the CHAIN checks", () => {
    const ID = "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku";
    const put = (app = "shop", path = "settings.dat", id = ID) => act("ipfs", "setAppPath", packSetAppPath({ app: n(app), path, id }));
    const chunk = act("ipfs", "putChunks", Uint8Array.of(9, 9, 9));
    const under = { under: "ipfs", opener: "ipfs" };
    it("is signed with no record of the host's: the file's bytes and setAppPath, or setAppPath alone (also a removal)", async () => {
        expect(await check([chunk, put()], under)).toBe("app-folder");
        expect(await check([put()], under)).toBe("app-folder");
        expect(await check([put("shop", "drafts/one", "")], under)).toBe("app-folder");
    });
    it("no vouch is asked for a second time, and a standing permission of the file store's stays what it was", async () => {
        const { stores, asked } = await world();
        expect((await checkHostTransaction(packed([chunk, put()]), claims([], under), stores)).ok).toBe(true);
        expect(asked).toEqual(["entered shop", "entered ipfs", "vouched ipfs shop"]);
        expect(await check([act("ipfs", "setPath")], under, { vouches: [["alice", "ipfs", "shop"]] })).toBe("standing");
    });
    it("needs nothing of this device: Files was never entered as the user in this browser, and the write is still signed; any other action still is not", async () => {
        const entered = { shop: "alice", ipfs: undefined };
        expect(await check([chunk, put()], under, { entered })).toBe("app-folder");
        expect(await check([act("ipfs", "setPath")], under, { entered })).toMatch(/not-signed-in: ipfs, which keeps the permission, is not entered as alice/);
        expect(await check([put("home")], under, { entered })).toMatch(/not-signed-in: ipfs/);
    });
    it("refused: A PAGE NAMING ANOTHER APP's folder", async () => {
        const rx = /ipfs holds no standing permission the host saw alice give shop/;
        expect(await check([chunk, put("home")], under)).toMatch(rx);
        expect(await check([put("ipfs")], under)).toMatch(rx);
    });
    it("refused: any other action of the file store (the user's own files are not an app's to change), in any place", async () => {
        const rx = /ipfs holds no standing permission the host saw alice give shop/;
        for (const method of ["setPath", "unpin", "grant", "revoke", "mkdir", "mv", "cp", "putFolder", "setDefault", "mkNode", "unhold"]) {
            expect(await check([act("ipfs", method)], under), method).toMatch(rx);
            expect(await check([act("ipfs", method), put()], under), method).toMatch(rx);
            expect(await check([put(), act("ipfs", method)], under), method).toMatch(rx);
        }
        // More bytes than one write stores; two writes; nothing but bytes.
        expect(await check([chunk, chunk, put()], under)).toMatch(rx);
        expect(await check([put(), put()], under)).toMatch(rx);
        expect(await check([chunk], under)).toMatch(rx);
        // Arguments that are not exactly setAppPath's.
        expect(await check([act("ipfs", "setAppPath", Uint8Array.of(1, 2, 3))], under)).toMatch(rx);
        const good = packSetAppPath({ app: n("shop"), path: "a", id: ID });
        expect(await check([act("ipfs", "setAppPath", good.slice(0, good.length - 60))], under)).toMatch(rx);
        expect(await check([act("ipfs", "setAppPath", good.slice(0, 7))], under)).toMatch(rx);
        expect(setAppPathOf(good)).toEqual({ app: n("shop"), path: "a", id: ID });
    });
    it("refused: an action of another service beside it, and the same shape under another service's name", async () => {
        expect(await check([put(), act("tokens", "transfer")], under)).toMatch(/an action of another service is not signed under a standing permission of ipfs/);
        expect(await check([act("shop", "act"), put()], under)).toMatch(/an action of another service is not signed under a standing permission of ipfs/);
        expect(await check([act("tokens", "setAppPath", packSetAppPath({ app: n("shop"), path: "a", id: ID }))], { under: "tokens" })).toMatch(/tokens holds no standing permission/);
    });
    it("refused: not `under` the file store (the broker's word is still needed), to be confirmed, or from the file store's own page as another's", async () => {
        expect(await check([put()], {})).toMatch(/an action of another service is not signed for a page of shop unasked/);
        expect(await check([put()], { ...under, confirm: true })).toMatch(/not both/);
        expect(await check([put("ipfs")], { ...under, page: "ipfs" })).toMatch(/a standing permission is another app's/);
    });
    it("refused: WRONG ACCOUNT. The page's app is entered as another account or as nobody; an action sent by another. (Who Files is entered as on this device is no part of it: the signer is the page's account.)", async () => {
        expect(await check([put()], under, { entered: { shop: "alice", ipfs: "bob" } })).toBe("app-folder");
        expect(await check([put()], under, { entered: { ipfs: "alice" } })).toMatch(/not-signed-in: shop/);
        expect(await check([put()], under, { entered: { shop: "bob", ipfs: "alice" } })).toMatch(/not-signed-in: shop/);
        const { stores } = await world();
        const other = await checkHostTransaction(packed([put()], "bob"), claims([], under), stores);
        expect(!other.ok && other.why).toMatch(/an action sent by another account/);
    });
    it("never from the terminal page; in the dock it is the app's page's, under the dock's session", async () => {
        expect(await check([put()], { ...under, shell: "cli" })).toMatch(/a standing permission is not used from the terminal page/);
        expect(await check([put()], { ...under, shell: "home", terminal: true })).toMatch(/a standing permission is not used from the terminal page/);
        expect(await check([chunk, put()], { ...under, shell: "home" }, { entered: { home: "alice" } })).toBe("app-folder");
        expect(await check([chunk, put("home")], { ...under, shell: "home" }, { entered: { home: "alice" } })).toMatch(/holds no standing permission/);
    });
    it("fuel leads it as it leads any transaction, and no evidence rides on it", async () => {
        expect(await check([...fuel(), chunk, put()], { ...under, fuel: 2 })).toBe("app-folder");
        expect(await check([chunk, put()], { ...under, evidence: [{ verifyService: "verify-eth", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "shop" }] })).toMatch(/evidence/);
    });
    it("the service's action is named as this check names it (setAppPath, putChunks in the file store's source)", () => {
        const source = readFileSync(new URL("../../../../Ipfs/service/src/lib.rs", import.meta.url), "utf8");
        expect(source).toMatch(/fn setAppPath\(app: AccountNumber, path: String, id: String\)/);
        expect(source).toMatch(/fn putChunks\(chunks: Vec<ChunkIn>, tier: u8\)/);
        expect(source).toMatch(/#\[psibase::service\(name = "ipfs"/);
    });
});

describe("JOINED: a transaction several apps' plugins built, each other app's plugin saying the user allowed its action", () => {
    // The bridge's page: the bridge's own action, and the wallet's transfer that the wallet's plugin added and allowed.
    const both = [act("shop", "order"), act("tokens", "transfer")];
    const once = [{ service: "tokens", how: "once" }];
    const standing = [{ service: "tokens", how: "standing" }];
    const VOUCHED: [string, string, string][] = [["alice", "tokens", "shop"]];
    it("signed: the page's own action and the wallet's, allowed once on the wallet's word", async () => {
        expect(await check(both, { joined: once })).toBe("joined");
        // In any order, and with only the other app's action.
        expect(await check([act("tokens", "transfer"), act("shop", "order")], { joined: once })).toBe("joined");
        expect(await check([act("tokens", "transfer")], { joined: once })).toBe("joined");
        // Two other apps, each by its own plugin's word.
        expect(await check([...both, act("nft", "debit")], { joined: [...once, { service: "nft", how: "once" }] })).toBe("joined");
    });
    it("asks the key store for the page's session and for each joined service's, and no vouch for `once`", async () => {
        const { stores, asked } = await world();
        const result = await checkHostTransaction(packed(both), claims(both, { joined: once }), stores);
        expect(result.ok).toBe(true);
        expect(asked).toEqual(["entered shop", "entered tokens"]);
    });
    it("refused: an action of a service that is neither the page's nor a joined one", async () => {
        const rx = /neither shop nor one whose plugin said the user allowed it/;
        expect(await check([...both, act("symbol", "buy")], { joined: once })).toMatch(rx);
        expect(await check([act("symbol", "buy")], { joined: once })).toMatch(rx);
    });
    it("refused: the same transaction with NOBODY's word is not signed (the wallet's action added plainly)", async () => {
        expect(await check(both)).toMatch(/an action of another service is not signed for a page of shop unasked/);
        expect(await check(both, { joined: [] })).toMatch(/an action of another service is not signed for a page of shop unasked/);
        expect(await check(both, { confirm: true })).toMatch(/^declined: this needs your confirmation/);
    });
    it("refused: a joined name with no action, the page's own name, a name twice, what is not an app, a way not known", async () => {
        expect(await check(both, { joined: [...once, { service: "nft", how: "once" }] })).toMatch(/nft is said to have joined, and no action is its/);
        expect(await check(both, { joined: [...once, { service: "shop", how: "once" }] })).toMatch(/shop's own actions are its own page's/);
        expect(await check(both, { joined: [...once, ...once] })).toMatch(/tokens is named twice/);
        for (const service of ["", "Tokens", "tokens/view", "x-admin"]) expect(await check(both, { joined: [{ service, how: "once" }] })).toMatch(/a joined service is not an app/);
        for (const how of ["", "Once", "by-rule", "harmless"]) expect(await check(both, { joined: [{ service: "tokens", how }] })).toMatch(/is not a way this host knows/);
        expect(await check(both, { joined: "tokens" as unknown as [] })).toMatch(/not a list/);
        expect(await check(both, { joined: [null] as unknown as [] })).toMatch(/a joined service is not an app/);
    });
    it("refused: an account-control service's action, whoever's word it has", async () => {
        for (const service of ["accounts", "auth-sig"]) {
            expect(denied(service)).toBe(true);
            expect(await check([act("shop"), act(service, "setKey")], { joined: [{ service, how: "once" }] })).toMatch(new RegExp(`an action of ${service} is sent from its own page only`));
        }
    });
    it("refused: the joined service is not entered as the user in this browser (nobody, or another account)", async () => {
        const rx = /^not-signed-in: tokens, whose plugin allowed its action, is not entered as alice/;
        expect(await check(both, { joined: once }, { entered: { shop: "alice" } })).toMatch(rx);
        expect(await check(both, { joined: once }, { entered: { shop: "alice", tokens: "bob" } })).toMatch(rx);
        // And the page's own session, as ever.
        expect(await check(both, { joined: once }, { entered: { tokens: "alice" } })).toMatch(/^not-signed-in: shop is not entered as alice/);
    });
    it("`standing` needs the host's own record, as a standing permission does everywhere", async () => {
        const rx = /tokens holds no standing permission the host saw alice give shop/;
        expect(await check(both, { joined: standing })).toMatch(rx);
        expect(await check(both, { joined: standing }, { vouches: [["alice", "tokens", "market"]] })).toMatch(rx);
        expect(await check(both, { joined: standing }, { vouches: [["bob", "tokens", "shop"]] })).toMatch(rx);
        expect(await check(both, { joined: standing, chain: "another" }, { vouches: VOUCHED })).toMatch(rx);
        expect(await check(both, { joined: standing }, { vouches: VOUCHED })).toBe("joined");
    });
    it("refused, not resolved: `joined` with confirm true, and with `under`", async () => {
        const rx = /allowed by the plugins that built it, or to be confirmed, or under a standing permission: one of them/;
        expect(await check(both, { joined: once, confirm: true })).toMatch(rx);
        expect(await check(both, { joined: once, under: "tokens" }, { vouches: VOUCHED })).toMatch(rx);
    });
    it("fuel leads it as it leads any transaction, and is held to its shape", async () => {
        expect(await check([...fuel(), ...both], { joined: once, fuel: 2 })).toBe("joined");
        expect(await check([...fuel({ amount: 5000n }), ...both], { joined: once, fuel: 2 })).toMatch(/^fuel: /);
    });
    it("an action sent by another account is not signed, joined or not", async () => {
        const { stores } = await world();
        const result = await checkHostTransaction(packTransaction([{ sender: "alice", ...both[0] }, { sender: "bob", ...both[1] }]), claims(both, { joined: once }), stores);
        expect(result).toEqual({ ok: false, why: "an action sent by another account is not signed as alice" });
    });
    it("what was handed in is copied first: changing the list afterwards changes nothing", async () => {
        const { stores } = await world({ entered: { shop: "alice", tokens: "alice" } });
        const handed = [{ service: "tokens", how: "once" }];
        const slow: ConsentStores = { ...stores, enteredAs: async (app) => (await Promise.resolve(), (handed[0].service = "symbol"), stores.enteredAs(app)) };
        const result = await checkHostTransaction(packed(both), claims(both, { joined: handed }), slow);
        expect(result.ok && result.checked.branch).toBe("joined");
    });
});

describe("CONFIRMED and the exclusive branches", () => {
    it("refused for now: what needs the user's confirmation, whatever else holds", async () => {
        expect(await check([act("shop")], { confirm: true })).toMatch(/^declined: this needs your confirmation/);
        expect(await check([act("tokens")], { confirm: true })).toMatch(/^declined/);
    });
    it("refused, not resolved: `under` with confirm true, though the record exists", async () => {
        expect(await check([act("tokens")], { confirm: true, under: "tokens" }, { vouches: [["alice", "tokens", "shop"]] })).toMatch(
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
        expect(await check([...fuel(), act("tokens", "transfer")], { fuel: 2, under: "tokens" }, { vouches: [["alice", "tokens", "shop"]] })).toBe("standing");
        // A page of the wallet itself: its own actions after its own refill.
        expect(await check([...fuel(), act("tokens", "transfer")], { fuel: 2, page: "tokens" })).toBe("own");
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
        expect(await shaped([fuel()[1], fuel()[0]])).toMatch(/fuel action 1 is not tokens.transfer/);
        expect(await shaped([act("tokens", "burn", fuel()[0].data), fuel()[1]])).toMatch(/fuel action 1 is not tokens.transfer/);
        expect(await shaped([act("symbol", "transfer", fuel()[0].data), fuel()[1]])).toMatch(/fuel action 1 is not tokens.transfer/);
        expect(await shaped([fuel()[0], act("vserver", "conf_buffer", NO_ARGUMENTS)])).toMatch(/fuel action 2 is not vserver.refresh_res/);
        expect(await shaped([fuel()[0], act("tokens", "refresh_res", NO_ARGUMENTS)])).toMatch(/fuel action 2 is not vserver.refresh_res/);
        // The transfer: from the user's own balance, to the user's OWN fuel escrow.
        expect(await shaped(fuel({ to: { ...refill().to, beneficiary: n("bob") } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ to: { ...refill().to, trustee: n("bob") } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ to: { ...refill().to, kind: 0 } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ to: { ...refill().to, kind: 16 } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ to: { ...refill().to, tag: "00112233445566778899aabbccddeeff" } }))).toMatch(/not to the user's own fuel/);
        expect(await shaped(fuel({ from: { ...refill().from, beneficiary: n("bob") } }))).toMatch(/not from the user's own balance/);
        expect(await shaped(fuel({ from: { ...refill().from, kind: 31 } }))).toMatch(/not from the user's own balance/);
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
        expect(await shaped(fuel({ flags: 2 }))).toMatch(/carries what a refill does not/);
        // (Terms stated: a refill states none.)
        expect(await shaped(fuel({ terms: 37 }))).toMatch(/carries what a refill does not/);
        expect(await shaped([act("tokens", "transfer", Uint8Array.of(1, 2, 3)), fuel()[1]])).toMatch(/arguments are not a transfer's/);
        expect(await shaped([fuel()[0], act("vserver", "refresh_res", new Uint8Array(0))])).toMatch(/refresh_res has no arguments/);
        expect(await shaped([fuel()[0], act("vserver", "refresh_res", Uint8Array.of(0, 0))])).toMatch(/refresh_res has no arguments/);
        // Nothing else of the resource app later in the list.
        expect(await check([...fuel(), act("vserver", "conf_buffer")], { fuel: 2, page: "vserver" })).toMatch(/an action of vserver follows the fuel prefix/);
    });
    it("refused: a fuel prefix does not excuse what follows it", async () => {
        expect(await check([...fuel(), act("tokens", "transfer")], { fuel: 2 })).toMatch(/another service is not signed for a page of shop unasked/);
        expect(await check([...fuel(), act("shop")], { fuel: 2, confirm: true })).toMatch(/^declined/);
        expect(await check([...fuel(), act("tokens")], { fuel: 2, under: "tokens" })).toMatch(/holds no standing permission/);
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
        await expect(checkSubmit({ ...tx, actions: [act("tokens")] }, "shop", "alice", CHAIN, stores)).rejects.toThrow(/^host: an action of another service/);
        await expect(checkSubmit({ ...tx, confirm: true }, "shop", "alice", CHAIN, stores)).rejects.toThrow(/^declined: /);
        await expect(checkSubmit({ ...tx, actions: [act("Not An App")] }, "shop", "alice", CHAIN, stores)).rejects.toThrow(/^host: the transaction cannot be packed/);
        // The fuel prefix is what leads the list the broker handed out.
        const fuelled = { ...tx, actions: [...fuel(), act("shop")], fuel: 2 };
        expect((await checkSubmit(fuelled, "shop", "alice", CHAIN, stores)).actions).toHaveLength(3);
    });
});

describe("the auto-fill setting is the DEVICE'S, and its level an INTEGER of the smallest unit (`readAutoFill`)", () => {
    // The plugin's own row (its test `the_devices_row_is_these_bytes_under_this_key`): on, below 35%, up to 405000 units.
    const ROW = "13000123082e0600000000007bf2ec40a2010000";
    const OFF = "13000023082e0600000000007bf2ec40a2010000";
    /** The same row with no level of the user's own (top_up 0): on, below 35%, up to the first fuel. */
    const NO_LEVEL = "1300012300000000000000007bf2ec40a2010000";
    const first = (fields: Record<string, unknown> = {}) => ({ data: { history: { edges: [{ node: { tokenId: 1, c: "vserver", d: "alice", toKind: 31, toTag: "", amount: "1000000", ...fields } }] } } });
    const NONE = { data: { history: { edges: [] } } };
    /** A node: its answer to the billing query and to the first-fuel query. What is asked is recorded. */
    const node = (answers: { billing?: unknown; first?: unknown } = {}) => {
        const asked: string[] = [];
        const ask = async (service: string, query: string) => {
            asked.push(`${service} ${query}`);
            const answer =
                service === "vserver" && query === "query { getBillingConfig { enabled token } }"
                    ? "billing" in answers
                        ? answers.billing
                        : { data: { getBillingConfig: { enabled: true, token: 1 } } }
                    : service === "tokens" && /^query \{ history\(/.test(query)
                      ? "first" in answers
                          ? answers.first
                          : first()
                      : undefined;
            if (answer === "throws") throw new Error("no answer");
            return answer === undefined || answer === "none" ? undefined : JSON.stringify(answer);
        };
        return { ask, asked };
    };
    const kept = (row: string | null) => async () => row;

    it("NOTHING KEPT on the device: on, below 20%, up to the account's FIRST FUEL, which the token service's history says in whole units", async () => {
        const { ask, asked } = node();
        expect(await readAutoFill("alice", ask, kept(null))).toEqual({ ok: true, setting: { token: 1, capacity: 1000000n, thresholdPercent: 20 } });
        expect(asked).toEqual([
            "vserver query { getBillingConfig { enabled token } }",
            'tokens query { history(trustee: "vserver", beneficiary: "alice", kind: 31, tag: "", user: "alice", first: 1, tokenId: 1) { edges { node { tokenId c d toKind toTag amount } } } }',
        ]);
        expect(wholeUnits("0")).toBe(0n);
        expect(wholeUnits("18446744073709551615")).toBe(2n ** 64n - 1n);
    });
    it("THE USER'S OWN LEVEL on this device stands, and then the history is not asked", async () => {
        const { ask, asked } = node({ first: "throws" });
        expect(await readAutoFill("alice", ask, kept(ROW))).toEqual({ ok: true, setting: { token: 1, capacity: 405000n, thresholdPercent: 35 } });
        expect(asked).toEqual(["vserver query { getBillingConfig { enabled token } }"]);
        // The user's percent with no level of their own: the first fuel.
        expect(await readAutoFill("alice", node().ask, kept(NO_LEVEL))).toEqual({ ok: true, setting: { token: 1, capacity: 1000000n, thresholdPercent: 35 } });
    });
    it("TURNED OFF on this device: no refill, and nothing is asked of the network", async () => {
        const { ask, asked } = node();
        expect(await readAutoFill("alice", ask, kept(OFF))).toEqual({ ok: false, why: "the user has not turned auto-fill on" });
        expect(asked).toEqual([]);
    });
    it("a row that is not the plugin's row, or cannot be read, is refused: never the defaults in its place", async () => {
        for (const row of ["", "00", ROW.slice(2), ROW + "00", ROW.replace("0123", "0100"), ROW.replace("0123", "0165"), ROW.replace("130001", "130101"), "zz"]) {
            const read = await readAutoFill("alice", node().ask, kept(row));
            expect(!read.ok && read.why, row).toMatch(/is not one: it is not guessed/);
        }
        const read = await readAutoFill("alice", node().ask, async () => {
            throw new Error("the store is closed");
        });
        expect(read).toEqual({ ok: false, why: "the auto-fill setting this device keeps could not be read" });
    });
    it("refuses a first fuel that is not all digits: never a decimal's text, a number, or more than an amount holds", async () => {
        for (const written of ["122.0000", "1e6", "-1", "+1", " 1", "1 ", "01", "", "0x10", "1_000", 1220000, null, undefined, { value: "1" }, "18446744073709551616", "9".repeat(21)]) {
            expect(wholeUnits(written), String(written)).toBeUndefined();
            const read = await readAutoFill("alice", node({ first: first({ amount: written }) }).ask, kept(null));
            expect(!read.ok && read.why, String(written)).toMatch(/not a whole number of the billing token's smallest unit/);
        }
    });
    it("a history with no movement into THIS account's fuel is no first fuel: there is nothing to fill to", async () => {
        for (const answer of [NONE, first({ d: "bob" }), first({ c: "exchange" }), first({ toKind: 0 }), first({ tokenId: 2 }), first({ toTag: "736176696e6773000000000000000000" })]) {
            const read = await readAutoFill("alice", node({ first: answer }).ask, kept(null));
            expect(!read.ok && read.why, JSON.stringify(answer)).toMatch(/keeps no first fuel for this account/);
        }
    });
    it("says the network could not be asked when it could not: never that auto-fill is off", async () => {
        const cases: [string, { billing?: unknown; first?: unknown }][] = [
            ["no answer", { billing: "none" }],
            ["throws", { billing: "throws" }],
            ["errors", { billing: { errors: [{ message: "unauthorized" }], data: null } }],
            ["no token", { billing: { data: { getBillingConfig: { enabled: true, token: null } } } }],
            ["no history answer", { first: "none" }],
            ["the history throws", { first: "throws" }],
            ["the history refuses", { first: { errors: [{ message: "the index is being built" }], data: null } }],
            ["no edges", { first: { data: { history: null } } }],
        ];
        for (const [name, answers] of cases) {
            const read = await readAutoFill("alice", node(answers).ask, kept(null));
            expect(!read.ok && read.why, name).toMatch(/the network could not be asked/);
        }
        const read = await readAutoFill("Not An Account", node().ask, kept(null));
        expect(!read.ok && read.why).toMatch(/the network could not be asked/);
    });
    it("says a network that does not bill does not bill", async () => {
        for (const config of [{ enabled: false, token: 1 }, null]) {
            const read = await readAutoFill("alice", node({ billing: { data: { getBillingConfig: config } } }).ask, kept(ROW));
            expect(!read.ok && read.why).toMatch(/does not bill/);
        }
    });
    it("the row's bytes and key are the plugin's own, pinned in its test", () => {
        const source = readFileSync(new URL("../../../../../system/VirtualServer/client-plugin/src/lib.rs", import.meta.url), "utf8");
        expect(source).toContain(`const AUTO_FILL_ROW: &str = "${ROW}";`);
        expect(source).toContain(`const AUTO_FILL_KEY: &str = "${AUTO_FILL_KEY}";`);
        expect(source).toContain("table!(AutoFill, persistent, u8, |row| row.id);");
        expect(AUTO_FILL_TABLE).toBe("AutoFill");
        expect(autoFillRowOf(ROW)).toEqual({ on: true, thresholdPercent: 35, topUp: 405000n });
        expect(autoFillRowOf(OFF)).toEqual({ on: false, thresholdPercent: 35, topUp: 405000n });
        // (As the plugin's runtime writes it into the host's table: capitals. Read from a browser's table on a chain.)
        expect(autoFillRowOf("13000164E0C8100000000000CA62EC66A2010000")).toEqual({ on: true, thresholdPercent: 100, topUp: 1100000n });
        expect(autoFillRowOf(ROW.toUpperCase())).toEqual({ on: true, thresholdPercent: 35, topUp: 405000n });
    });
});

describe("the pinned memo is the resource app's client plugin's ONE constant", () => {
    it("FUEL_MEMO is the text of `REFILL_MEMO` in vserver's client plugin, and its top_up writes that constant", () => {
        const source = readFileSync(new URL("../../../../../system/VirtualServer/client-plugin/src/lib.rs", import.meta.url), "utf8");
        const constant = /^pub const REFILL_MEMO: &str = "([^"\\]*)";$/m.exec(source);
        expect(constant?.[1]).toBe(FUEL_MEMO);
        // The automatic refill passes the constant to the wallet's `refuel`, and no literal.
        const topUp = source.slice(source.indexOf("async fn top_up("));
        expect(topUp.slice(0, topUp.indexOf("\n    }\n"))).toMatch(/wallet\s*\.refuel\(tx, token, missing\.to_string\(\), REFILL_MEMO\.to_string\(\)\)/);
    });
});
