// @vitest-environment node
// THE DOCK'S "SIGN OUT" IS THE PERSON'S (host/sign-out.ts): the vault is told which account left, the account stays
// listed and is marked as signed out; another app's "Log out", and another account, are as they were.
import { readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { leftDockAs } from "../../../../Vault/ui/src/enter/dock";
import { chooserOther, chooserRow } from "../sign-in/chooser-row";
import { endSessionAs, enteredAsIn, enteredIn, leftIn, notes, signOutOf, vaultLeft } from "./sign-out";

const HOME = "https://home.net.test";
const TOKENS = "https://tokens.net.test";
const MINE = "https://supervisor.net.test";
const RECORD = { current: "alice", accounts: [{ name: "alice", held: true, credentialId: "c1" }, { name: "bob", held: true }], apps: { home: "alice", tokens: "bob" }, other: 1 };

/**
 * `refused`: the apps whose session cannot be ended. `hangs`: one whose ending never comes back. `order`: what was done, in
 * the order it was. WHAT IS NOTED GOES THROUGH `notes` ITSELF, as the supervisor's frames wire it (sign-out-frame.ts): `noted` is
 * what reached the apps' note (an app, with no account), `out` what reached the accounts' note. `key`: what was said of
 * the account's key after the vault's step (true: it stands); `order` holds it only where it stands, which is the one
 * whose place among the rest the cases below ask.
 */
const doors = (record: string | null, said?: string, refused: string[] = [], hangs?: string) => {
    const done = { ended: [] as [string, string][], settled: [] as string[], left: [] as [string, string | undefined][], written: [] as string[], noted: [] as [string, undefined][], out: [] as string[], arrived: [] as [string, string | undefined][], order: [] as string[], key: [] as [string, boolean][] };
    return {
        done,
        /** The apps whose note stands: noted, and not dropped since. */
        standing: () => [...new Set(done.noted.map(([app]) => app))].filter((app) => !done.settled.includes(app)),
        doors: {
            logout: async () => (done.order.push("logout"), said),
            end: async (app: string, account: string) => {
                done.order.push(`end ${app}`);
                if (app === hangs) await new Promise<never>(() => undefined);
                if (refused.includes(app)) throw new Error(`the host of ${app} kept its session`);
                done.ended.push([app, account]);
            },
            settled: (app: string) => void done.settled.push(app),
            left: async (app: string, account?: string) => void (done.order.push("left"), done.left.push([app, account])),
            record: () => record,
            write: (r: string) => void (done.order.push("write"), done.written.push(r)),
            note: notes(
                (app) => void (done.order.push(`note ${app}`), done.noted.push([app, undefined])),
                (account) => void (done.order.push(`out ${account}`), done.out.push(account)),
            ),
            arrived: (app: string, account?: string) => void done.arrived.push([app, account]),
            keyStands: (account: string, stands: boolean) => void (stands && done.order.push(`key ${account}`), done.key.push([account, stands])),
            // (What is said for the sign-in probe, and where among the rest: sign-out.test.ts.)
            asker: () => undefined,
        },
    };
};

describe("the dock's sign-out", () => {
    it("tells the vault WHICH ACCOUNT left (the key store's word), and marks that account as signed out: it stays listed, and no other entry changes", async () => {
        const { done, doors: d, standing } = doors(JSON.stringify(RECORD), "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.left).toEqual([["home", "alice"]]);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([{ ...RECORD, accounts: [{ name: "alice", held: true, credentialId: "c1", signedOut: true }, { name: "bob", held: true }], apps: { home: "", tokens: "bob" } }]);
        // THE ACCOUNT IS NOTED FOR THE SIGN-IN PAGES THOUGH A RECORD WAS WRITTEN (gofractally/psibase#2831): this frame
        // cannot tell that the record it wrote is theirs. The dock is not noted as an app. (This host's own app was,
        // until its session was ended.)
        expect(done.out).toEqual(["alice"]);
        expect(done.noted).toEqual([["supervisor", undefined]]);
        expect(standing()).toEqual([]);
        // (The vault said it forgot the key: an older note that the account's key stands is dropped, and none is made.)
        expect(done.key).toEqual([["alice", false]]);
    });

    it("THE RECORD THIS FRAME FINDS IS ONE OF ITS OWN (kept apart under the dock's page, written by this frame for the apps the dock shows): it is written, and THE ACCOUNT IS NOTED ALL THE SAME, once, after the write", async () => {
        // (As `seedFromDock` leaves it: the apps the dock showed, and none the person entered at its own address.)
        const own = { apps: { home: "alice", chat: "alice" } };
        const { done, doors: d, standing } = doors(JSON.stringify(own), "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([{ apps: { home: "", chat: "" } }]);
        expect(done.out).toEqual(["alice"]);
        expect(done.order).toEqual(["logout", "left", "note chat", "note supervisor", "write", "out alice", "end chat", "end supervisor"]);
        expect(standing()).toEqual([]);
        // (The same where that record does not say who the dock is entered as: the key store's word is the account.)
        const bare = doors(JSON.stringify({ apps: {} }), "alice");
        expect(await signOutOf(HOME, bare.doors, MINE)).toBe(true);
        expect(bare.done.out).toEqual(["alice"]);
        // (And where what is found under the record's name is no record at all: nothing is written, the account is noted.)
        const broken = doors("not json", "alice");
        expect(await signOutOf(HOME, broken.doors, MINE)).toBe(true);
        expect(broken.done.written).toEqual([]);
        expect(broken.done.out).toEqual(["alice"]);
    });

    it("where the key store names nobody, the account is the one the sign-in pages' record says the dock is entered as", async () => {
        const { done, doors: d } = doors(JSON.stringify(RECORD), undefined);
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.left).toEqual([["home", "alice"]]);
        // (And a word that is no account's name is not passed on.)
        const odd = doors(JSON.stringify({ ...RECORD, apps: { home: "" } }), "Not A Name");
        expect(await signOutOf(HOME, odd.doors, MINE)).toBe(true);
        expect(odd.done.left).toEqual([["home", undefined]]);
    });

    it("ANOTHER APP'S Log out names no account to the vault and marks nobody: it leaves the app, not the person, and no account is noted", async () => {
        const { done, doors: d } = doors(JSON.stringify(RECORD), "bob");
        expect(await signOutOf(TOKENS, d, MINE)).toBe(true);
        expect(done.left).toEqual([["tokens", undefined]]);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([{ ...RECORD, apps: { home: "alice", tokens: "" } }]);
        expect(done.out).toEqual([]);
        expect(done.noted).toEqual([]);
        // (Nor is anything said of anybody's key.)
        expect(done.key).toEqual([]);
    });

    it("where no record is found under its name: THE ACCOUNT is noted for the sign-in pages, and THE DOCK IS NOT NOTED AS AN APP beside it (whoever is in the dock by the time a sign-in page takes the note up is not the one who left)", async () => {
        const { done, doors: d } = doors(null, "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.left).toEqual([["home", "alice"]]);
        expect(done.written).toEqual([]);
        // (This host's own app, with no account: noted until its session is ended, as any app's is. Then the account.)
        expect(done.noted).toEqual([["supervisor", undefined]]);
        expect(done.out).toEqual(["alice"]);
        // `notes` itself: an account given, the account's note and no app's; none given (an app's own "Log out"), the app's.
        const said = { left: [] as string[], out: [] as string[] };
        const note = notes((app) => void said.left.push(app), (account) => void said.out.push(account));
        note("home", "alice");
        note("tokens");
        expect(said).toEqual({ left: ["tokens"], out: ["alice"] });
    });

    it("the vault is asked `ks/left` with the account, and only its word that it forgot THAT account counts", async () => {
        const asked: unknown[] = [];
        await vaultLeft("home", async (request) => (asked.push(request), { ok: true, value: { dropped: 1, forgot: "alice" } }), "alice");
        expect(asked).toEqual([{ op: "ks/left", app: "home", account: "alice" }]);
        await expect(vaultLeft("home", async () => ({ ok: true, value: { dropped: 1 } }), "alice")).rejects.toThrow(/forgot/);
        await expect(vaultLeft("home", async () => ({ ok: true, value: { dropped: 1, forgot: "bob" } }), "alice")).rejects.toThrow(/forgot/);
        await expect(vaultLeft("home", async () => ({ ok: false }), "alice")).rejects.toThrow();
    });

    // gofractally/psibase#3400. Once this ended the sign-out where it stood: the dock's own session was over (the key
    // store's part is first), and nothing was recorded, nobody noted and no other app's session ended.
    it("A VAULT THAT DOES NOT SAY IT FORGOT THE ACCOUNT: NOT DONE, AND THE REST IS DONE ALL THE SAME; the account is named as one whose key stands, in the record's list and for the sign-in pages", async () => {
        const { done, doors: d } = doors(JSON.stringify(RECORD), "alice");
        const failing = { ...d, left: (app: string, account?: string) => vaultLeft(app, async () => ({ ok: true, value: { dropped: 0 } }), account) };
        expect(await signOutOf(HOME, failing, MINE)).toBe(false);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([
            { ...RECORD, accounts: [{ name: "alice", held: true, credentialId: "c1", signedOut: true }, { name: "bob", held: true }], apps: { home: "", tokens: "bob" }, keyStands: ["alice"] },
        ]);
        expect(done.out).toEqual(["alice"]);
        expect(done.key).toEqual([["alice", true]]);
        expect(done.arrived).toEqual([["home", "alice"]]);
        expect(done.ended).toEqual([["supervisor", "alice"]]);
    });

    it("THE SAME WHERE NO RECORD IS SEEN (kept apart): the account is noted as signed out and as one whose key stands, and this host's own session is ended", async () => {
        const { done, doors: d } = doors(null, "alice");
        const failing = { ...d, left: (app: string, account?: string) => vaultLeft(app, async () => ({ ok: false }), account) };
        expect(await signOutOf(HOME, failing, MINE)).toBe(false);
        expect(done.out).toEqual(["alice"]);
        expect(done.key).toEqual([["alice", true]]);
        expect(done.ended).toEqual([["supervisor", "alice"]]);
    });

    it("NOBODY IS NAMED AS LEAVING THE DOCK and the vault's step fails: the rest is done, not done is the answer, and there is no account to name", async () => {
        const { done, doors: d } = doors(JSON.stringify({ apps: { home: "" } }), undefined);
        const failing = { ...d, left: (app: string, account?: string) => vaultLeft(app, async () => ({ ok: false }), account) };
        expect(await signOutOf(HOME, failing, MINE)).toBe(false);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([{ apps: { home: "" } }]);
        expect(done.key).toEqual([]);
    });

    it("the record's own helpers: who an app is entered as; the mark on one entry only", () => {
        expect(enteredAsIn(JSON.stringify(RECORD), "home")).toBe("alice");
        expect(enteredAsIn(JSON.stringify(RECORD), "chat")).toBeUndefined();
        expect(enteredAsIn(JSON.stringify({ apps: { home: "" } }), "home")).toBeUndefined();
        expect(enteredAsIn("not json", "home")).toBeUndefined();
        expect(JSON.parse(leftIn(JSON.stringify(RECORD), "home", "carol")!).accounts).toEqual(RECORD.accounts);
        expect(JSON.parse(leftIn(JSON.stringify({ apps: {} }), "home", "alice")!)).toEqual({ apps: { home: "" } });
    });

    it("the supervisor's logout answers who was entered, asked BEFORE the record of it goes (supervisor.ts `hostSignOut`)", () => {
        const source = readFileSync(new URL("../supervisor.ts", import.meta.url), "utf8");
        const body = source.slice(source.indexOf("hostSignOut(callerOrigin: string)"), source.indexOf("// For host/sign-out.ts only, AND ONLY FOR THE DOCK'S SIGN-OUT"));
        const who = body.indexOf('getCallArgs("host", "accounts", "api", "get-current-user", [])');
        const out = body.indexOf('getCallArgs("host", "login", "api", "logout", [])');
        expect(who).toBeGreaterThan(0);
        expect(out).toBeGreaterThan(who);
        expect(body.slice(out)).toMatch(/return was;/);
    });

    // (That both of the supervisor's frames pass the account to the vault, note it, and drop the note of its arrival
    // was read here from their text. They have one wiring now, and a test runs it: sign-out-frame.test.ts.)
});

// ---------------------------------------------------------------------------------------------------------------
// AN ACCOUNT'S NAME IS WHAT THE ONE SHARED RULE SAYS (shared-ui account-form.ts), and it may begin with a digit. A
// pattern of this file's own that wanted a leading letter took the dock's sign-out as such an account for one that
// names nobody: the vault was not told which account left, nobody was marked, nothing was noted.
/** Names an account may have, and how each is stored: one that begins with a digit, one with a letter; readable, and hashed (its code does not fit the number). */
const NAMES = [
    ["begins with a digit, readable", "1alice"],
    ["begins with a digit, stored hashed", "4zyzx-quartz-vortex-9917"],
    ["begins with a letter, readable", "alice"],
    ["begins with a letter, stored hashed", "zzyzx-quartz-vortex-9917"],
] as const;

describe("the dock's sign-out, whatever the account's name begins with", () => {
    it("the names are what they are said to be: readable ones are their own number's text, hashed ones are not", () => {
        expect(NAMES.map(([, name]) => accountName(accountNumber(name)) === name)).toEqual([true, false, true, false]);
        expect(NAMES.every(([, name]) => accountNumber(name) !== 0n)).toBe(true);
    });

    for (const [kind, name] of NAMES) {
        const record = () => ({ current: name, accounts: [{ name, held: true }, { name: "bob", held: true }], apps: { home: name, chat: name, tokens: "bob" } });
        const marked = () => ({ ...record(), accounts: [{ name, held: true, signedOut: true }, { name: "bob", held: true }], apps: { home: "", chat: "", tokens: "bob" } });

        it(`AN ACCOUNT WHOSE NAME ${kind}, by the KEY STORE'S word alone (no record is found): the vault is told that account, this host's session is ended as it, and it is noted`, async () => {
            const { done, doors: d } = doors(null, name);
            expect(await signOutOf(HOME, d, MINE)).toBe(true);
            expect(done.left).toEqual([["home", name]]);
            expect(done.ended).toEqual([["supervisor", name]]);
            expect(done.out).toEqual([name]);
        });

        it(`${kind}, by THE RECORD'S word (the key store names nobody): the vault is told that account, it is marked in the record, and it is noted`, async () => {
            expect(enteredAsIn(JSON.stringify(record()), "home")).toBe(name);
            const { done, doors: d } = doors(JSON.stringify(record()), undefined);
            expect(await signOutOf(HOME, d, MINE)).toBe(true);
            expect(done.left).toEqual([["home", name]]);
            expect(done.written.map((r) => JSON.parse(r))).toEqual([marked()]);
            expect(done.out).toEqual([name]);
        });

        it(`${kind}: ITS OTHER APPS ARE ENDED, by the record's own word of which they are; another account's is not`, async () => {
            expect(enteredIn(JSON.stringify(record()), name, "home")).toEqual(["chat"]);
            const { done, doors: d } = doors(JSON.stringify(record()), name);
            expect(await signOutOf(HOME, d, MINE)).toBe(true);
            expect(done.ended).toEqual([["chat", name], ["supervisor", name]]);
            expect(done.written.map((r) => JSON.parse(r))).toEqual([marked()]);
        });
    }

    it("WHAT THE SHARED RULE SAYS IS NO ACCOUNT'S NAME names nobody, from the key store or from the record: the vault is told of no account, nobody is marked, no account is noted", async () => {
        for (const bad of ["", "Alice", "a--b", "-a", "a-", "1-", "a".repeat(25), "#ng3ytczr2iiaa", "a.b", "a b", "alice+1"]) {
            expect(enteredAsIn(JSON.stringify({ apps: { home: bad } }), "home"), bad).toBeUndefined();
            expect(enteredIn(JSON.stringify({ apps: { chat: bad } }), bad, "home"), bad).toEqual([]);
            const { done, doors: d } = doors(JSON.stringify({ accounts: [{ name: bad }], apps: { home: bad, chat: bad } }), bad);
            expect(await signOutOf(HOME, d, MINE), bad).toBe(true);
            expect(done.left, bad).toEqual([["home", undefined]]);
            expect(done.ended, bad).toEqual([]);
            expect(done.out, bad).toEqual([]);
            expect(JSON.parse(done.written[0]).accounts, bad).toEqual([{ name: bad }]);
        }
    });

    it("AN APP'S NAME is the shared rule's for an app, which is not an account's: an entry under a name that begins with a digit, ends with a hyphen or doubles one is no app's, and nothing is asked of a host for it", async () => {
        const apps = { home: "alice", "1app": "alice", "chat-": "alice", "a--b": "alice", ["x".repeat(25)]: "alice", chat: "alice" };
        expect(enteredIn(JSON.stringify({ apps }), "alice", "home")).toEqual(["chat"]);
        const { done, doors: d } = doors(JSON.stringify({ apps }), "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.ended).toEqual([["chat", "alice"], ["supervisor", "alice"]]);
    });

    // AND THE VAULT TAKES THE NAME BY THE SAME RULE. The stand-in for the vault's frame here answers BY THE VAULT'S OWN
    // WORD on whether a request is the person's sign-out as an account (packages/user/Vault/ui/src/enter/dock.ts
    // `leftDockAs`): it forgets that account's key where the Vault says so, and refuses any other request that names
    // an account. (The Vault's key store's side of `ks/left` is held by the Vault's own dock-grant.test.ts.) While the
    // Vault wanted a leading letter, the sign-out of an account named otherwise was NOT DONE, with nothing recorded.
    const vault = (forgot: string[]) => async (request: { op: "ks/left"; app: string; account?: string }) => {
        if (request.account === undefined) return { ok: true, value: { dropped: 0 } };
        if (!leftDockAs(request)) return { ok: false };
        forgot.push(request.account);
        return { ok: true, value: { dropped: 0, forgot: request.account } };
    };
    for (const [kind, name] of NAMES) {
        it(`THE VAULT TAKES AN ACCOUNT WHOSE NAME ${kind}: DONE, the key forgotten, the account marked in the record and noted for the sign-in pages`, async () => {
            const record = { current: name, accounts: [{ name, held: true }], apps: { home: name, chat: name } };
            const forgot: string[] = [];
            const { done, doors: d } = doors(JSON.stringify(record), name);
            expect(await signOutOf(HOME, { ...d, left: (app: string, account?: string) => vaultLeft(app, vault(forgot), account) }, MINE)).toBe(true);
            expect(forgot).toEqual([name]);
            expect(done.written.map((r) => JSON.parse(r))).toEqual([{ ...record, accounts: [{ name, held: true, signedOut: true }], apps: { home: "", chat: "" } }]);
            expect(done.out).toEqual([name]);
            expect(done.ended).toEqual([["chat", name], ["supervisor", name]]);
        });
    }

    it("A VAULT THAT DOES NOT SAY IT FORGOT THE ACCOUNT, whatever its name begins with: not done; the account is marked, noted and its other apps ended all the same, AND IT IS NAMED AS ONE WHOSE KEY STANDS", async () => {
        for (const [, name] of NAMES) {
            const { done, doors: d } = doors(JSON.stringify({ accounts: [{ name }], apps: { home: name, chat: name } }), name);
            const refusing = { ...d, left: (app: string, account?: string) => vaultLeft(app, async () => ({ ok: false }), account) };
            expect(await signOutOf(HOME, refusing, MINE), name).toBe(false);
            expect(done.written.map((r) => JSON.parse(r)), name).toEqual([{ accounts: [{ name, signedOut: true }], apps: { home: "", chat: "" }, keyStands: [name] }]);
            expect(done.out, name).toEqual([name]);
            expect(done.ended, name).toEqual([["chat", name], ["supervisor", name]]);
            expect(done.key, name).toEqual([[name, true]]);
        }
    });
});

// ---------------------------------------------------------------------------------------------------------------
// THE PERSON'S SIGN-OUT ENDS THAT ACCOUNT'S SESSION AT EVERY APP (host/sign-out.ts, its header).
const MANY = { current: "alice", accounts: [{ name: "alice", held: true }, { name: "bob", held: true }], apps: { home: "alice", chat: "alice", tokens: "bob", files: "alice", www: "" } };

describe("the dock's sign-out, at every app the account is entered in", () => {
    it("ENDS THE SESSION AT EACH OTHER APP THE RECORD SAYS IS ENTERED AS THE ACCOUNT THAT LEAVES, once the key is forgotten and the record written; each is noted until it is ended, and the record says so of none of them", async () => {
        const { done, doors: d, standing } = doors(JSON.stringify(MANY), "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.ended).toEqual([["chat", "alice"], ["files", "alice"], ["supervisor", "alice"]]);
        expect(done.order).toEqual(["logout", "left", "note chat", "note files", "note supervisor", "write", "out alice", "end chat", "end files", "end supervisor"]);
        expect(JSON.parse(done.written[0]).apps).toEqual({ home: "", chat: "", tokens: "bob", files: "", www: "" });
        // (Nothing is left noted where all were ended, and the notes of that account's arrivals go with the dock's: arrived-list.ts `forgetArrival`.)
        expect(done.settled).toEqual(["chat", "files", "supervisor"]);
        expect(standing()).toEqual([]);
        expect(done.arrived).toEqual([["home", "alice"]]);
    });

    it("THE FRAME IS GONE BEFORE IT WAS DONE (the tab closed, the page gone on): the key is forgotten and the record written already, and every app not yet ended is noted for the sign-in pages", async () => {
        const { done, doors: d, standing } = doors(JSON.stringify(MANY), "alice", [], "files");
        void signOutOf(HOME, d, MINE);
        for (let i = 0; i < 20; ++i) await Promise.resolve();
        // (Where it stopped: `chat` was ended, `files` was being.)
        expect(done.order.at(-1)).toBe("end files");
        expect(done.left).toEqual([["home", "alice"]]);
        expect(JSON.parse(done.written[0]).apps).toEqual({ home: "", chat: "", tokens: "bob", files: "", www: "" });
        expect(JSON.parse(done.written[0]).accounts[0]).toEqual({ name: "alice", held: true, signedOut: true });
        // (And this host's own, which comes last and was not reached.)
        expect(standing()).toEqual(["files", "supervisor"]);
    });

    it("ANOTHER ACCOUNT OF THIS BROWSER IS NOT TOUCHED: its app is not ended, its entry in the record stays, and it is not marked", async () => {
        const { done, doors: d } = doors(JSON.stringify(MANY), "alice");
        await signOutOf(HOME, d, MINE);
        expect(done.ended.map(([app]) => app)).not.toContain("tokens");
        const record = JSON.parse(done.written[0]);
        expect(record.apps.tokens).toBe("bob");
        expect(record.accounts).toEqual([{ name: "alice", held: true, signedOut: true }, { name: "bob", held: true }]);
    });

    it("ONLY THE DOCK'S PAGE HAS IT DONE: any other app's page, whatever the record says of other apps and whoever the key store says it is, ends its own app's session and no other", async () => {
        for (const origin of [TOKENS, "https://chat.net.test", "https://www.net.test", "https://supervisor.net.test"]) {
            for (const said of ["alice", "bob", undefined]) {
                const { done, doors: d } = doors(JSON.stringify(MANY), said);
                expect(await signOutOf(origin, d, MINE)).toBe(true);
                expect(done.ended, `${origin} as ${said}`).toEqual([]);
                const app = new URL(origin).hostname.split(".")[0];
                expect(JSON.parse(done.written[0]).apps).toEqual({ ...MANY.apps, [app]: "" });
                expect(JSON.parse(done.written[0]).accounts).toEqual(MANY.accounts);
            }
        }
        // (Nor a page that only looks like the dock's: another scheme, another network, a name that begins alike.)
        for (const origin of ["http://home.net.test", "https://home.other.test", "https://home.net.test.evil.example", "https://homes.net.test"]) {
            const { done, doors: d } = doors(JSON.stringify(MANY), "alice");
            await signOutOf(origin, d, MINE);
            expect(done.ended, origin).toEqual([]);
        }
    });

    it("THE ACCOUNT IS NEVER A PAGE'S WORD, AND NO OTHER ACCOUNT'S APPS ARE ENDED: it is the one the key store says the dock was entered as, else the record's", async () => {
        // (The key store says bob was at the dock: bob's apps, not alice's, whatever the record says of the dock.)
        const bob = doors(JSON.stringify(MANY), "bob");
        expect(await signOutOf(HOME, bob.doors, MINE)).toBe(true);
        expect(bob.done.ended).toEqual([["tokens", "bob"], ["supervisor", "bob"]]);
        expect(JSON.parse(bob.done.written[0]).apps).toEqual({ home: "", chat: "alice", tokens: "", files: "alice", www: "" });
        // (It names nobody: the record's word for the dock.)
        const recorded = doors(JSON.stringify(MANY), undefined);
        await signOutOf(HOME, recorded.doors, MINE);
        expect(recorded.done.ended).toEqual([["chat", "alice"], ["files", "alice"], ["supervisor", "alice"]]);
        // (Neither names anybody: nobody's apps are ended.)
        const nobody = doors(JSON.stringify({ ...MANY, apps: { ...MANY.apps, home: "" } }), undefined);
        expect(await signOutOf(HOME, nobody.doors, MINE)).toBe(true);
        expect(nobody.done.ended).toEqual([]);
        expect(JSON.parse(nobody.done.written[0]).apps).toEqual({ ...MANY.apps, home: "" });
    });

    it("ONE THAT COULD NOT BE ENDED IS NOT LEFT SILENTLY: the others are ended all the same, the key is forgotten, the record says of none that it is entered as the account, the app stays noted for the sign-in pages, and the answer is NOT DONE", async () => {
        const { done, doors: d, standing } = doors(JSON.stringify(MANY), "alice", ["chat"]);
        expect(await signOutOf(HOME, d, MINE)).toBe(false);
        expect(done.order).toEqual(["logout", "left", "note chat", "note files", "note supervisor", "write", "out alice", "end chat", "end files", "end supervisor", "note chat"]);
        expect(done.ended).toEqual([["files", "alice"], ["supervisor", "alice"]]);
        expect(done.left).toEqual([["home", "alice"]]);
        expect(JSON.parse(done.written[0]).apps).toEqual({ home: "", chat: "", tokens: "bob", files: "", www: "" });
        expect(JSON.parse(done.written[0]).accounts[0]).toEqual({ name: "alice", held: true, signedOut: true });
        // (The app alone, with no account: the sign-in pages end its session as they do for an app that was left.)
        expect(done.noted).toEqual([["chat", undefined], ["files", undefined], ["supervisor", undefined], ["chat", undefined]]);
        expect(standing()).toEqual(["chat"]);
        // Every one refused: each stays noted, and it is still not done.
        const all = doors(JSON.stringify(MANY), "alice", ["chat", "files"]);
        expect(await signOutOf(HOME, all.doors, MINE)).toBe(false);
        expect(all.standing()).toEqual(["chat", "files"]);
        expect(all.done.left).toEqual([["home", "alice"]]);
    });

    // gofractally/psibase#3400: a vault's step that failed is taken as a session that could not be ended is.
    it("THE VAULT DID NOT FORGET THE KEY: NOT DONE, AND NOTHING ELSE IS LEFT UNDONE FOR IT: the record is written, every other app's session ended and its note dropped; THE ACCOUNT IS NAMED AS ONE WHOSE KEY STANDS BEFORE THE FIRST OF THEM IS ASKED", async () => {
        const { done, doors: d, standing } = doors(JSON.stringify(MANY), "alice");
        const failing = { ...d, left: async (app: string, account?: string) => (await d.left(app, account), vaultLeft(app, async () => ({ ok: true, value: { dropped: 0 } }), account)) };
        expect(await signOutOf(HOME, failing, MINE)).toBe(false);
        expect(done.order).toEqual(["logout", "left", "note chat", "note files", "note supervisor", "write", "out alice", "key alice", "end chat", "end files", "end supervisor"]);
        expect(JSON.parse(done.written[0])).toEqual({ ...MANY, accounts: [{ name: "alice", held: true, signedOut: true }, { name: "bob", held: true }], apps: { home: "", chat: "", tokens: "bob", files: "", www: "" }, keyStands: ["alice"] });
        expect(standing()).toEqual([]);
    });

    it("THE FRAME IS GONE WHILE THE OTHER APPS ARE BEING ENDED, after a vault's step that failed (the page waits only so long): the account's key is named already, in the record and in the note", async () => {
        const { done, doors: d } = doors(JSON.stringify(MANY), "alice", [], "chat");
        const failing = { ...d, left: (app: string, account?: string) => vaultLeft(app, async () => ({ ok: false }), account) };
        void signOutOf(HOME, failing, MINE);
        for (let i = 0; i < 20; ++i) await Promise.resolve();
        expect(done.order.at(-1)).toBe("end chat");
        expect(done.key).toEqual([["alice", true]]);
        expect(JSON.parse(done.written[0]).keyStands).toEqual(["alice"]);
    });

    it("THE VAULT'S STEP FAILED AND AN APP COULD NOT BE ENDED: the others are ended, and the account's key is named; THE VAULT'S STEP DONE AND AN OLDER NOTE OF THE ACCOUNT'S KEY: the record's list no longer names it", async () => {
        const { done, doors: d } = doors(JSON.stringify(MANY), "alice", ["chat"]);
        const failing = { ...d, left: (app: string, account?: string) => vaultLeft(app, async () => ({ ok: false }), account) };
        await signOutOf(HOME, failing, MINE);
        expect(done.ended).toEqual([["files", "alice"], ["supervisor", "alice"]]);
        expect(done.key).toEqual([["alice", true]]);
        // (Signed in again since, and out again with a vault that answers: the older mark goes, another account's stays.)
        const again = doors(JSON.stringify({ ...MANY, keyStands: ["alice", "bob"] }), "alice");
        await signOutOf(HOME, again.doors, MINE);
        expect(JSON.parse(again.done.written[0]).keyStands).toEqual(["bob"]);
        expect(again.done.key).toEqual([["alice", false]]);
    });

    it("WHERE THE RECORD IS NOT SEEN (kept apart) no app of the record's can be named here: none of them is ended, and the account is noted for the sign-in pages, which leave its apps (left-list.ts `takeUpLeft`)", async () => {
        const { done, doors: d } = doors(null, "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        // (This host's own is no word of the record's: it is ended there too. The next describe holds it.)
        expect(done.ended.filter(([app]) => app !== "supervisor")).toEqual([]);
        expect(done.noted.filter(([app]) => app !== "supervisor")).toEqual([]);
        expect(done.out).toEqual(["alice"]);
    });

    it("the record's own word of which apps: entered as that account, not the one asked about, names of an app's form only; none from what is no record", () => {
        expect(enteredIn(JSON.stringify(MANY), "alice", "home")).toEqual(["chat", "files"]);
        expect(enteredIn(JSON.stringify(MANY), "alice", "chat")).toEqual(["home", "files"]);
        expect(enteredIn(JSON.stringify(MANY), "bob", "home")).toEqual(["tokens"]);
        expect(enteredIn(JSON.stringify(MANY), "carol", "home")).toEqual([]);
        // (A guest's entry is nobody's: the empty name matches no account.)
        expect(enteredIn(JSON.stringify(MANY), "", "home")).toEqual([]);
        expect(enteredIn(JSON.stringify({ apps: { "Not A Name": "alice", "a.b": "alice", "evil.example/x": "alice", ok: "alice", n: 7 } }), "alice", "home")).toEqual(["ok"]);
        for (const bad of ["", "not json", "[]", "null", "7", JSON.stringify({ apps: ["alice"] }), JSON.stringify({ apps: "alice" })]) expect(enteredIn(bad, "alice", "home")).toEqual([]);
    });

    it("the record marks as left ONLY the apps of the account that leaves, and only for the dock's sign-out", () => {
        expect(JSON.parse(leftIn(JSON.stringify(MANY), "home", "alice")!).apps).toEqual({ home: "", chat: "", tokens: "bob", files: "", www: "" });
        // (An app's own "Log out", no account given: that app and no other.)
        expect(JSON.parse(leftIn(JSON.stringify(MANY), "chat")!).apps).toEqual({ ...MANY.apps, chat: "" });
        // (An account that is entered nowhere else: the dock's entry alone.)
        expect(JSON.parse(leftIn(JSON.stringify(MANY), "home", "carol")!).apps).toEqual({ ...MANY.apps, home: "" });
    });
});

// ---------------------------------------------------------------------------------------------------------------
// AND AT THE SUPERVISOR'S OWN HOST (host/sign-out.ts, its header). The sign-in pages sign this host in as every
// account they bring to the browser (sign-in/device.ts `claimByName`, `syncAccounts`), and their record of which app
// is entered as whom never lists it: so it is ended whatever the record says, and where there is none.
describe("the dock's sign-out, at the supervisor's own host", () => {
    it("ENDS THIS HOST'S OWN SESSION AS THE ACCOUNT THAT LEAVES, THOUGH THE RECORD DOES NOT LIST IT: noted before the record is written, ended after it, and its note dropped", async () => {
        // (A record as the sign-in pages write it: the dock's entry, another account's app, and nothing of this host.)
        const { done, doors: d, standing } = doors(JSON.stringify(RECORD), "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.ended).toEqual([["supervisor", "alice"]]);
        expect(done.order).toEqual(["logout", "left", "note supervisor", "write", "out alice", "end supervisor"]);
        expect(done.settled).toEqual(["supervisor"]);
        expect(standing()).toEqual([]);
        // (The record is told nothing of it: it never listed this host, and does not now.)
        expect(JSON.parse(done.written[0]).apps).toEqual({ home: "", tokens: "bob" });
    });

    it("WITH NO RECORD (this frame's storage is kept apart): ended all the same, as the account the key store said the dock was entered as", async () => {
        const { done, doors: d, standing } = doors(null, "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.ended).toEqual([["supervisor", "alice"]]);
        expect(done.order).toEqual(["logout", "left", "note supervisor", "out alice", "end supervisor"]);
        expect(done.settled).toEqual(["supervisor"]);
        // (The account stays noted for the sign-in pages; no app does: not the dock, and not this host's own.)
        expect(standing()).toEqual([]);
        expect(done.out).toEqual(["alice"]);
        expect(done.written).toEqual([]);
    });

    it("ONCE, NOT TWICE, where the record happens to list this host as the account's: in its own place, last", async () => {
        const listing = { ...MANY, apps: { home: "alice", supervisor: "alice", chat: "alice", tokens: "bob" } };
        const { done, doors: d } = doors(JSON.stringify(listing), "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.ended).toEqual([["chat", "alice"], ["supervisor", "alice"]]);
        expect(done.noted).toEqual([["chat", undefined], ["supervisor", undefined]]);
        expect(done.out).toEqual(["alice"]);
        expect(done.settled).toEqual(["chat", "supervisor"]);
        // (The record, which did list it, says it was left, with the account's other apps.)
        expect(JSON.parse(done.written[0]).apps).toEqual({ home: "", supervisor: "", chat: "", tokens: "bob" });
    });

    it("WHATEVER THE RECORD SAYS OF IT: listed as another account's, or as left, it is asked all the same as the account that leaves (whose the session is, is the key store's word: `endSessionAs`), and the record's word of it stays", async () => {
        for (const theirs of ["bob", ""]) {
            const { done, doors: d } = doors(JSON.stringify({ ...MANY, apps: { home: "alice", supervisor: theirs } }), "alice");
            expect(await signOutOf(HOME, d, MINE), theirs).toBe(true);
            expect(done.ended, theirs).toEqual([["supervisor", "alice"]]);
            expect(JSON.parse(done.written[0]).apps, theirs).toEqual({ home: "", supervisor: theirs });
        }
    });

    it("AN APP'S OWN Log out ENDS NOTHING AT THIS HOST: it leaves the app, not the person, whoever the key store says the app was entered as, whatever the record says of this host, and with no record", async () => {
        for (const origin of [TOKENS, "https://chat.net.test", "https://www.net.test"]) {
            for (const said of ["alice", "bob", undefined]) {
                const { done, doors: d } = doors(JSON.stringify({ ...MANY, apps: { ...MANY.apps, supervisor: "alice" } }), said);
                expect(await signOutOf(origin, d, MINE), `${origin} as ${said}`).toBe(true);
                expect(done.order, `${origin} as ${said}`).toEqual(["logout", "left", "write"]);
                expect(done.ended, `${origin} as ${said}`).toEqual([]);
                expect(done.noted, `${origin} as ${said}`).toEqual([]);
                expect(done.out, `${origin} as ${said}`).toEqual([]);
                expect(JSON.parse(done.written[0]).apps.supervisor, `${origin} as ${said}`).toBe("alice");
            }
        }
        const apart = doors(null, "alice");
        expect(await signOutOf(TOKENS, apart.doors, MINE)).toBe(true);
        expect(apart.done.order).toEqual(["logout", "left", "note tokens"]);
        expect(apart.done.ended).toEqual([]);
        expect(apart.done.out).toEqual([]);
    });

    it("NOBODY IS NAMED AS LEAVING THE DOCK (neither the key store nor the record names an account): nothing is ended at this host either", async () => {
        const { done, doors: d } = doors(JSON.stringify({ ...MANY, apps: { ...MANY.apps, home: "" } }), undefined);
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.order).toEqual(["logout", "left", "write"]);
        const apart = doors(null, undefined);
        expect(await signOutOf(HOME, apart.doors, MINE)).toBe(true);
        expect(apart.done.order).toEqual(["logout", "left", "note home"]);
    });

    it("ITS SESSION COULD NOT BE ENDED: the others are ended all the same, it is NOTED AGAIN for the sign-in pages, last, and the answer is NOT DONE; the same with no record", async () => {
        const { done, doors: d, standing } = doors(JSON.stringify(MANY), "alice", ["supervisor"]);
        expect(await signOutOf(HOME, d, MINE)).toBe(false);
        expect(done.ended).toEqual([["chat", "alice"], ["files", "alice"]]);
        expect(done.order).toEqual(["logout", "left", "note chat", "note files", "note supervisor", "write", "out alice", "end chat", "end files", "end supervisor", "note supervisor"]);
        expect(done.settled).toEqual(["chat", "files"]);
        expect(standing()).toEqual(["supervisor"]);
        // (The key is forgotten and the record written all the same: the person did sign out.)
        expect(done.left).toEqual([["home", "alice"]]);
        expect(JSON.parse(done.written[0]).accounts[0]).toEqual({ name: "alice", held: true, signedOut: true });
        const apart = doors(null, "alice", ["supervisor"]);
        expect(await signOutOf(HOME, apart.doors, MINE)).toBe(false);
        expect(apart.done.order).toEqual(["logout", "left", "note supervisor", "out alice", "end supervisor", "note supervisor"]);
        expect(apart.done.settled).toEqual([]);
        expect(apart.standing()).toEqual(["supervisor"]);
        expect(apart.done.out).toEqual(["alice"]);
    });

    it("THE FRAME IS GONE WHILE THIS HOST'S SESSION IS BEING ENDED: it stays noted for the sign-in pages", async () => {
        const { done, doors: d, standing } = doors(JSON.stringify(RECORD), "alice", [], "supervisor");
        void signOutOf(HOME, d, MINE);
        for (let i = 0; i < 20; ++i) await Promise.resolve();
        expect(done.order).toEqual(["logout", "left", "note supervisor", "write", "out alice", "end supervisor"]);
        expect(standing()).toEqual(["supervisor"]);
    });
});

// ---------------------------------------------------------------------------------------------------------------
// EVERY HOST SESSION A SIGN-IN PAGE BEGINS IS ONE THE DOCK'S SIGN-OUT ENDS. A sign-in page signs an app in as an
// account by three calls (sign-in/device.ts `adoptFromVault`, `adoptFor`, `loginFor`; the plugins' `adoptVaultAccountFor`,
// `adoptAccountFor`, `loginFor` behind them). The app each is given is either A FIXED NAME, which no record lists and
// the sign-out must therefore end by itself, or THE DESTINATION, which the page then tells its record (`rememberChoice`)
// and the sign-out ends by the record's word. The supervisor's own host was signed in by a fixed name and ended by
// nothing: a name added the same way and ended by nothing fails here.
describe("every host session a sign-in page begins is one the dock's sign-out ends", () => {
    const folder = new URL("../sign-in/", import.meta.url);
    const pages = readdirSync(folder).filter((file) => file.endsWith(".ts") && !file.endsWith(".test.ts"));
    /** Each call that signs an app in, in the sign-in pages' own files: the file, and what it gives as the app. */
    const calls = pages.flatMap((file) =>
        [...readFileSync(new URL(file, folder), "utf8").matchAll(/\b(?:adoptFromVault|adoptFor|loginFor)\(\s*([^,()]+),|loginAdmin\("(?:adoptVaultAccountFor|adoptAccountFor|loginFor)",\s*([^,()]+),/g)].map((m) => ({ file, app: (m[1] ?? m[2]).trim() })),
    );
    const fixed = (app: string) => /^["'`]/.test(app);

    it("A FIXED NAME a sign-in page signs in is a host the dock's sign-out ends by itself, with a record that lists none of them: the two are the same names", async () => {
        const names = [...new Set(calls.filter((call) => fixed(call.app)).map((call) => call.app.slice(1, -1)))];
        const { done, doors: d } = doors(JSON.stringify({ ...RECORD, apps: { home: "alice" } }), "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.ended).toEqual(names.map((app) => [app, "alice"]));
    });

    it("ANY OTHER APP a sign-in page signs in is the destination, in the forms known here, and the page tells its record of it", () => {
        // (What is given as the app, by file. A new form is to be looked at: is it a fixed name? is the record told?)
        expect([...new Set(calls.filter((call) => !fixed(call.app)).map((call) => `${call.file}: ${call.app}`))].sort()).toEqual(["account.ts: ctx.app", "device.ts: app", "main.ts: destination.app", "switch.ts: app"]);
        const source = (file: string) => readFileSync(new URL(file, folder), "utf8");
        // main.ts: entering the destination, and the record of it in the same breath.
        expect(source("main.ts")).toMatch(/if \(!signedIn\) await loginFor\(destination\.app, account\);\s*(?:\/\/[^\n]*\n\s*)*rememberChoice\(destination\.app, account\);/);
        // switch.ts: no log-in that the record is not told of at once.
        expect(source("switch.ts")).toMatch(/await loginFor\(app, wanted\);\s*rememberChoice\(app, wanted\);/);
        expect(source("switch.ts")).not.toMatch(/await loginFor\(app, wanted\);(?!\s*rememberChoice\(app, wanted\);)/);
        // account.ts: an account made, recovered or brought in for the destination goes on by the page's `enterApp`, which is main.ts's above.
        for (const call of [/await adoptFromVault\(ctx\.app, unlocked, name, keys\);/, /await adoptFor\(ctx\.app, name, key\.pem\);/]) {
            const from = source("account.ts").search(call);
            expect(from, String(call)).toBeGreaterThan(0);
            const on = source("account.ts").slice(from);
            const entered = on.indexOf("await ctx.enterApp(name, true);");
            expect(entered, String(call)).toBeGreaterThan(0);
            // (In the same function: nothing ends it, and no other way out, between the two.)
            expect(on.slice(0, entered), String(call)).not.toMatch(/\n {4}\};|\breturn\b/);
        }
        expect(source("main.ts")).toMatch(/enterApp: async \(account, signedIn\) => \{\s*if \(signedIn && account\) await personChose\(destination\.app, account, isQuiet\);\s*await enterApp\(session, account, signedIn\);\s*\},/);
        // device.ts: the three calls hand on the app they were given, and name none themselves.
        expect(source("device.ts")).toMatch(/export const loginFor = async \(app: string, account: string\) => \{/);
    });
});

describe("ending the account's session at another app (`endSessionAs`)", () => {
    const world = (was: string | undefined) => {
        const done = { asked: [] as [string, string][], dropped: [] as string[] };
        return { done, supervisor: { hostSignOutAs: async (origin: string, account: string) => (done.asked.push([origin, account]), was) }, drop: async (origin: string) => void done.dropped.push(origin) };
    };

    it("the key store's part for THAT app's origin on this network and THAT account, then the app's host is told to drop its session", async () => {
        const { done, supervisor, drop } = world("alice");
        await endSessionAs("chat", "alice", supervisor, drop, MINE);
        expect(done.asked).toEqual([["https://chat.net.test", "alice"]]);
        expect(done.dropped).toEqual(["https://chat.net.test"]);
    });

    // LONG NAMES (gofractally/psibase#2718 item 8): an app's name has up to 24 characters, and its address is made of the name.
    it("the same for an app whose name is long, at the address of its name", async () => {
        const { done, supervisor, drop } = world("alice");
        await endSessionAs("my-long-named-app-2026", "alice", supervisor, drop, MINE);
        expect(done.asked).toEqual([["https://my-long-named-app-2026.net.test", "alice"]]);
        expect(done.dropped).toEqual(["https://my-long-named-app-2026.net.test"]);
    });

    it("the key store knew nobody there (a session another frame made): the host is told to drop it all the same", async () => {
        const { done, supervisor, drop } = world(undefined);
        await endSessionAs("chat", "alice", supervisor, drop, MINE);
        expect(done.dropped).toEqual(["https://chat.net.test"]);
    });

    it("THE KEY STORE HAS THE APP ENTERED AS ANOTHER ACCOUNT: that session is not this account's, and its host's cookie is not dropped", async () => {
        const { done, supervisor, drop } = world("bob");
        await endSessionAs("chat", "alice", supervisor, drop, MINE);
        expect(done.asked).toEqual([["https://chat.net.test", "alice"]]);
        expect(done.dropped).toEqual([]);
    });

    it("FOR THE SUPERVISOR'S OWN NAME the same rule, at this document's own origin: entered as the account, or as nobody the key store knows, its host is told to drop the session; ENTERED AS ANOTHER ACCOUNT, nothing more is done and that account's cookie stays", async () => {
        const theirs = world("alice");
        await endSessionAs("supervisor", "alice", theirs.supervisor, theirs.drop, MINE);
        expect(theirs.done.asked).toEqual([[MINE, "alice"]]);
        expect(theirs.done.dropped).toEqual([MINE]);
        const nobody = world(undefined);
        await endSessionAs("supervisor", "alice", nobody.supervisor, nobody.drop, MINE);
        expect(nobody.done.asked).toEqual([[MINE, "alice"]]);
        expect(nobody.done.dropped).toEqual([MINE]);
        const another = world("bob");
        await endSessionAs("supervisor", "alice", another.supervisor, another.drop, MINE);
        expect(another.done.asked).toEqual([[MINE, "alice"]]);
        expect(another.done.dropped).toEqual([]);
        // (And a failure of either part rejects, as for any app: the sign-out then notes it again.)
        await expect(endSessionAs("supervisor", "alice", theirs.supervisor, async () => Promise.reject(new Error("the app's host kept its session (403)")), MINE)).rejects.toThrow(/kept its session/);
    });

    it("rejects where any part was not done, and for what is no app of this network; nothing is asked of a host for those", async () => {
        const refusing = { hostSignOutAs: async () => Promise.reject(new Error("the key store did not")) };
        const dropped: string[] = [];
        await expect(endSessionAs("chat", "alice", refusing, async (origin) => void dropped.push(origin), MINE)).rejects.toThrow(/key store/);
        expect(dropped).toEqual([]);
        const { supervisor } = world("alice");
        await expect(endSessionAs("chat", "alice", supervisor, async () => Promise.reject(new Error("the app's host kept its session (500)")), MINE)).rejects.toThrow(/kept its session/);
        // (An app's name has up to 24 characters, and no hyphen last: origin.ts `originOfApp`.)
        for (const bad of ["", "Chat", "chat.evil.example", "evil.example/", "a/b", "chat:8443", "x".repeat(25), "chat-"]) {
            const { done, supervisor: s, drop } = world("alice");
            await expect(endSessionAs(bad, "alice", s, drop, MINE), bad).rejects.toThrow(/not an app/);
            expect(done.asked).toEqual([]);
            expect(done.dropped).toEqual([]);
        }
    });

    it("the supervisor logs the other app out ONLY IF THE KEY STORE HAS IT ENTERED AS THE ACCOUNT NAMED, and takes nothing up first (supervisor.ts `hostSignOutAs`)", () => {
        const source = readFileSync(new URL("../supervisor.ts", import.meta.url), "utf8");
        const body = source.slice(source.indexOf("hostSignOutAs(appOrigin: string, account: string)"), source.indexOf("// The client plugin's transaction being signed"));
        expect(body).toMatch(/this\.setParentOrigination\(appOrigin\);/);
        expect(body).toMatch(/const user = this\.supervisorCall\(getCallArgs\("host", "accounts", "api", "get-current-user", \[\]\)\);\s*const was = typeof user === "string" && user \? user : undefined;\s*(?:\/\/[^\n]*\s*)?if \(was === account\) this\.supervisorCall\(getCallArgs\("host", "login", "api", "logout", \[\]\)\);\s*return was;/);
        // (Nothing that signs anybody in: `login` is there only as the name of the plugin whose logout it is.)
        expect(body).not.toMatch(/seedFromVault|seedFromDock|login-for|loginFor|adopt|"api", "login"/);
        // (One logout in it, and that one behind the comparison.)
        expect(body.match(/"logout"/g)).toHaveLength(1);
    });

    // (That the note of each app that was ended is dropped is run in sign-out-frame.test.ts. That each of the two
    // frames hands `endSessionAs` its own supervisor, as its `end`, is held by no test: main.ts, host-entry.ts.)
});

describe("the chooser's row", () => {
    it('an account the person signed out as says "Log in as <name>", and its press is the passkey; any other says "Continue as <name>" and is entered', () => {
        expect(chooserRow({ name: "alice", signedOut: true })).toEqual({ label: "Log in as alice", how: "log-in" });
        expect(chooserRow({ name: "bob" })).toEqual({ label: "Continue as bob", how: "enter" });
        expect(chooserRow({ name: "bob", signedOut: false })).toEqual({ label: "Continue as bob", how: "enter" });
        // (Not the wording of an account whose keys were replaced elsewhere.)
        expect(chooserRow({ name: "alice", signedOut: true }).label).not.toMatch(/replaced|another device/i);
    });

    it("the page draws its rows by it, and logs in with the passkey with nothing typed (account.ts, main.ts)", () => {
        const account = readFileSync(new URL("../sign-in/account.ts", import.meta.url), "utf8");
        expect(account).toMatch(/const row = chooserRow\(account, otherWay\);\s*button\.textContent = row\.label;/);
        // (WHAT A PRESS OF A ROW DOES is held where it is run, not read here: the page's own rows drawn and pressed in
        // sign-in/account-rows.test.ts, and the rule of a press, chooser-row.ts `pressRow`, in
        // sign-in/key-account-words.test.ts. gofractally/psibase#3409.)
        const main = readFileSync(new URL("../sign-in/main.ts", import.meta.url), "utf8");
        expect(main).toMatch(/logIn: async \(account, other = false\) => \{\s*\/\/[^\n]*\n\s*chooseOtherWay\(other\);\s*renderWelcome\(\);\s*\$<HTMLInputElement>\("start-name"\)\.value = account;\s*await signIn\(undefined, true\);/);
        // The mark is taken away by a log-in that opened the account, and set from the frame's note as the page starts.
        expect(main).toMatch(/setCurrent\(name\);\s*\/\/[^\n]*\n\s*markSignedOut\(name, false\);/);
        expect(main).toMatch(/takeUpLeft\(\{ entered: appsEnteredAs, leave: \(app\) => rememberChoice\(app, undefined\), mark: \(account\) => markSignedOut\(account, true\), stands: \(account\) => markKeyStands\(account, true\) \}\)/);
        // And the session of each app taken up so is ended from the page's side: its key store's part where it has a session to call by, and the app's own host's cookie.
        expect(main).toMatch(/const leftElsewhere = window\.top === window \? takeUpLeft\(/);
        expect(main).toMatch(/await endLeft\(leftElsewhere, \{ logout: session \? logoutFor : undefined, drop: async \(app\) => dropHostSession\(await resolveAppOrigin\(app\)\) \}\);/);
        // And THIS HOST'S OWN, right after those and before anything is decided: on a page of its own, with a session to call the plugins by, by the record's marks and the page's key store; logged out as THIS host, not as the app the page was opened for.
        expect(main).toMatch(
            /await endLeft\(leftElsewhere, [^\n]*\n(?:\s*\/\/[^\n]*\n)*\s*if \(session && window\.top === window\)\s*await endOwn\(\{ signedOut: signedOutAccounts, entered: enteredHereAs, logout: \(\) => logoutFor\(SUPERVISOR_APP\) \}\)\.catch\(/,
        );
    });

    it('ANOTHER WAY THAN THE PASSKEY ("Other options" pressed): a row that logs in says so and its press is the secret key; a row that is entered is as it was', () => {
        expect(chooserRow({ name: "alice", signedOut: true }, true)).toEqual({ label: "Log in as alice with a secret key", how: "log-in-other" });
        expect(chooserRow({ name: "bob" }, true)).toEqual({ label: "Continue as bob", how: "enter" });
        expect(chooserRow({ name: "bob", signedOut: false }, true)).toEqual({ label: "Continue as bob", how: "enter" });
        // (Not pressed: the passkey, as before.)
        expect(chooserRow({ name: "alice", signedOut: true }, false)).toEqual({ label: "Log in as alice", how: "log-in" });
    });

    it("the chooser's one small link: none where no row logs in; \"Other options\" while the rows ask for the passkey; the way back while they ask for the key", () => {
        expect(chooserOther([{ name: "bob" }, { name: "carol", signedOut: false }], false)).toBeUndefined();
        expect(chooserOther([{ name: "bob" }], true)).toBeUndefined();
        expect(chooserOther([], false)).toBeUndefined();
        expect(chooserOther([{ name: "bob" }, { name: "alice", signedOut: true }], false)).toEqual({ label: "Other options" });
        expect(chooserOther([{ name: "bob" }, { name: "alice", signedOut: true }], true)).toEqual({ label: "Use a passkey" });
    });
});
