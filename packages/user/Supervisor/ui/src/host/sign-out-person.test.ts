// @vitest-environment node
// THE DOCK'S "SIGN OUT" IS THE PERSON'S (host/sign-out.ts): the vault is told which account left, the account stays
// listed and is marked as signed out; another app's "Log out", and another account, are as they were.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { chooserOther, chooserRow } from "../sign-in/chooser-row";
import { endSessionAs, enteredAsIn, enteredIn, leftIn, notes, signOutOf, vaultLeft } from "./sign-out";

const HOME = "https://home.net.test";
const TOKENS = "https://tokens.net.test";
const MINE = "https://supervisor.net.test";
const RECORD = { current: "alice", accounts: [{ name: "alice", held: true, credentialId: "c1" }, { name: "bob", held: true }], apps: { home: "alice", tokens: "bob" }, other: 1 };

/** `refused`: the apps whose session cannot be ended. `hangs`: one whose ending never comes back. `order`: what was done, in the order it was. */
const doors = (record: string | null, said?: string, refused: string[] = [], hangs?: string) => {
    const done = { ended: [] as [string, string][], settled: [] as string[], left: [] as [string, string | undefined][], written: [] as string[], noted: [] as [string, string | undefined][], arrived: [] as [string, string | undefined][], order: [] as string[] };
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
            note: (app: string, account?: string) => void (done.order.push(`note ${app}`), done.noted.push([app, account])),
            arrived: (app: string, account?: string) => void done.arrived.push([app, account]),
        },
    };
};

