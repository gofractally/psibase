// @vitest-environment node
// THE CHECK before a client plugin's transaction is signed (consent.ts):
// what it signs, and every refusal.
import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { type AutoFill, type AutoFillRead, type Claims, type ConsentStores, DENIED, DENIED_PREFIX, FUEL_MEMO, type OwnKeys, FRONT, JOINABLE_GUARDED, checkHostTransaction, checkSubmit, denied, ownerOf, publicationSuffix, publicationSuffixOf, readAutoFill, sameActions, wholeUnits } from "./consent";
import { accountName as hashedText, accountNumber as encodeAccountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { fromHex } from "./host";
import fixture from "./transaction.fixture.json";
import writeIf from "./set-app-path-if.vectors.json";
import { AUTO_FILL_KEY, AUTO_FILL_TABLE, KEY_EXTENDED, KEY_PLAIN, NO_ARGUMENTS, type Transfer, accountNumber, autoFillRowOf, actionsOf, packSetRoots, packPublishAccount, packPublishAppKey, packSetAppPath, packSetAppPathIf, packTransaction, packTransfer, setAppPathIfOf, setAppPathOf } from "./transaction";

const n = (name: string) => accountNumber(name)!;
type Act = { sender?: string; service: string; method: string; data: Uint8Array };
const act = (service: string, method = "act", data: Uint8Array = Uint8Array.of(1, 2, 3)): Act => ({ service, method, data });

const refill = (change: Partial<Transfer> = {}, user = "alice"): Transfer => ({
    token: 1,
    from: { trustee: n(user), beneficiary: n(user), kind: 0, tag: 0n },
    to: { trustee: n("vserver"), beneficiary: n(user), kind: 31, tag: 0n },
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
// A vault's keys, made up for the check (which compares bytes and never asks whether they are points): each depends
// on the user and the app, as the real ones do.
const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const madeKey = (length: number, lead: number, ...of: string[]) => Uint8Array.from({ length }, (_, i) => (i === 0 ? lead : (of.join("/").charCodeAt(i % of.join("/").length) + i) & 0xff));
const firstContactOf = (user: string) => madeKey(65, 3, "first", user);
const plainOf = (user: string, app: string, label = "enc") => madeKey(33, 2, "plain", user, app, label);
const extendedOf = (user: string, app: string, label = "enc") => madeKey(65, 2, "extended", user, app, label);
/** The account's two older key roots as the vault says them (65 bytes each, two different ones). */
const rootsOf = (user: string) => ({ enc: madeKey(65, 2, "enc root", user), sig: madeKey(65, 3, "sig root", user) });
const vaultKeys = (user: string, app: string): OwnKeys => ({
    firstContact: toHex(firstContactOf(user)),
    plain: toHex(plainOf(user, app)),
    extended: toHex(extendedOf(user, app)),
    roots: { enc: toHex(rootsOf(user).enc), sig: toHex(rootsOf(user).sig) },
});
// The arguments as key-roots' own test packs them in Rust (packages/user/KeyRoots/service/src/app_key_tests.rs,
// `the_publish_actions_arguments_are_these_bytes`): a first-contact key of 65 bytes 0x11; for the app `shop`, a plain
// key of 33 bytes 0x22 and an extended one of 65 bytes 0x33.
const PACKED_ACCOUNT = `050000000205000000${"11".repeat(65)}`;
const PACKED_PLAIN = `0d000000000000000098062a010d000000${"22".repeat(33)}`;
const PACKED_EXTENDED = `0d000000000000000098062a020d000000${"33".repeat(65)}`;
const PACKED_ROOTS = `0d00000000000000010d0000004e000000${"11".repeat(65)}${"22".repeat(65)}`;
/** The three actions the host adds: the account's two older key roots, its first-contact key, and the user's key in an app. */
const pubRoots = (user = "alice") => act("key-roots", "set", packSetRoots(rootsOf(user).enc, rootsOf(user).sig));
const pubAccount = (user = "alice") => act("key-roots", "publishAccount", packPublishAccount(firstContactOf(user)));
const pubKey = (app = "shop", kind: 1 | 2 = KEY_PLAIN, user = "alice", label = "enc") => act("key-roots", "publishAppKey", packPublishAppKey(n(app), kind, kind === KEY_PLAIN ? plainOf(user, app, label) : extendedOf(user, app, label)));
/** The stores of a browser where alice is entered at every app named. */
const world = async (options: { entered?: Record<string, string | undefined>; autoFill?: AutoFillRead | "throws"; ownKeys?: ((user: string, app: string) => OwnKeys | undefined) | "none" } = {}) => {
    const asked: string[] = [];
    const stores: ConsentStores = {
        enteredAs: async (app) => (asked.push(`entered ${app}`), options.entered ? options.entered[app] : "alice"),
        autoFill: async () => {
            asked.push("autoFill");
            if (options.autoFill === "throws") throw new Error("the node did not answer");
            return (options.autoFill as AutoFillRead | undefined) ?? { ok: true, setting: AUTO };
        },
        // The vault of this browser: alice's, with her keys in every app (below), unless a test says otherwise.
        ...(options.ownKeys === "none" ? {} : { ownKeys: async (user: string, app: string) => (asked.push(`ownKeys ${user} ${app}`), options.ownKeys ? (options.ownKeys as (user: string, app: string) => OwnKeys | undefined)(user, app) : vaultKeys(user, app)) }),
    };
    return { stores, asked };
};
const claims = (_actions: Act[], change: Partial<Claims> = {}): Claims => ({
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
        for (const page of ["", "Shop", "shop/view", "x-admin", "a".repeat(25)]) expect(await check([act("shop")], { page })).toMatch(/not an app's/);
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
    it("THE DOCK: an account-control service's own page there sends its own actions, under the dock's session; THE TERMINAL PAGE still sends none", async () => {
        const at = { page: "accounts", opener: "accounts" };
        const mine = [act("accounts", "setAuthServ")];
        expect(await check(mine, { ...at, shell: "home" }, { entered: { home: "alice" } })).toBe("own");
        expect(await check([act("auth-sig", "setKey")], { page: "auth-sig", opener: "auth-sig", shell: "home" }, { entered: { home: "alice" } })).toBe("own");
        // Its own actions, no more than at its own address.
        expect(await check([...mine, act("tokens", "transfer")], { ...at, shell: "home" }, { entered: { home: "alice" } })).toMatch(/an action of another service is not signed for a page of accounts unasked/);
        // The terminal page, at its own address and run by the dock: refused as it was.
        expect(await check(mine, { ...at, shell: "cli" }, { entered: { cli: "alice" } })).toBe("an action of accounts is sent from its own page only, not from the terminal page");
        expect(await check(mine, { ...at, shell: "home", terminal: true }, { entered: { home: "alice" } })).toBe("an action of accounts is sent from its own page only, not from the terminal page");
    });
});

describe("A FRONT: a service that names a front has no client plugin and no page of its own; its actions are judged as its front's", () => {
    const deploy = act("setcode", "setCode");
    it("step 0 is one pair: setcode names accounts, and nothing else names a front", () => {
        expect(FRONT).toEqual({ setcode: "accounts" });
        expect(ownerOf("setcode")).toBe("accounts");
        for (const service of ["accounts", "tokens", "auth-sig", "toString", "constructor", ""]) expect(ownerOf(service)).toBe(service);
    });
    it("OWN on a page of the front: accounts' actions and setcode's, together and setcode's alone; in the dock too", async () => {
        const at = { page: "accounts", opener: "accounts" };
        expect(await check([act("accounts", "setAuthServ"), deploy], at)).toBe("own");
        expect(await check([deploy], at)).toBe("own");
        expect(await check([deploy], { ...at, shell: "home" }, { entered: { home: "alice" } })).toBe("own");
        // The front's page has its own and what it fronts, and nothing more.
        expect(await check([deploy, act("staged-tx", "propose")], at)).toMatch(/an action of another service is not signed for a page of accounts unasked/);
    });
    it("refused: a page of setcode itself. It has no page: nothing of setcode's or of accounts' is signed for one, at its own address or in the dock", async () => {
        const rx = /^setcode has no page of its own: the plugin of accounts builds its actions, and they are sent from a page of accounts$/;
        const at = { page: "setcode", opener: "setcode" };
        expect(await check([deploy], at)).toMatch(rx);
        expect(await check([act("accounts", "setAuthServ")], at)).toMatch(rx);
        expect(await check([deploy], { ...at, shell: "home" }, { entered: { home: "alice" } })).toMatch(rx);
        expect(await check([act("tokens"), deploy], { ...at, joined: [{ service: "tokens", how: "once" }] })).toMatch(rx);
        // Not by accounts' word either: a page of setcode is nobody's page, so accounts joins nothing there.
        expect(await check([deploy], { ...at, joined: [{ service: "accounts", how: "once" }] })).toMatch(rx);
    });
    it("refused: setcode's action as the OWN of any other page, alone or beside the page's own", async () => {
        for (const page of ["forum", "shop", "tokens", "auth-sig", "packages"]) {
            const rx = new RegExp(`an action of another service is not signed for a page of ${page} unasked`);
            expect(await check([deploy], { page, opener: page }), page).toMatch(rx);
            expect(await check([act(page), deploy], { page, opener: page }), page).toMatch(rx);
        }
        // And the terminal page for the front or for another app: as it was.
        expect(await check([deploy], { page: "accounts", shell: "cli" }, { entered: { cli: "alice" } })).toMatch(/not from the terminal page/);
        expect(await check([deploy], { page: "forum", shell: "cli" }, { entered: { cli: "alice" } })).toMatch(/an action of another service is not signed for a page of forum unasked/);
    });
    it("refused under a standing permission: of setcode, of accounts, and setcode's action under another service's", async () => {
        expect(await check([deploy], { under: "setcode" })).toBe("an action of setcode is never signed under a standing permission");
        expect(await check([deploy], { under: "accounts" })).toBe("an action of accounts is never signed under a standing permission");
        expect(await check([act("accounts", "setAuthServ"), deploy], { under: "accounts" })).toBe("an action of accounts is never signed under a standing permission");
        expect(await check([deploy], { under: "tokens" })).toMatch(/an action of another service is not signed under a standing permission of tokens/);
    });
});

describe("STANDING: under a permission its own plugin keeps and decides on", () => {
    const pay = [act("tokens", "transfer")];
    it("is signed on the owning plugin's word (the broker's `under`), where s is entered as the user: no record of the host's is read", async () => {
        const { stores, asked } = await world();
        const result = await checkHostTransaction(packed(pay), claims(pay, { under: "tokens", opener: "tokens" }), stores);
        expect(result.ok && result.checked.branch).toBe("standing");
        // ALL the stores were asked: the two sessions. (A store that says a grant exists is not in `ConsentStores`.)
        expect(asked).toEqual(["entered shop", "entered tokens"]);
        expect(Object.keys(stores).sort()).toEqual(["autoFill", "enteredAs", "ownKeys"]);
    });
    it("refused: an action that is not the service's whose plugin spoke, the page's own included (a plugin speaks for its own service only)", async () => {
        const rx = /another service is not signed under a standing permission of tokens/;
        expect(await check([act("tokens"), act("shop")], { under: "tokens" })).toMatch(rx);
        expect(await check([act("symbol")], { under: "tokens" })).toMatch(rx);
    });
    it("refused: the service that keeps the permission is entered as another account, or as nobody (a kept grant needs its app's session)", async () => {
        const rx = /^not-signed-in: tokens, which keeps the permission, is not entered as alice/;
        expect(await check(pay, { under: "tokens" }, { entered: { shop: "alice", tokens: "bob" } })).toMatch(rx);
        expect(await check(pay, { under: "tokens" }, { entered: { shop: "alice" } })).toMatch(rx);
    });
    it("refused: under the page's own app, and under what is not an app", async () => {
        expect(await check([act("shop")], { under: "shop" })).toMatch(/another app's/);
        for (const under of ["", "Tokens", "tokens/view", "x-admin"]) expect(await check(pay, { under })).toMatch(/what keeps the standing permission is not an app/);
    });
    it("DENYLIST: never for an account-control service, whatever its plugin said", async () => {
        for (const service of ["auth-sig", "auth-any", "auth-delg", "auth-dyn", "auth-none", "auth-rcovr", "auth-new", "accounts", "setcode", "staged-tx", "packages", "transact"]) {
            expect(denied(service)).toBe(true);
            expect(await check([act(service, "setKey")], { under: service })).toMatch(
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
    it("is signed: the file's bytes and setAppPath, or setAppPath alone (also a removal)", async () => {
        expect(await check([chunk, put()], under)).toBe("app-folder");
        expect(await check([put()], under)).toBe("app-folder");
        expect(await check([put("shop", "drafts/one", "")], under)).toBe("app-folder");
    });
    it("THE SHAPE IS ALL THAT IS SIGNED UNDER THE FILE STORE: its plugin's word is no standing permission for anything else, and only the page's session is asked", async () => {
        const { stores, asked } = await world();
        expect((await checkHostTransaction(packed([chunk, put()]), claims([], under), stores)).ok).toBe(true);
        expect(asked).toEqual(["entered shop"]);
        expect(await check([act("ipfs", "setPath")], under)).toBe("app-folder: a write into an app's folder ends in setAppPath");
    });
    it("needs nothing of this device: Files was never entered as the user in this browser, and the write is still signed; any other action still is not", async () => {
        const entered = { shop: "alice", ipfs: undefined };
        expect(await check([chunk, put()], under, { entered })).toBe("app-folder");
        expect(await check([act("ipfs", "setPath")], under, { entered })).toMatch(/^app-folder: /);
        expect(await check([put("home")], under, { entered })).toMatch(/^app-folder: a page of shop writes shop's own folder, not another app's/);
    });
    it("refused: A PAGE NAMING ANOTHER APP's folder", async () => {
        const rx = /^app-folder: a page of shop writes shop's own folder, not another app's$/;
        expect(await check([chunk, put("home")], under)).toMatch(rx);
        expect(await check([put("ipfs")], under)).toMatch(rx);
    });
    it("refused: any other action of the file store (the user's own files are not an app's to change), in any place", async () => {
        const rx = /^app-folder: /;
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
        expect(await check([act("tokens", "setAppPath", packSetAppPath({ app: n("shop"), path: "a", id: ID }))], { under: "tokens" })).toBe("standing");
        // (Under another service's name it is that service's own action, on its own plugin's word: STANDING, as any.)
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
        expect(await check([chunk, put("home")], { ...under, shell: "home" }, { entered: { home: "alice" } })).toMatch(/^app-folder: a page of shop writes shop's own folder, not another app's$/);
    });
    it("fuel leads it as it leads any transaction, and no evidence rides on it", async () => {
        expect(await check([...fuel(), chunk, put()], { ...under, fuel: 2 })).toBe("app-folder");
        expect(await check([chunk, put()], { ...under, evidence: [{ verifyService: "verify-eth", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "shop" }] })).toMatch(/evidence/);
    });
    it("THE CONDITIONAL WRITE (setAppPathIf: refused by the chain where the file changed since it was read) is the same write, held to the same shape", async () => {
        const putIf = (app = "shop", path = "settings.dat", id = ID, was: string | null = ID) => act("ipfs", "setAppPathIf", packSetAppPathIf({ app: n(app), path, id, was }));
        // Signed: with the bytes or alone, saying an id or that nothing was there.
        expect(await check([chunk, putIf()], under)).toBe("app-folder");
        expect(await check([putIf()], under)).toBe("app-folder");
        expect(await check([chunk, putIf("shop", "settings.dat", ID, null)], under)).toBe("app-folder");
        // Refused: another app's folder; any other action beside it; two writes; more bytes than one write stores.
        expect(await check([chunk, putIf("home")], under)).toMatch(/^app-folder: a page of shop writes shop's own folder, not another app's$/);
        expect(await check([putIf("ipfs")], under)).toMatch(/^app-folder: a page of shop writes shop's own folder, not another app's$/);
        const rx = /^app-folder: /;
        expect(await check([act("ipfs", "setPath"), putIf()], under)).toMatch(rx);
        expect(await check([act("ipfs", "setPathIf")], under)).toMatch(rx);
        expect(await check([putIf(), act("ipfs", "unpin")], under)).toMatch(rx);
        expect(await check([putIf(), putIf()], under)).toMatch(rx);
        expect(await check([put(), putIf()], under)).toMatch(rx);
        expect(await check([chunk, chunk, putIf()], under)).toMatch(rx);
        // Arguments that are not exactly setAppPathIf's: cut bytes, and its own under the other form's name.
        const good = packSetAppPathIf({ app: n("shop"), path: "a", id: ID, was: ID });
        expect(await check([act("ipfs", "setAppPath", good)], under)).toMatch(rx);
        expect(await check([act("ipfs", "setAppPathIf", good.slice(0, good.length - 60))], under)).toMatch(rx);
        expect(await check([act("ipfs", "setAppPathIf", Uint8Array.of(1, 2, 3))], under)).toMatch(rx);
        expect(setAppPathIfOf(good)).toEqual({ app: n("shop"), path: "a", id: ID, was: ID });
        expect(setAppPathIfOf(packSetAppPathIf({ app: n("shop"), path: "a", id: ID, was: null }))).toEqual({ app: n("shop"), path: "a", id: ID, was: null });
        // Not under the file store, and never from the terminal page: as the other form.
        expect(await check([putIf()], {})).toMatch(/an action of another service is not signed for a page of shop unasked/);
        expect(await check([putIf()], { ...under, shell: "cli" })).toMatch(/a standing permission is not used from the terminal page/);
        // The page's app entered as nobody.
        expect(await check([putIf()], under, { entered: { ipfs: "alice" } })).toMatch(/not-signed-in: shop/);
    });
    it("THE BYTES THE FILES PLUGIN REALLY PACKS for setAppPathIf (Rust-made: set-app-path-if.vectors.json) are read to their values and signed, with `was` an id and with none", async () => {
        // Not bytes this codec packed: the plugin's own (packages/user/Ipfs/client-plugin/src/apps.rs, set_app_path_if_args), which its test holds the file to.
        expect(writeIf.some.hex).not.toBe(writeIf.none.hex);
        for (const vector of [writeIf.some, writeIf.none]) {
            const data = fromHex(vector.hex);
            expect(setAppPathIfOf(data), `was ${vector.was}`).toEqual({ app: n(writeIf.app), path: writeIf.path, id: writeIf.id, was: vector.was });
            expect(await check([chunk, act("ipfs", "setAppPathIf", data)], under), `was ${vector.was}`).toBe("app-folder");
            expect(await check([act("ipfs", "setAppPathIf", data)], under), `was ${vector.was}`).toBe("app-folder");
            // And what this codec packs for the same values is the same bytes.
            expect(Array.from(packSetAppPathIf({ app: n(writeIf.app), path: writeIf.path, id: writeIf.id, was: vector.was })), `was ${vector.was}`).toEqual(Array.from(data));
        }
        expect(writeIf.app).toBe("shop");
        expect(writeIf.some.was).not.toBeNull();
        expect(writeIf.none.was).toBeNull();
    });
    it("the service's action is named as this check names it (setAppPath, putChunks in the file store's source)", () => {
        const source = readFileSync(new URL("../../../../Ipfs/service/src/lib.rs", import.meta.url), "utf8");
        expect(source).toMatch(/fn setAppPath\(app: AccountNumber, path: String, id: String\)/);
        expect(source).toMatch(/fn putChunks\(chunks: Vec<ChunkIn>, tier: u8\)/);
        expect(source).toMatch(/#\[psibase::service\(name = "ipfs"/);
    });
});

describe("A WRITE INTO THE APP'S FOLDER WITH THE APP'S OWN ACTIONS: the file store's plugin joined the app's own transaction", () => {
    const ID = "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku";
    const put = (app = "shop", path = "settings.dat", id = ID) => act("ipfs", "setAppPath", packSetAppPath({ app: n(app), path, id }));
    const chunk = act("ipfs", "putChunks", Uint8Array.of(9, 9, 9));
    const mine = act("shop", "save");
    const files = { joined: [{ service: "ipfs", how: "standing" }] };
    const SHAPE = "app-folder-own";
    it("is signed: the file's bytes, setAppPath, then the app's own action or several; without bytes; a removal", async () => {
        expect(await check([chunk, put(), mine], files)).toBe(SHAPE);
        expect(await check([chunk, put(), mine, act("shop", "index")], files)).toBe(SHAPE);
        expect(await check([put(), mine], files)).toBe(SHAPE);
        expect(await check([put("shop", "drafts/one", ""), mine], files)).toBe(SHAPE);
    });
    it("answers exactly the actions that may be signed, and no evidence", async () => {
        const { stores } = await world();
        const actions = [chunk, put(), mine];
        const result = await checkHostTransaction(packed(actions), claims(actions, files), stores);
        expect(result.ok && result.checked).toEqual({ branch: SHAPE, actions: actionsOf(packed(actions)), evidence: [] });
    });
    it("needs nothing of the file store on this device: only the page's session is asked, and who Files is entered as is no part of it", async () => {
        const { stores, asked } = await world({ entered: { shop: "alice" } });
        expect((await checkHostTransaction(packed([chunk, put(), mine]), claims([], files), stores)).ok).toBe(true);
        expect(asked).toEqual(["entered shop"]);
        expect(await check([put(), mine], files, { entered: { shop: "alice", ipfs: "bob" } })).toBe(SHAPE);
        expect(await check([put(), mine], files, { entered: { shop: "bob", ipfs: "alice" } })).toMatch(/^not-signed-in: shop/);
    });
    it("refused: TWO WRITES, or more bytes than one write stores", async () => {
        const rx = /^app-folder: a write into an app's folder is at most 1 putChunks and one setAppPath$/;
        expect(await check([put(), put("shop", "other.dat"), mine], files)).toBe("app-folder: before setAppPath a write into an app's folder only stores the file's bytes");
        expect(await check([chunk, put(), chunk, put("shop", "other.dat"), mine], files)).toMatch(rx);
        expect(await check([chunk, chunk, put(), mine], files)).toMatch(rx);
    });
    it("refused: THE FOLDER OF ANOTHER APP", async () => {
        const rx = /^app-folder: a page of shop writes shop's own folder, not another app's$/;
        expect(await check([chunk, put("home"), mine], files)).toMatch(rx);
        expect(await check([put("ipfs"), mine], files)).toMatch(rx);
    });
    it("refused: AN ACTION OF A THIRD SERVICE after the write, among the app's own or in their place", async () => {
        const rx = /^app-folder: after the write only shop's own actions follow$/;
        expect(await check([chunk, put(), mine, act("tokens", "transfer")], files)).toMatch(rx);
        expect(await check([put(), act("tokens", "transfer"), mine], files)).toMatch(rx);
        expect(await check([put(), act("tokens", "transfer")], files)).toMatch(rx);
        // Not by naming the third service as joined too: the file store's write rides the app's own actions only.
        expect(await check([put(), mine, act("tokens", "transfer")], { joined: [...files.joined, { service: "tokens", how: "once" }] })).toBe(
            "app-folder: a write into an app's folder rides the page's own app's actions, and no other app's",
        );
        expect(await check([put(), mine, act("tokens", "transfer")], { joined: [{ service: "tokens", how: "once" }, ...files.joined] })).toMatch(/^app-folder: a write into an app's folder rides/);
    });
    it("refused: A SECOND JOINED SERVICE THAT HAS NO ACTION OF ITS OWN (the file store is the ONE joined service: the actions alone would be signed)", async () => {
        const { stores } = await world();
        const actions = [put(), mine];
        for (const how of ["once", "standing"]) {
            for (const joined of [
                [...files.joined, { service: "tokens", how }],
                [{ service: "tokens", how }, ...files.joined],
            ]) {
                // (Refused, whatever the words: nothing is answered that may be signed.)
                const result = await checkHostTransaction(packed(actions), claims(actions, { joined }), stores);
                expect(result.ok, JSON.stringify(joined)).toBe(false);
                expect(await check(actions, { joined }), JSON.stringify(joined)).toBe("app-folder: a write into an app's folder rides the page's own app's actions, and no other app's");
            }
        }
        // (The same actions with the file store alone: signed. What refuses the above is the second name.)
        expect(await check(actions, files)).toBe(SHAPE);
    });
    it("refused: THE WRITE AFTER THE APP'S ACTIONS, or between them", async () => {
        expect(await check([mine, chunk, put()], files)).toBe("app-folder: the write into the app's folder comes first");
        expect(await check([mine, put(), mine], files)).toBe("app-folder: the write into the app's folder comes first");
        expect(await check([put(), mine, put("shop", "other.dat")], files)).toMatch(/^app-folder: the write into the app's folder comes first, once/);
    });
    it("refused: FROM ANOTHER APP'S PAGE (the folder and the actions are the page's own app's)", async () => {
        const at = { ...files, page: "chat", opener: "chat" };
        expect(await check([put(), mine], at)).toMatch(/^app-folder: a page of chat writes chat's own folder, not another app's$/);
        expect(await check([put("chat"), mine], at)).toMatch(/^app-folder: after the write only chat's own actions follow$/);
        expect(await check([put("chat"), act("chat", "post")], at)).toBe(SHAPE);
        // The file store's own page: it is not a joined service there.
        expect(await check([put("ipfs"), act("ipfs", "setPath")], { ...files, page: "ipfs", opener: "ipfs" })).toMatch(/ipfs's own actions are its own page's/);
    });
    it("refused: ANY OTHER ACTION OF THE FILE STORE beside setAppPath, in any place", async () => {
        const rx = /^app-folder: /;
        for (const method of ["setPath", "unpin", "grant", "revoke", "mkdir", "mv", "cp", "putFolder", "setDefault", "mkNode", "unhold"]) {
            expect(await check([act("ipfs", method), put(), mine], files), method).toMatch(rx);
            expect(await check([put(), act("ipfs", method), mine], files), method).toMatch(rx);
            expect(await check([put(), mine, act("ipfs", method)], files), method).toMatch(rx);
            expect(await check([act("ipfs", method), mine], files), method).toMatch(rx);
        }
        expect(await check([chunk, mine], files)).toMatch(/^app-folder: a write into an app's folder ends in setAppPath$/);
        expect(await check([act("ipfs", "setAppPath", Uint8Array.of(1, 2, 3)), mine], files)).toMatch(/^app-folder: setAppPath's arguments/);
    });
    it("THE SHAPE IS ALL THAT THE FILE STORE'S `standing` SIGNS, also where Files is entered as the user; the write alone is the other shape's", async () => {
        const entered = { shop: "alice", ipfs: "alice" };
        expect(await check([act("ipfs", "grant"), mine], files, { entered })).toMatch(/^app-folder: /);
        expect(await check([put(), put("shop", "other.dat"), mine], files, { entered })).toMatch(/^app-folder: /);
        expect(await check([chunk, put()], files, { entered })).toBe("app-folder: the write is followed by an action of shop's own");
    });
    it("a joined `once` of the file store is JOINED as it was: its plugin's word and its session", async () => {
        const once = { joined: [{ service: "ipfs", how: "once" }] };
        expect(await check([put(), mine], once)).toBe("joined");
        expect(await check([put(), mine], once, { entered: { shop: "alice" } })).toMatch(/^not-signed-in: ipfs, whose plugin allowed its action/);
    });
    it("the app's own actions are judged as OWN judges them: a service whose front is the page's app is its own", async () => {
        const at = { ...files, page: "accounts", opener: "accounts" };
        expect(await check([put("accounts"), act("accounts", "setAuthServ"), act("setcode", "setCode")], at)).toBe(SHAPE);
        expect(await check([put(), mine, act("setcode", "setCode")], files)).toMatch(/^app-folder: after the write only shop's own actions follow$/);
    });
    it("refused, not resolved: with `under`, to be confirmed, or without the file store's word", async () => {
        expect(await check([put(), mine], { ...files, under: "ipfs" })).toMatch(/one of them/);
        expect(await check([put(), mine], { ...files, confirm: true })).toMatch(/one of them/);
        expect(await check([put(), mine], {})).toMatch(/an action of another service is not signed for a page of shop unasked/);
        expect(await check([put(), mine], { under: "ipfs", opener: "ipfs" })).toMatch(/an action of another service is not signed under a standing permission of ipfs/);
    });
    it("never from the terminal page; in the dock it is the app's page's, under the dock's session", async () => {
        const rx = /sent from the app's own page, not from the terminal page/;
        expect(await check([put(), mine], { ...files, shell: "cli" }, { entered: { cli: "alice" } })).toMatch(rx);
        expect(await check([put(), mine], { ...files, shell: "home", terminal: true }, { entered: { home: "alice" } })).toMatch(rx);
        expect(await check([chunk, put(), mine], { ...files, shell: "home" }, { entered: { home: "alice" } })).toBe(SHAPE);
        expect(await check([chunk, put("home"), mine], { ...files, shell: "home" }, { entered: { home: "alice" } })).toMatch(/^app-folder: a page of shop writes shop's own folder/);
    });
    it("fuel leads it and a publication ends it as for any transaction, each held to its shape; no evidence rides on it", async () => {
        expect(await check([...fuel(), chunk, put(), mine], { ...files, fuel: 2 })).toBe(SHAPE);
        expect(await check([...fuel({ amount: 5000n }), chunk, put(), mine], { ...files, fuel: 2 })).toMatch(/^fuel: /);
        expect(await check([chunk, put(), mine, pubAccount(), pubKey()], files)).toBe(SHAPE);
        expect(await check([chunk, put(), mine, pubKey("home")], files)).toMatch(/^publication: /);
        // (A publication is not the app's own action: the write alone before it is still not this shape.)
        expect(await check([chunk, put(), pubKey()], files)).toBe("app-folder: the write is followed by an action of shop's own");
        expect(await check([put(), mine], { ...files, evidence: [{ verifyService: "verify-eth", claim: Uint8Array.of(1), proof: Uint8Array.of(2), by: "shop" }] })).toBe(
            "evidence: a transaction with evidence does not carry a write into an app's folder",
        );
    });
});

describe("JOINED: a transaction several apps' plugins built, each other app's plugin saying the user allowed its action", () => {
    // The bridge's page: the bridge's own action, and the wallet's transfer that the wallet's plugin added and allowed.
    const both = [act("shop", "order"), act("tokens", "transfer")];
    const once = [{ service: "tokens", how: "once" }];
    const standing = [{ service: "tokens", how: "standing" }];
    it("signed: the page's own action and the wallet's, allowed once on the wallet's word", async () => {
        expect(await check(both, { joined: once })).toBe("joined");
        // In any order, and with only the other app's action.
        expect(await check([act("tokens", "transfer"), act("shop", "order")], { joined: once })).toBe("joined");
        expect(await check([act("tokens", "transfer")], { joined: once })).toBe("joined");
        // Two other apps, each by its own plugin's word.
        expect(await check([...both, act("nft", "debit")], { joined: [...once, { service: "nft", how: "once" }] })).toBe("joined");
    });
    it("asks the key store for the page's session and for each joined service's, and nothing else, for `once` and for `standing` alike", async () => {
        for (const joined of [once, standing]) {
            const { stores, asked } = await world();
            const result = await checkHostTransaction(packed(both), claims(both, { joined }), stores);
            expect(result.ok).toBe(true);
            expect(asked).toEqual(["entered shop", "entered tokens"]);
        }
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
    it("refused: an account-control service's action, whoever's word it has; all of them but the one that may join", async () => {
        for (const service of ["auth-sig", "auth-any", "auth-delg", "staged-tx", "packages", "transact"]) {
            expect(denied(service)).toBe(true);
            for (const how of ["once", "standing"])
                expect(await check([act("shop"), act(service, "setKey")], { joined: [{ service, how }] }), service).toMatch(
                    new RegExp(`an action of ${service} is sent from its own page only, never from another app's`),
                );
        }
        expect([...JOINABLE_GUARDED]).toEqual(["accounts"]);
    });
    describe("ACCOUNTS MAY JOIN another app's page (the app store asks accounts to set code), with its own actions and those it fronts", () => {
        const at = { page: "app-store", opener: "app-store" };
        const deploy = act("setcode", "setCode");
        const once = [{ service: "accounts", how: "once" }];
        const standing = [{ service: "accounts", how: "standing" }];
        it("signed, allowed once on accounts' plugin's word: a setcode action, alone, beside the page's own, beside accounts' own", async () => {
            expect(await check([deploy], { ...at, joined: once })).toBe("joined");
            expect(await check([act("app-store", "publish"), deploy], { ...at, joined: once })).toBe("joined");
            expect(await check([act("app-store", "publish"), act("accounts", "newAccount"), deploy], { ...at, joined: once })).toBe("joined");
            expect(await check([act("accounts", "newAccount")], { ...at, joined: once })).toBe("joined");
            // In the dock, under the dock's session.
            expect(await check([act("app-store", "publish"), deploy], { ...at, joined: once, shell: "home" }, { entered: { home: "alice" } })).toBe("joined");
        });
        it("signed, allowed `standing` on accounts' plugin's word (its own row of the apps the person always trusts), as `once` is", async () => {
            expect(await check([deploy], { ...at, joined: standing })).toBe("joined");
            expect(await check([act("app-store", "publish"), act("accounts", "newAccount"), deploy], { ...at, joined: standing })).toBe("joined");
        });
        it("accounts is entered as the user, as any joined service is", async () => {
            expect(await check([deploy], { ...at, joined: once }, { entered: { "app-store": "alice" } })).toMatch(/^not-signed-in: accounts, whose plugin allowed its action, is not entered as alice/);
        });
        it("refused: `setcode` NAMED as the joined service (it has no plugin that could have joined), whatever else is said", async () => {
            const rx = /^setcode has no client plugin of its own: the plugin of accounts builds its actions, and it is accounts that joins$/;
            expect(await check([act("app-store", "publish"), deploy], { ...at, joined: [{ service: "setcode", how: "once" }] })).toMatch(rx);
            expect(await check([deploy], { ...at, joined: [{ service: "setcode", how: "standing" }] })).toMatch(rx);
            expect(await check([act("accounts", "newAccount"), deploy], { ...at, joined: [...once, { service: "setcode", how: "once" }] })).toMatch(rx);
        });
        it("refused: a setcode action with NOBODY's word, or with another joined service's and not accounts'", async () => {
            expect(await check([act("app-store", "publish"), deploy], at)).toMatch(/an action of another service is not signed for a page of app-store unasked/);
            expect(await check([act("tokens", "transfer"), deploy], { ...at, joined: [{ service: "tokens", how: "once" }] })).toMatch(/neither app-store nor one whose plugin said the user allowed it/);
        });
        it("refused: accounts said to have joined, and no action is its or its fronted service's", async () => {
            expect(await check([act("app-store", "publish")], { ...at, joined: once })).toMatch(/accounts is said to have joined, and no action is its/);
        });
        it("refused still: accounts named by `under` (nothing is signed under a guarded service, though it may join), and by confirmation", async () => {
            expect(await check([deploy], { ...at, under: "accounts" })).toBe("an action of accounts is never signed under a standing permission");
            expect(await check([act("accounts", "newAccount")], { ...at, under: "accounts" })).toBe("an action of accounts is never signed under a standing permission");
            expect(await check([deploy], { ...at, confirm: true })).toMatch(/^declined: this needs your confirmation/);
            // And never from the terminal page.
            expect(await check([deploy], { ...at, joined: once, shell: "cli" }, { entered: { cli: "alice" } })).toMatch(/not from the terminal page/);
        });
    });
    it("refused: the joined service is not entered as the user in this browser (nobody, or another account)", async () => {
        const rx = /^not-signed-in: tokens, whose plugin allowed its action, is not entered as alice/;
        expect(await check(both, { joined: once }, { entered: { shop: "alice" } })).toMatch(rx);
        expect(await check(both, { joined: once }, { entered: { shop: "alice", tokens: "bob" } })).toMatch(rx);
        // And the page's own session, as ever.
        expect(await check(both, { joined: once }, { entered: { tokens: "alice" } })).toMatch(/^not-signed-in: shop is not entered as alice/);
    });
    it("`standing` is signed on the owning plugin's word, as `once` is; the joined service's session is still needed", async () => {
        expect(await check(both, { joined: standing })).toBe("joined");
        expect(await check(both, { joined: standing }, { entered: { shop: "alice" } })).toMatch(/^not-signed-in: tokens, whose plugin allowed its action, is not entered as alice/);
    });
    it("refused, not resolved: `joined` with confirm true, and with `under`", async () => {
        const rx = /allowed by the plugins that built it, or to be confirmed, or under a standing permission: one of them/;
        expect(await check(both, { joined: once, confirm: true })).toMatch(rx);
        expect(await check(both, { joined: once, under: "tokens" })).toMatch(rx);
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
    it("refused, not resolved: `under` with confirm true", async () => {
        expect(await check([act("tokens")], { confirm: true, under: "tokens" })).toMatch(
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
        expect(await check([...fuel(), act("tokens", "transfer")], { fuel: 2, under: "tokens" })).toBe("standing");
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
        expect(Object.keys(claims([])).sort()).toEqual(["confirm", "fuel", "opener", "page", "under", "user"]);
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
        expect(await shaped(fuel({ to: { ...refill().to, tag: 0x0011223344556677n } }))).toMatch(/not to the user's own fuel/);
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
        expect(await check([...fuel(), act("symbol")], { fuel: 2, under: "tokens" })).toMatch(/another service is not signed under a standing permission of tokens/);
        expect(await check([...fuel(), act("tokens")], { fuel: 2, under: "tokens" }, { entered: { shop: "alice" } })).toMatch(/^not-signed-in: tokens, which keeps the permission/);
    });
});

describe("THE PUBLICATION SUFFIX: the user's keys, published by the host at the end of a transaction the user is making", () => {
    const own = [act("shop", "buy")];
    it("the arguments are the service's, byte for byte (the same two texts are in key-roots' own chain test)", () => {
        expect(toHex(packPublishAccount(Uint8Array.from({ length: 65 }, () => 0x11)))).toBe(PACKED_ACCOUNT);
        expect(toHex(packPublishAppKey(n("shop"), KEY_PLAIN, Uint8Array.from({ length: 33 }, () => 0x22)))).toBe(PACKED_PLAIN);
        expect(toHex(packPublishAppKey(n("shop"), KEY_EXTENDED, Uint8Array.from({ length: 65 }, () => 0x33)))).toBe(PACKED_EXTENDED);
    });
    it("is signed after the page's own actions: the app's key, the account's first-contact key before it, or that one alone; a plain key or an extended one", async () => {
        expect(await check([...own, pubKey()])).toBe("own");
        expect(await check([...own, pubKey("shop", KEY_EXTENDED)])).toBe("own");
        expect(await check([...own, pubAccount(), pubKey()])).toBe("own");
        expect(await check([...own, pubAccount()])).toBe("own");
        expect(await check([...own, act("shop", "ship"), pubAccount(), pubKey("shop", KEY_EXTENDED)])).toBe("own");
    });
    it("every branch keeps its rule for what the plugins built: standing, joined, an app's folder, fuel before it, evidence", async () => {
        expect(await check([act("tokens", "transfer"), pubAccount(), pubKey()], { under: "tokens", opener: "tokens" })).toBe("standing");
        expect(await check([act("tokens", "transfer"), pubKey()], { under: "tokens", opener: "tokens" }, { entered: { shop: "alice" } })).toMatch(/^not-signed-in: tokens, which keeps the permission/);
        expect(await check([act("shop", "order"), act("tokens", "transfer"), pubKey()], { joined: [{ service: "tokens", how: "once" }] })).toBe("joined");
        expect(await check([act("shop", "order"), act("symbol", "buy"), pubKey()], { joined: [{ service: "tokens", how: "once" }] })).toMatch(/said to have joined, and no action is its|neither shop nor one whose plugin/);
        const put = act("ipfs", "setAppPath", packSetAppPath({ app: n("shop"), path: "settings.dat", id: "" }));
        expect(await check([put, pubAccount(), pubKey()], { under: "ipfs", opener: "ipfs" })).toBe("app-folder");
        // The folder's own shape is read without the suffix, and is still held: its LAST is setAppPath.
        expect(await check([put, act("ipfs", "putChunks"), pubKey()], { under: "ipfs", opener: "ipfs" })).not.toBe("app-folder");
        expect(await check([...fuel(), ...own, pubAccount(), pubKey()], { fuel: 2 })).toBe("own");
        expect(await check([...fuel({ amount: 5000n }), ...own, pubKey()], { fuel: 2 })).toMatch(/^fuel: /);
        // Another service's action is as refused as it was.
        expect(await check([...own, act("tokens", "transfer"), pubKey()])).toMatch(/another service is not signed for a page of shop unasked/);
    });
    it("what was checked is the WHOLE list, the suffix too: a transaction without it, or with another, is not the one", async () => {
        const actions = [...own, pubAccount(), pubKey()];
        const { stores } = await world();
        const result = await checkHostTransaction(packed(actions), claims(actions), stores);
        if (!result.ok) throw new Error(result.why);
        expect(result.checked.actions).toEqual(actionsOf(packed(actions)));
        expect(sameActions(packed(actions), result.checked)).toBe(true);
        expect(sameActions(packed(own), result.checked)).toBe(false);
        expect(sameActions(packed([...own, pubAccount(), pubKey("shop", KEY_EXTENDED)]), result.checked)).toBe(false);
    });
    it("THE VAULT IS ASKED LAST: a transaction its branch refuses anyway asks it nothing", async () => {
        const refusedFirst: [Act[], Partial<Claims>][] = [
            [[...own, act("tokens", "transfer"), pubKey()], {}],
            [[act("symbol", "buy"), pubKey()], { under: "tokens", opener: "tokens" }],
            [[act("shop", "order"), act("symbol", "buy"), pubKey()], { joined: [{ service: "tokens", how: "once" }] }],
            [[...own, pubKey()], { shell: "cli" }],
            [[...own, pubKey()], { confirm: true }],
        ];
        for (const [actions, change] of refusedFirst) {
            const { stores, asked } = await world();
            expect((await checkHostTransaction(packed(actions), claims(actions, change), stores)).ok).toBe(false);
            expect(asked.filter((a) => a.startsWith("ownKeys"))).toEqual([]);
        }
    });
    it("the walk by NAMES (the supervisor's, before its rounds) is the walk by numbers", () => {
        const lists: Act[][] = [own, [...own, pubKey()], [...own, pubAccount(), pubKey()], [pubKey(), ...own], [...own, act("key-roots", "removeAppKey")], [act("shop", "publishAppKey")], [pubAccount()]];
        for (const list of lists) for (const page of ["shop", "key-roots"]) expect(publicationSuffixOf(list, page)).toBe(publicationSuffix(actionsOf(packed(list)), page));
        expect(publicationSuffixOf([...own, pubAccount(), pubKey()], "shop")).toBe(2);
        expect(publicationSuffixOf([...own, { service: "Key-Roots", method: "publishAppKey" }], "shop")).toBe(0);
    });
    it("the vault is asked once, for the user and the page's app, and only when there is a suffix", async () => {
        const first = await world();
        expect((await checkHostTransaction(packed(own), claims(own), first.stores)).ok).toBe(true);
        expect(first.asked.filter((a) => a.startsWith("ownKeys"))).toEqual([]);
        const second = await world();
        const actions = [...own, pubAccount(), pubKey()];
        expect((await checkHostTransaction(packed(actions), claims(actions), second.stores)).ok).toBe(true);
        expect(second.asked.filter((a) => a.startsWith("ownKeys"))).toEqual(["ownKeys alice shop"]);
    });
    it("refused: ALONE. A publication rides a transaction the user is making, with fuel before it or not", async () => {
        const rx = /a publication rides a transaction the user is making: it is not sent alone/;
        expect(await check([pubKey()])).toMatch(rx);
        expect(await check([pubAccount(), pubKey()])).toMatch(rx);
        expect(await check([pubAccount()])).toMatch(rx);
        expect(await check([...fuel(), pubAccount(), pubKey()], { fuel: 2 })).toMatch(rx);
    });
    it("refused: to be confirmed (as everything is), and from the terminal page; from the dock it is the app's page's", async () => {
        expect(await check([...own, pubKey()], { confirm: true })).toMatch(/^declined: this needs your confirmation/);
        expect(await check([...own, pubKey()], { shell: "cli" })).toMatch(/a publication is not sent from the terminal page/);
        expect(await check([...own, pubKey()], { shell: "home", terminal: true })).toMatch(/a publication is not sent from the terminal page/);
        expect(await check([...own, pubAccount(), pubKey()], { shell: "home" }, { entered: { home: "alice" } })).toBe("own");
    });
    it("refused: ANOTHER APP'S ROW. The key is the page's app's, in the action's `app` and in the key itself", async () => {
        const rx = /^publication: the key in the publication is not your key in shop as your vault makes it/;
        // The user's true key in another app, published as that app's: not from a page of shop.
        expect(await check([...own, pubKey("chat")])).toMatch(rx);
        expect(await check([...own, pubKey("chat", KEY_EXTENDED)])).toMatch(rx);
        // The page's app named, with the key of another app; another app named, with the page's app's key.
        expect(await check([...own, act("key-roots", "publishAppKey", packPublishAppKey(n("shop"), KEY_PLAIN, plainOf("alice", "chat")))])).toMatch(rx);
        expect(await check([...own, act("key-roots", "publishAppKey", packPublishAppKey(n("chat"), KEY_PLAIN, plainOf("alice", "shop")))])).toMatch(rx);
    });
    it("refused: a key under ANOTHER LABEL, another account's key, any key that is not the vault's answer", async () => {
        const rx = /^publication: the key in the publication is not your key in shop/;
        expect(await check([...own, pubKey("shop", KEY_PLAIN, "alice", "mail")])).toMatch(rx);
        expect(await check([...own, pubKey("shop", KEY_EXTENDED, "alice", "mail")])).toMatch(rx);
        expect(await check([...own, pubKey("shop", KEY_PLAIN, "bob")])).toMatch(rx);
        expect(await check([...own, act("key-roots", "publishAppKey", packPublishAppKey(n("shop"), KEY_PLAIN, Uint8Array.from({ length: 33 }, () => 2)))])).toMatch(rx);
        // A plain key's bytes said to be extended, an extended key's said to be plain.
        expect(await check([...own, act("key-roots", "publishAppKey", packPublishAppKey(n("shop"), KEY_EXTENDED, plainOf("alice", "shop")))])).toMatch(rx);
        expect(await check([...own, act("key-roots", "publishAppKey", packPublishAppKey(n("shop"), KEY_PLAIN, extendedOf("alice", "shop")))])).toMatch(rx);
        const first = /^publication: the first-contact key in the publication is not the one your vault makes/;
        expect(await check([...own, pubAccount("bob"), pubKey()])).toMatch(first);
        expect(await check([...own, pubAccount("bob")])).toMatch(first);
        // The vault says no such key (or what is no key): nothing is equal to nothing.
        expect(await check([...own, pubKey()], {}, { ownKeys: () => ({}) })).toMatch(rx);
        expect(await check([...own, pubAccount()], {}, { ownKeys: () => ({}) })).toMatch(first);
        expect(await check([...own, pubKey()], {}, { ownKeys: () => ({ plain: "02", extended: "zz" }) })).toMatch(rx);
    });
    it("refused: ONE BYTE of either action changed, anywhere in it", async () => {
        const [account, key] = [pubAccount(), pubKey()];
        for (let i = 0; i < account.data.length; ++i) {
            const data = Uint8Array.from(account.data);
            data[i] ^= 1;
            expect(await check([...own, { ...account, data }, key])).toMatch(/^publication: the first-contact key/);
        }
        for (let i = 0; i < key.data.length; ++i) {
            const data = Uint8Array.from(key.data);
            data[i] ^= 1;
            expect(await check([...own, account, { ...key, data }])).toMatch(/^publication: the key in the publication/);
        }
        // A byte more, a byte less, nothing.
        expect(await check([...own, { ...key, data: Uint8Array.of(...key.data, 0) }])).toMatch(/^publication: /);
        expect(await check([...own, { ...key, data: key.data.slice(0, -1) }])).toMatch(/^publication: /);
        expect(await check([...own, { ...key, data: new Uint8Array(0) }])).toMatch(/^publication: /);
    });
    it("refused: a SECOND ROW, a key named twice, the WRONG ORDER, more than the three; the vault is not asked for more than three", async () => {
        expect(await check([...own, pubKey(), pubKey("shop", KEY_EXTENDED)])).toMatch(/^publication: a publication names a key once/);
        expect(await check([...own, pubKey(), pubKey()])).toMatch(/^publication: a publication names a key once/);
        expect(await check([...own, pubAccount(), pubAccount()])).toMatch(/^publication: a publication names a key once/);
        expect(await check([...own, pubKey(), pubAccount()])).toMatch(/^publication: a publication is the account's older key roots, then its first-contact key, then an app's key/);
        expect(await check([...own, pubAccount(), pubKey(), pubKey("shop", KEY_EXTENDED)])).toMatch(/^publication: a publication names a key once/);
        const { stores, asked } = await world();
        const many = [...own, pubRoots(), pubAccount(), pubKey(), pubKey("shop", KEY_EXTENDED)];
        expect(await checkHostTransaction(packed(many), claims(many), stores)).toEqual({ ok: false, why: "publication: a publication is at most the account's older key roots, its first-contact key and one key of the page's app" });
        expect(asked.filter((a) => a.startsWith("ownKeys"))).toEqual([]);
    });
    it("refused: an action of key-roots ANYWHERE ELSE, a publish action too, and any other action of key-roots at the end", async () => {
        const rx = /another service is not signed for a page of shop unasked/;
        expect(await check([pubKey(), ...own])).toMatch(rx);
        expect(await check([pubAccount(), ...own, pubKey()])).toMatch(rx);
        expect(await check([...own, pubKey(), act("shop", "ship"), pubKey()])).toMatch(rx);
        expect(await check([...own, act("key-roots", "removeAppKey", Uint8Array.of(1))])).toMatch(rx);
        expect(await check([...own, act("key-roots", "initAccount", Uint8Array.of(1)), pubKey()])).toMatch(rx);
        // `set` ANYWHERE BUT THE END is another service's action as it always was, whatever it says (the true roots too).
        expect(await check([pubRoots(), ...own])).toMatch(rx);
        expect(await check([...own, pubRoots(), act("shop", "ship")])).toMatch(rx);
        expect(await check([...own, pubRoots(), act("shop", "ship"), pubAccount()])).toMatch(rx);
        // EVERY OTHER METHOD of key-roots at the end, with or without a publication after it.
        for (const method of ["removeAppKey", "removeAccount", "setRoots", "publish", "init", "set2"]) {
            expect(await check([...own, act("key-roots", method, Uint8Array.of(1))]), method).toMatch(rx);
            expect(await check([...own, act("key-roots", method, pubRoots().data), pubAccount()]), method).toMatch(rx);
        }
    });
    it("THE ACCOUNT'S TWO OLDER KEY ROOTS (`set`): signed as the FIRST action of the suffix, created only, the vault's own two; alone after the page's actions or before the other two", async () => {
        // (Pinned: what this packer makes for a version of 0, the suite 1 and two roots of 65 bytes 0x11 and 0x22. That
        // the SERVICE reads these bytes is shown on a chain, by the walk: KeyNotes e2e key-roots.mjs.)
        expect(toHex(packSetRoots(Uint8Array.from({ length: 65 }, () => 0x11), Uint8Array.from({ length: 65 }, () => 0x22)))).toBe(PACKED_ROOTS);
        expect(await check([...own, pubRoots()])).toBe("own");
        expect(await check([...own, pubRoots(), pubAccount()])).toBe("own");
        expect(await check([...own, pubRoots(), pubKey()])).toBe("own");
        expect(await check([...own, pubRoots(), pubAccount(), pubKey("shop", KEY_EXTENDED)])).toBe("own");
        expect(await check([...fuel(), ...own, pubRoots(), pubAccount(), pubKey()], { fuel: 2 })).toBe("own");
        expect(publicationSuffixOf([...own, pubRoots(), pubAccount(), pubKey()], "shop")).toBe(3);
        // What was checked is the whole list, the roots too.
        const actions = [...own, pubRoots(), pubAccount()];
        const { stores, asked } = await world();
        const result = await checkHostTransaction(packed(actions), claims(actions), stores);
        if (!result.ok) throw new Error(result.why);
        expect(sameActions(packed(actions), result.checked)).toBe(true);
        expect(sameActions(packed([...own, pubAccount()]), result.checked)).toBe(false);
        expect(asked.filter((a) => a.startsWith("ownKeys"))).toEqual(["ownKeys alice shop"]);
    });
    it("`set` refused: ALONE, to be confirmed, from the terminal page, twice, NOT FIRST in the suffix", async () => {
        expect(await check([pubRoots()])).toMatch(/a publication rides a transaction the user is making: it is not sent alone/);
        expect(await check([...fuel(), pubRoots()], { fuel: 2 })).toMatch(/it is not sent alone/);
        expect(await check([...own, pubRoots()], { confirm: true })).toMatch(/^declined: /);
        expect(await check([...own, pubRoots()], { shell: "cli" })).toMatch(/a publication is not sent from the terminal page/);
        expect(await check([...own, pubRoots(), pubRoots()])).toMatch(/^publication: a publication names a key once/);
        const order = /^publication: a publication is the account's older key roots, then its first-contact key, then an app's key/;
        expect(await check([...own, pubAccount(), pubRoots()])).toMatch(order);
        expect(await check([...own, pubKey(), pubRoots()])).toMatch(order);
        expect(await check([...own, pubAccount(), pubRoots(), pubKey()])).toMatch(order);
    });
    it("`set` refused: ANY OTHER `set` than the create-only one of the vault's own two roots. Another version, another suite, other roots, the two swapped, one byte", async () => {
        const rx = /^publication: the key roots in the publication are not the account's two as your vault makes them, published for the first time/;
        const { enc, sig } = rootsOf("alice");
        const args = (expectVersion: number, suite: number, e: Uint8Array, g: Uint8Array) => {
            // (`set`'s arguments with another version or suite: the true packing, with those two bytes changed.)
            const data = packSetRoots(e, g);
            const at = toHex(data).indexOf("0000000001");
            data[at / 2] = expectVersion;
            data[at / 2 + 4] = suite;
            return act("key-roots", "set", data);
        };
        expect(await check([...own, args(0, 1, enc, sig)])).toBe("own");
        // A REPLACEMENT (the version the account has now), which the create-only one never is.
        expect(await check([...own, args(1, 1, enc, sig)])).toMatch(rx);
        expect(await check([...own, args(0, 2, enc, sig)])).toMatch(rx);
        expect(await check([...own, args(0, 1, sig, enc)])).toMatch(rx);
        expect(await check([...own, pubRoots("bob")])).toMatch(rx);
        expect(await check([...own, args(0, 1, enc, rootsOf("bob").sig)])).toMatch(rx);
        const good = pubRoots();
        for (let i = 0; i < good.data.length; ++i) {
            const data = Uint8Array.from(good.data);
            data[i] ^= 1;
            expect(await check([...own, { ...good, data }, pubAccount()]), `byte ${i}`).toMatch(rx);
        }
        expect(await check([...own, { ...good, data: Uint8Array.of(...good.data, 0) }])).toMatch(rx);
        expect(await check([...own, { ...good, data: good.data.slice(0, -1) }])).toMatch(rx);
        expect(await check([...own, act("key-roots", "set", Uint8Array.of(1))])).toMatch(rx);
        expect(await check([...own, act("key-roots", "set", new Uint8Array(0)), pubAccount(), pubKey()])).toMatch(rx);
        // THE VAULT SAYS NO ROOTS (it makes none for this account), or what is no root: nothing is equal to nothing.
        // The two keys beside it are still said, and a suffix without `set` is still signed.
        const noRoots = (u: string, a: string): OwnKeys => ({ ...vaultKeys(u, a), roots: undefined });
        expect(await check([...own, pubRoots()], {}, { ownKeys: noRoots })).toMatch(rx);
        expect(await check([...own, pubAccount(), pubKey()], {}, { ownKeys: noRoots })).toBe("own");
        expect(await check([...own, pubRoots()], {}, { ownKeys: (u, a) => ({ ...vaultKeys(u, a), roots: { enc: "02", sig: "zz" } }) })).toMatch(rx);
        expect(await check([...own, pubRoots()], {}, { ownKeys: () => ({ unsaid: "locked" }) })).toMatch(/^vault-locked: /);
    });
    it("`set` refused: FOR ANOTHER ACCOUNT. The roots are those of the account the transaction is signed as, asked of the vault for that account and no other", async () => {
        const rx = /^publication: the key roots in the publication are not the account's two/;
        // bob's transaction (every action sent by bob, signed as bob) carrying ALICE'S roots: they would be published as bob's.
        const carried = [...own, pubRoots("alice")];
        const asBob = await world({ entered: { shop: "bob" } });
        const result = await checkHostTransaction(packed(carried, "bob"), claims(carried, { user: "bob" }), asBob.stores);
        expect(result.ok ? "signed" : result.why).toMatch(rx);
        expect(asBob.asked.filter((a) => a.startsWith("ownKeys"))).toEqual(["ownKeys bob shop"]);
        // And with bob's own it is his transaction's.
        const his = [...own, pubRoots("bob")];
        expect((await checkHostTransaction(packed(his, "bob"), claims(his, { user: "bob" }), (await world({ entered: { shop: "bob" } })).stores)).ok).toBe(true);
        // alice's transaction where the `set` alone is SENT BY bob: no action of another sender is signed, the suffix's either.
        const mixed = packTransaction([{ sender: "alice", ...own[0] }, { sender: "bob", ...pubRoots("bob") }]);
        const said = await checkHostTransaction(mixed, claims(his), (await world()).stores);
        expect(said.ok ? "signed" : said.why).toMatch(/an action sent by another account is not signed as alice/);
        // A vault that answers for nobody but its own account (the host's: host.ts, frame.ts, supervisor.ts) refuses it too.
        const onlyAlice = (u: string, a: string) => (u === "alice" ? vaultKeys(u, a) : undefined);
        const refused = await checkHostTransaction(packed(his, "bob"), claims(his, { user: "bob" }), (await world({ entered: { shop: "bob" }, ownKeys: onlyAlice })).stores);
        expect(refused.ok ? "signed" : refused.why).toBe("publication: your vault could not say your keys on this device");
    });
    it("refused: `joined` NAMING key-roots. With the suffix set aside no action is its, and it is an account-control service besides", async () => {
        const named = [{ service: "key-roots", how: "once" }];
        expect(await check([...own, pubKey()], { joined: named })).toMatch(/key-roots is said to have joined, and no action is its/);
        expect(await check([...own, pubAccount(), pubKey()], { joined: named })).toMatch(/key-roots is said to have joined, and no action is its/);
        expect(await check([...own, pubKey()], { joined: [{ service: "key-roots", how: "standing" }] })).toMatch(/key-roots is said to have joined, and no action is its/);
        // With an action of its own that is no publication, it is refused as the account-control service it is.
        expect(await check([...own, act("key-roots", "removeAppKey", Uint8Array.of(1)), pubKey()], { joined: named })).toMatch(/an action of key-roots is sent from its own page only/);
        expect(await check([...own, act("key-roots", "removeAppKey", Uint8Array.of(1))], { joined: named })).toMatch(/an action of key-roots is sent from its own page only/);
        // And never as a standing permission's service.
        expect(await check([pubKey()], { under: "key-roots", opener: "key-roots" })).not.toMatch(/^(own|standing|joined|app-folder)$/);
    });
    it("AN APP'S OWN publish-shaped tail is NOT taken for the host's: actions of the same NAMES in the page's own service are the page's own", async () => {
        // An app whose own service has actions called publishAccount / publishAppKey: they are its own, with any bytes,
        // no vault is asked, and nothing of them is set aside (alone, they are the whole transaction).
        const mine = [act("shop", "publishAccount", Uint8Array.of(9)), act("shop", "publishAppKey", pubKey().data)];
        const { stores, asked } = await world({ ownKeys: () => undefined });
        const result = await checkHostTransaction(packed(mine), claims(mine), stores);
        expect(result.ok && result.checked.branch).toBe("own");
        expect(asked.filter((a) => a.startsWith("ownKeys"))).toEqual([]);
        expect(publicationSuffix(actionsOf(packed(mine)), "shop")).toBe(0);
        expect(publicationSuffix(actionsOf(packed([...mine, pubKey()])), "shop")).toBe(1);
        // The host's suffix after them is still the host's, held to the vault's key.
        expect(await check([...mine, pubKey()])).toBe("own");
        expect(await check([...mine, pubKey("chat")])).toMatch(/^publication: /);
    });
    it("KEY-ROOTS' OWN PAGE has no suffix: its publish actions are its own actions (OWN, whole), alone too, whatever they say", async () => {
        const at = { page: "key-roots", opener: "key-roots" };
        const { stores, asked } = await world({ ownKeys: () => undefined });
        const alone = [pubKey("chat", KEY_PLAIN, "alice", "mail")];
        const result = await checkHostTransaction(packed(alone), claims(alone, at), stores);
        expect(result.ok && result.checked.branch).toBe("own");
        expect(asked.filter((a) => a.startsWith("ownKeys"))).toEqual([]);
        expect(publicationSuffix(actionsOf(packed(alone)), "key-roots")).toBe(0);
        expect(await check([act("key-roots", "removeAppKey", Uint8Array.of(1)), pubAccount(), pubKey("key-roots")], at)).toBe("own");
        // From the dock or the terminal page a page of key-roots is refused, as it was: the one account-control
        // service whose own page the dock does not send for (./publish-roots.ts: its actions are the host's own).
        expect(await check(alone, { ...at, shell: "home" }, { entered: { home: "alice" } })).toMatch(/an action of key-roots is sent from its own page only, not from the dock/);
        expect(await check(alone, { ...at, shell: "cli" }, { entered: { cli: "alice" } })).toMatch(/an action of key-roots is sent from its own page only, not from the terminal page/);
        expect(await check(alone, { ...at, shell: "home", terminal: true }, { entered: { home: "alice" } })).toMatch(/an action of key-roots is sent from its own page only, not from the terminal page/);
    });
    it("refused: THE VAULT COULD NOT SAY (locked, not here), and a place that has no vault to ask; never signed on the sender's word", async () => {
        // ONLY A LOCKED VAULT sends the person to open it.
        expect(await check([...own, pubKey()], {}, { ownKeys: () => ({ unsaid: "locked" }) })).toMatch(/^vault-locked: your vault is locked on this device: open it with your passkey/);
        expect(await check([...own, pubAccount()], {}, { ownKeys: () => ({ unsaid: "locked" }) })).toMatch(/^vault-locked: /);
        // A vault the browser keeps apart, one that is not here, one that did not answer: a plain refusal (unlocking cures none).
        for (const unsaid of ["not-here", "unavailable", "expected-public-key-mismatch"])
            expect(await check([...own, pubAccount(), pubKey()], {}, { ownKeys: () => ({ unsaid }) })).toBe("publication: your vault could not say your keys on this device");
        expect(await check([...own, pubKey()], {}, { ownKeys: () => undefined })).toBe("publication: your vault could not say your keys on this device");
        // Keys said beside a refusal are not used.
        expect(await check([...own, pubKey()], {}, { ownKeys: (u, a) => ({ ...vaultKeys(u, a), unsaid: "not-here" }) })).toMatch(/^publication: your vault could not say/);
        expect(await check([...own, pubKey()], {}, { ownKeys: "none" })).toBe("publication: the vault cannot be asked here which keys are the user's");
        // The same transaction without the suffix needs no vault.
        expect(await check(own, {}, { ownKeys: "none" })).toBe("own");
    });
    it("refused as ever: the page's app is entered as another account, and an action sent by another", async () => {
        expect(await check([...own, pubKey()], {}, { entered: { shop: "bob" } })).toMatch(/^not-signed-in: shop is not entered as alice/);
        const { stores } = await world();
        const result = await checkHostTransaction(packTransaction([{ sender: "alice", ...own[0] }, { sender: "bob", ...pubKey("shop", KEY_PLAIN, "bob") }]), claims(own), stores);
        expect(result).toEqual({ ok: false, why: "an action sent by another account is not signed as alice" });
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
        const checked = await checkSubmit(tx, "shop", "alice", stores);
        expect(checked.branch).toBe("own");
        expect(checked.actions.every((a) => a.sender === n("alice"))).toBe(true);
        await expect(checkSubmit({ ...tx, actions: [act("tokens")] }, "shop", "alice", stores)).rejects.toThrow(/^host: an action of another service/);
        await expect(checkSubmit({ ...tx, confirm: true }, "shop", "alice", stores)).rejects.toThrow(/^declined: /);
        await expect(checkSubmit({ ...tx, actions: [act("Not An App")] }, "shop", "alice", stores)).rejects.toThrow(/^host: the transaction cannot be packed/);
        // The fuel prefix is what leads the list the broker handed out.
        const fuelled = { ...tx, actions: [...fuel(), act("shop")], fuel: 2 };
        expect((await checkSubmit(fuelled, "shop", "alice", stores)).actions).toHaveLength(3);
    });
});

describe("the auto-fill setting is the DEVICE'S, and its level an INTEGER of the smallest unit (`readAutoFill`)", () => {
    // The plugin's own row (its test `the_devices_row_is_these_bytes_under_this_key`): on, below 35%, up to 405000 units.
    const ROW = "13000123082e0600000000007bf2ec40a2010000";
    const OFF = "13000023082e0600000000007bf2ec40a2010000";
    /** The same row with no level of the user's own (top_up 0): on, below 35%, up to the first fuel. */
    const NO_LEVEL = "1300012300000000000000007bf2ec40a2010000";
    /** The account's oldest entry of its fuel address: a transfer INTO it. `to`: what the address it went to differs in. */
    const first = (fields: Record<string, unknown> = {}, to: Record<string, unknown> = {}) => ({
        data: { history: { edges: [{ node: { transfer: { tokenId: 1, to: { trustee: "vserver", beneficiary: "alice", kind: 31, tag: "0", ...to }, amount: "1000000", ...fields } } }] } },
    });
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
            'tokens query { history(user: "alice", tokenId: 1, first: 100) { edges { node { transfer { tokenId to amount } } } } }',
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
    it("THE FIRST FUEL IS THE FIRST ENTRY OF THE PAGE THAT IS INTO THE FUEL: other movements of the token before it, and a later purchase after it, are not it", async () => {
        const into = (amount: string, to: Record<string, unknown> = {}) => ({ node: { transfer: { tokenId: 1, to: { trustee: "vserver", beneficiary: "alice", kind: 31, tag: "0", ...to }, amount } } });
        const page = {
            data: { history: { edges: [into("5", { trustee: "alice", kind: 0 }), { node: { transfer: null } }, into("1000000"), into("77")] } },
        };
        expect(await readAutoFill("alice", node({ first: page }).ask, kept(null))).toEqual({ ok: true, setting: { token: 1, capacity: 1000000n, thresholdPercent: 20 } });
    });
    it("finds the first fuel of an account whose name is hashed: the history names it by the text of its number, and accounts are compared by number", async () => {
        const hashed = hashedText(encodeAccountName("tkbznonku"));
        expect(hashed).toMatch(/^#/);
        const read = await readAutoFill("tkbznonku", node({ first: first({}, { beneficiary: hashed }) }).ask, kept(null));
        expect(read).toEqual({ ok: true, setting: { token: 1, capacity: 1000000n, thresholdPercent: 20 } });
        // Another account's fuel, under either text, is not this one's.
        const other = await readAutoFill("alice", node({ first: first({}, { beneficiary: hashed }) }).ask, kept(null));
        expect(!other.ok && other.why).toMatch(/keeps no first fuel for this account/);
    });
    it("a history with no movement into THIS account's fuel is no first fuel: there is nothing to fill to", async () => {
        // (And an entry that is no transfer at all: a change of a token, a sweep.)
        const noTransfer = { data: { history: { edges: [{ node: { transfer: null } }] } } };
        for (const answer of [NONE, noTransfer, first({}, { beneficiary: "bob" }), first({}, { trustee: "exchange" }), first({}, { kind: 0 }), first({ tokenId: 2 }), first({}, { tag: "7" }), first({}, { tag: 0 }), first({}, { tag: "" }), first({}, { tag: null }), first({ to: null })]) {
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

describe("the fronts are the broker's ONE list", () => {
    it("FRONT is the pairs of `FRONT` in the broker (rust/psibase_broker/src/broker.rs), which stamps and joins by them", () => {
        const source = readFileSync(new URL("../../../../../../rust/psibase_broker/src/broker.rs", import.meta.url), "utf8");
        const line = /^pub const FRONT: &\[\(&str, &str\)\] = &\[(.*)\];$/m.exec(source);
        expect(line).not.toBeNull();
        const pairs = [...line![1].matchAll(/\("([a-z0-9-]+)", "([a-z0-9-]+)"\)/g)].map((m) => [m[1], m[2]]);
        // Every character of the list is a pair's: nothing in it went unread.
        expect(pairs.map(([service, front]) => `("${service}", "${front}")`).join(", ")).toBe(line![1]);
        expect(Object.fromEntries(pairs)).toEqual(FRONT);
        expect(pairs.length).toBe(Object.keys(FRONT).length);
    });
    it("the DENYLIST and the one guarded service that may join are the broker's `GUARDED`, `GUARDED_PREFIX` and `JOINABLE_GUARDED`, which the terminal refuses by", () => {
        const source = readFileSync(new URL("../../../../../../rust/psibase_broker/src/broker.rs", import.meta.url), "utf8");
        const names = (constant: string) => {
            const line = new RegExp(`^pub const ${constant}: &\\[&str\\] = &\\[(.*)\\];$`, "m").exec(source);
            expect(line, constant).not.toBeNull();
            const read = [...line![1].matchAll(/"([a-z0-9-]+)"/g)].map((m) => m[1]);
            expect(read.map((name) => `"${name}"`).join(", "), constant).toBe(line![1]);
            return read;
        };
        expect(names("GUARDED").sort()).toEqual([...DENIED].sort());
        expect(names("JOINABLE_GUARDED").sort()).toEqual([...JOINABLE_GUARDED].sort());
        expect(/^pub const GUARDED_PREFIX: &str = "([^"]*)";$/m.exec(source)?.[1]).toBe(DENIED_PREFIX);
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
