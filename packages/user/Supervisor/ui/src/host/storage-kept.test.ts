// @vitest-environment node
// WHAT GOES WHEN THE PERSON SIGNS OUT OF THE BROWSER, and what only "Erase what this browser kept" removes
// (storage-keys.ts `forgetHostSession`, `eraseHostKept`, `clearHostState`).
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { type HostKept, clearHostState, eraseHostKept, forgetHostSession } from "./storage-keys";

/** Each part of what the host keeps, noting that it was removed. */
const parts = () => {
    const removed: string[] = [];
    const now = (name: string) => () => void removed.push(name);
    const later = (name: string) => async () => void removed.push(name);
    const kept: HostKept = { identity: now("identity"), floors: now("floors"), habits: later("habits"), outside: later("outside"), rows: later("rows"), signed: later("signed"), tables: later("tables") };
    return { kept, removed };
};

describe("signing out of the browser, and erasing what it kept, are two acts", () => {
    it("SIGN OUT LEAVES WHAT THE APPS SAVED: the plugins' rows (the standing permissions among them) and the tables' database are not touched; the host's own records go", async () => {
        const { kept, removed } = parts();
        await forgetHostSession(kept);
        expect(removed).toEqual(["identity", "floors", "habits"]);
    });
    it("ERASE LEAVES NO TABLE: the rows first, then the list of outside hosts, then the log of what this browser sent, then the database itself; and nothing of the sign-out's", async () => {
        const { kept, removed } = parts();
        await eraseHostKept(kept);
        expect(removed).toEqual(["rows", "outside", "signed", "tables"]);
    });
    it("a network that is another chain now: everything, both groups", async () => {
        const { kept, removed } = parts();
        await clearHostState(undefined, kept);
        expect([...removed].sort()).toEqual(["floors", "habits", "identity", "outside", "rows", "signed", "tables"]);
    });
});

describe("the sign-in page (sign-in/main.ts)", () => {
    const main = readFileSync(new URL("../sign-in/main.ts", import.meta.url), "utf8");
    const body = (name: string) => {
        const from = main.indexOf(`const ${name} = async () => {`);
        return main.slice(from, main.indexOf("\n};", from));
    };
    it('"Sign out of this browser" ends with the keys-only part, and erases nothing', () => {
        const out = body("signOutEverywhere");
        expect(out).toMatch(/await forgetHostSession\(\);\s*$/);
        expect(out).not.toMatch(/clearHostState|eraseHostKept/);
    });
    it('"Sign out of this browser" also drops a waiting note of an arrival, so the next sign-in page does not list the account again', () => {
        expect(body("signOutEverywhere")).toMatch(/clearDevice\(\);\s*clearGuestSession\(\);\s*(?:\/\/[^\n]*\n\s*)*forgetArrivals\(\);/);
    });
    it('"Sign out of this browser" also says that nobody is in front on this device, for every page of the network (front.ts)', () => {
        expect(body("signOutEverywhere")).toMatch(/forgetArrivals\(\);\s*(?:\/\/[^\n]*\n\s*)*await nobodyInFront\(\)\.catch\(/);
        const front = readFileSync(new URL("../sign-in/front.ts", import.meta.url), "utf8");
        expect(front).toMatch(/const \{ keepPreferences \} = await import\("@psibase\/common-lib"\);\s*keepPreferences\(null\);/);
    });
    it("the erase control is offered only where the page is framed by Home: there its erasing reaches what the person's apps read (a page of its own may be given storage of its own by the browser)", () => {
        expect(main).toMatch(/\$\("mg-kept"\)\.hidden = !inDock;/);
    });
    it("a network that is another chain still removes everything", () => {
        expect(body("forgetOtherNetwork")).toMatch(/await clearHostState\(\);/);
    });
    it('"Erase what this browser kept" is given the erasing, and nothing else is', () => {
        expect(main.match(/eraseHostKept/g)?.length).toBe(2);
        expect(main).toMatch(/wireErase\(\{[^}]*\}, eraseHostKept\);/);
    });
});