describe("the dock's sign-out", () => {
    it("tells the vault WHICH ACCOUNT left (the key store's word), and marks that account as signed out: it stays listed, and no other entry changes", async () => {
        const { done, doors: d } = doors(JSON.stringify(RECORD), "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.left).toEqual([["home", "alice"]]);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([{ ...RECORD, accounts: [{ name: "alice", held: true, credentialId: "c1", signedOut: true }, { name: "bob", held: true }], apps: { home: "", tokens: "bob" } }]);
        expect(done.noted).toEqual([]);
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

    it("ANOTHER APP'S Log out names no account to the vault and marks nobody: it leaves the app, not the person", async () => {
        const { done, doors: d } = doors(JSON.stringify(RECORD), "bob");
        expect(await signOutOf(TOKENS, d, MINE)).toBe(true);
        expect(done.left).toEqual([["tokens", undefined]]);
        expect(done.written.map((r) => JSON.parse(r))).toEqual([{ ...RECORD, apps: { home: "alice", tokens: "" } }]);
    });

    it("where the sign-in pages' record is not seen (kept apart): the app AND the account are noted for the sign-in pages", async () => {
        const { done, doors: d } = doors(null, "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.left).toEqual([["home", "alice"]]);
        expect(done.written).toEqual([]);
        expect(done.noted).toEqual([["home", "alice"]]);
        const said = { left: [] as string[], out: [] as string[] };
        const note = notes((app) => void said.left.push(app), (account) => void said.out.push(account));
        note("home", "alice");
        note("tokens");
        expect(said).toEqual({ left: ["home", "tokens"], out: ["alice"] });
    });

    it("the vault is asked `ks/left` with the account, and only its word that it forgot THAT account counts", async () => {
        const asked: unknown[] = [];
        await vaultLeft("home", async (request) => (asked.push(request), { ok: true, value: { dropped: 1, forgot: "alice" } }), "alice");
        expect(asked).toEqual([{ op: "ks/left", app: "home", account: "alice" }]);
        await expect(vaultLeft("home", async () => ({ ok: true, value: { dropped: 1 } }), "alice")).rejects.toThrow(/forgot/);
        await expect(vaultLeft("home", async () => ({ ok: true, value: { dropped: 1, forgot: "bob" } }), "alice")).rejects.toThrow(/forgot/);
        await expect(vaultLeft("home", async () => ({ ok: false }), "alice")).rejects.toThrow();
    });

    it("a vault that does not say it forgot the account: the sign-out is not done, and nothing is recorded", async () => {
        const { done, doors: d } = doors(JSON.stringify(RECORD), "alice");
        const failing = { ...d, left: (app: string, account?: string) => vaultLeft(app, async () => ({ ok: true, value: { dropped: 0 } }), account) };
        expect(await signOutOf(HOME, failing, MINE)).toBe(false);
        expect(done.written).toEqual([]);
        expect(done.noted).toEqual([]);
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
        const out = body.indexOf('getCallArgs("host", "accounts", "active-app", "logout", [])');
        expect(who).toBeGreaterThan(0);
        expect(out).toBeGreaterThan(who);
        expect(body.slice(out)).toMatch(/return was;/);
    });

    it("both of the supervisor's frames pass the account to the vault, note it, and drop the note of its arrival (main.ts, host-entry.ts)", () => {
        for (const file of ["../main.ts", "../host-entry.ts"]) {
            const source = readFileSync(new URL(file, import.meta.url), "utf8");
            expect(source, file).toMatch(/\(app, account\) => vaultLeft\(app, [^\n]*, account\), notes\(noteLeft, noteSignedOut\), forgetArrival\)\)/);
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
        expect(done.ended).toEqual([["chat", "alice"], ["files", "alice"]]);
        expect(done.order).toEqual(["logout", "left", "note chat", "note files", "write", "end chat", "end files"]);
        expect(JSON.parse(done.written[0]).apps).toEqual({ home: "", chat: "", tokens: "bob", files: "", www: "" });
        // (Nothing is left noted where all were ended, and the notes of that account's arrivals go with the dock's: arrived-list.ts `forgetArrival`.)
        expect(done.settled).toEqual(["chat", "files"]);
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
        expect(standing()).toEqual(["files"]);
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
        expect(bob.done.ended).toEqual([["tokens", "bob"]]);
        expect(JSON.parse(bob.done.written[0]).apps).toEqual({ home: "", chat: "alice", tokens: "", files: "alice", www: "" });
        // (It names nobody: the record's word for the dock.)
        const recorded = doors(JSON.stringify(MANY), undefined);
        await signOutOf(HOME, recorded.doors, MINE);
        expect(recorded.done.ended).toEqual([["chat", "alice"], ["files", "alice"]]);
        // (Neither names anybody: nobody's apps are ended.)
        const nobody = doors(JSON.stringify({ ...MANY, apps: { ...MANY.apps, home: "" } }), undefined);
        expect(await signOutOf(HOME, nobody.doors, MINE)).toBe(true);
        expect(nobody.done.ended).toEqual([]);
        expect(JSON.parse(nobody.done.written[0]).apps).toEqual({ ...MANY.apps, home: "" });
    });

    it("ONE THAT COULD NOT BE ENDED IS NOT LEFT SILENTLY: the others are ended all the same, the key is forgotten, the record says of none that it is entered as the account, the app stays noted for the sign-in pages, and the answer is NOT DONE", async () => {
        const { done, doors: d, standing } = doors(JSON.stringify(MANY), "alice", ["chat"]);
        expect(await signOutOf(HOME, d, MINE)).toBe(false);
        expect(done.order).toEqual(["logout", "left", "note chat", "note files", "write", "end chat", "end files", "note chat"]);
        expect(done.ended).toEqual([["files", "alice"]]);
        expect(done.left).toEqual([["home", "alice"]]);
        expect(JSON.parse(done.written[0]).apps).toEqual({ home: "", chat: "", tokens: "bob", files: "", www: "" });
        expect(JSON.parse(done.written[0]).accounts[0]).toEqual({ name: "alice", held: true, signedOut: true });
        // (The app alone, with no account: the sign-in pages end its session as they do for an app that was left.)
        expect(done.noted).toEqual([["chat", undefined], ["files", undefined], ["chat", undefined]]);
        expect(standing()).toEqual(["chat"]);
        // Every one refused: each stays noted, and it is still not done.
        const all = doors(JSON.stringify(MANY), "alice", ["chat", "files"]);
        expect(await signOutOf(HOME, all.doors, MINE)).toBe(false);
        expect(all.standing()).toEqual(["chat", "files"]);
        expect(all.done.left).toEqual([["home", "alice"]]);
    });

    it("THE VAULT DID NOT FORGET THE KEY: not done, and no other app is touched or noted (the sign-out did not happen)", async () => {
        const { done, doors: d } = doors(JSON.stringify(MANY), "alice");
        const failing = { ...d, left: (app: string, account?: string) => vaultLeft(app, async () => ({ ok: true, value: { dropped: 0 } }), account) };
        expect(await signOutOf(HOME, failing, MINE)).toBe(false);
        expect(done.ended).toEqual([]);
        expect(done.noted).toEqual([]);
        expect(done.written).toEqual([]);
    });

    it("WHERE THE RECORD IS NOT SEEN (kept apart) no app can be named here: none is ended, and the account is noted for the sign-in pages, which leave its apps (left-list.ts `takeUpLeft`)", async () => {
        const { done, doors: d } = doors(null, "alice");
        expect(await signOutOf(HOME, d, MINE)).toBe(true);
        expect(done.ended).toEqual([]);
        expect(done.noted).toEqual([["home", "alice"]]);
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
        expect(body).toMatch(/const user = this\.supervisorCall\(getCallArgs\("host", "accounts", "api", "get-current-user", \[\]\)\);\s*const was = typeof user === "string" && user \? user : undefined;\s*if \(was === account\) this\.supervisorCall\(getCallArgs\("host", "accounts", "active-app", "logout", \[\]\)\);\s*return was;/);
        expect(body).not.toMatch(/seedFromVault|seedFromDock|login/);
        // (One logout in it, and that one behind the comparison.)
        expect(body.match(/"logout"/g)).toHaveLength(1);
    });

    it("both of the supervisor's frames end the other apps by it, with their own supervisor and nothing a page said (main.ts, host-entry.ts)", () => {
        // (And drop the note of each app that was ended: left-list.ts `forgetLeft`.)
        expect(readFileSync(new URL("../main.ts", import.meta.url), "utf8")).toMatch(/\(app, account\) => endSessionAs\(app, account, supervisor as Supervisor\), forgetLeft, \(app, account\) => vaultLeft\(/);
        expect(readFileSync(new URL("../host-entry.ts", import.meta.url), "utf8")).toMatch(/async \(app, account\) => endSessionAs\(app, account, await legacySupervisor\(\)\), forgetLeft, \(app, account\) => vaultLeft\(/);
    });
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
        expect(account).toMatch(/row\.how === "enter" \? enter\(account\.name, true\) : ctx\.logIn\(account\.name, row\.how === "log-in-other"\)/);
        const main = readFileSync(new URL("../sign-in/main.ts", import.meta.url), "utf8");
        expect(main).toMatch(/logIn: async \(account, other = false\) => \{\s*\/\/[^\n]*\n\s*chooseOtherWay\(other\);\s*renderWelcome\(\);\s*\$<HTMLInputElement>\("start-name"\)\.value = account;\s*await signIn\(\);/);
        // The mark is taken away by a log-in that opened the account, and set from the frame's note as the page starts.
        expect(main).toMatch(/setCurrent\(name\);\s*\/\/[^\n]*\n\s*markSignedOut\(name, false\);/);
        expect(main).toMatch(/takeUpLeft\(\{ entered: appsEnteredAs, leave: \(app\) => rememberChoice\(app, undefined\), mark: \(account\) => markSignedOut\(account, true\) \}\)/);
        // And the session of each app taken up so is ended from the page's side: its key store's part where it has a session to call by, and the app's own host's cookie.
        expect(main).toMatch(/const leftElsewhere = window\.top === window \? takeUpLeft\(/);
        expect(main).toMatch(/await endLeft\(leftElsewhere, \{ logout: session \? logoutFor : undefined, drop: async \(app\) => dropHostSession\(await resolveAppOrigin\(app\)\) \}\);/);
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
