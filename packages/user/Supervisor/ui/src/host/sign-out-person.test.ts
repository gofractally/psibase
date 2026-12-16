// @vitest-environment node
// THE DOCK'S "SIGN OUT" IS THE PERSON'S (host/sign-out.ts): the vault is told which account left, the account stays
// listed and is marked as signed out; another app's "Log out", and another account, are as they were.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { chooserOther, chooserRow } from "../sign-in/chooser-row";
import { enteredAsIn, leftIn, notes, signOutOf, vaultLeft } from "./sign-out";

const HOME = "https://home.net.test";
const TOKENS = "https://tokens.net.test";
const MINE = "https://supervisor.net.test";
const RECORD = { current: "alice", accounts: [{ name: "alice", held: true, credentialId: "c1" }, { name: "bob", held: true }], apps: { home: "alice", tokens: "bob" }, other: 1 };

const doors = (record: string | null, said?: string) => {
    const done = { left: [] as [string, string | undefined][], written: [] as string[], noted: [] as [string, string | undefined][] };
    return {
        done,
        doors: {
            logout: async () => said,
            left: async (app: string, account?: string) => void done.left.push([app, account]),
            record: () => record,
            write: (r: string) => void done.written.push(r),
            note: (app: string, account?: string) => void done.noted.push([app, account]),
            arrived: () => undefined,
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
        const body = source.slice(source.indexOf("hostSignOut(callerOrigin: string)"), source.indexOf("// The client plugin's transaction being signed"));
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
        expect(main).toMatch(/for \(const account of takeSignedOut\(\)\) markSignedOut\(account, true\);/);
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
