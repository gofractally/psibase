// "Switch to it": when the dock goes on as an account a page asks for (enter-ask.ts). Each condition alone refuses.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { enterAsked, enterHeard, listedRow, makeLoadNotes, startCreation } from "./enter-ask";

const FRAME = { inFront: true, approval: false, left: false };
const heard = (over: Partial<Parameters<typeof enterHeard>[0]> = {}) => enterHeard({ frame: FRAME, pressed: true, account: "ourteam12", ...over });
const asked = (over: Partial<Parameters<typeof enterAsked>[0]> = {}) => enterAsked({ app: "auth-multi", account: "ourteam12", authService: "auth-multi", listed: ["treasury", "ourteam12"], listedAtLoad: ["treasury"], ...over });

describe("an ask to go on as an account", () => {
    it("is honoured when it comes from a loaded frame in front, on a press, for a new account of that frame's own service that the person may act as", () => {
        expect(heard()).toEqual({ account: "ourteam12" });
        expect(asked()).toBe("enter");
    });

    // FOUND ON A NODE: the browser's host answers a plugin's send with an empty id (Supervisor host/frame.ts), so a
    // page has no transaction to name. An ask that had to name one ("made": 64 hex digits) was ignored as
    // "bad-ask" for every account a person made, and "Switch to it" did nothing.
    it("is heard as the page of a node sends it: the account, and no transaction", () => {
        expect(enterHeard({ frame: FRAME, pressed: true, ...JSON.parse('{"dock":1,"type":"enter-account","account":"ourteam12"}') })).toEqual({ account: "ourteam12" });
    });

    it("(i) is ignored from anything but a frame the dock made and loaded, in front", () => {
        expect(heard({ frame: undefined })).toBe("not-a-loaded-frame");
        expect(heard({ frame: { ...FRAME, inFront: false } })).toBe("not-a-loaded-frame");
        expect(heard({ frame: { ...FRAME, approval: true } })).toBe("not-a-loaded-frame");
        expect(heard({ frame: { ...FRAME, left: true } })).toBe("not-a-loaded-frame");
    });

    it("(i) is ignored for an account whose auth service is not the app of the frame that asked", () => {
        expect(asked({ app: "tokens" })).toBe("not-its-auth-service");
        expect(asked({ authService: "auth-delg" })).toBe("not-its-auth-service");
        expect(asked({ authService: undefined })).toBe("not-its-auth-service");
        // (The other auth service's page, for its own account: honoured.)
        expect(asked({ app: "auth-delg", authService: "auth-delg" })).toBe("enter");
    });

    it("(ii) is ignored without the browser's own word of a press", () => {
        expect(heard({ pressed: false })).toBe("no-press");
        expect(heard({ pressed: "true" as unknown as boolean })).toBe("no-press");
    });

    it("(iii) is ignored for an account the registry does not list for the account in use now", () => {
        expect(asked({ listed: ["treasury"] })).toBe("not-listed");
        expect(asked({ listed: [] })).toBe("not-listed");
    });

    it("(iv) is ignored for an account the person could act as before the frame was up, and where the dock did not know then", () => {
        expect(asked({ account: "treasury" })).toBe("not-made-here");
        expect(asked({ listedAtLoad: ["treasury", "ourteam12"] })).toBe("not-made-here");
        expect(asked({ listedAtLoad: undefined })).toBe("not-made-here");
    });

    it("is ignored when it names no account", () => {
        expect(heard({ account: undefined })).toBe("bad-ask");
        expect(heard({ account: "" })).toBe("bad-ask");
        expect(heard({ account: 7 })).toBe("bad-ask");
        expect(heard({ account: 'a"b' })).toBe("bad-ask");
    });
});

// LONG NAMES (gofractally/psibase#2608, #2718 item 8). A name has up to 24 characters, and a name whose code does not
// fit its account's number is HASHED: the text of the number is `#...`, not the name. Which name is which is the
// coder's word, checked first and not assumed.
const HASHED = "tkbznonku";
const READABLE = "tkaghnhqw";
/** The text of an account's NUMBER, as a query of a service answers an account: `#...` for a hashed one. */
const idText = (name: string) => accountName(accountNumber(name));
const LONGEST = "abcdefghijklmnopqrstuvwx";

describe("an ask to go on as an account whose name is long, or is not read back from its number", () => {
    it("has names of the kinds the tests say, by the tree's own coder", () => {
        expect(accountNumber(HASHED) >> 63n).toBe(1n);
        expect(idText(HASHED)).toMatch(/^#[a-z2-7]{13}$/);
        expect(accountNumber(READABLE) >> 63n).toBe(0n);
        expect(idText(READABLE)).toBe(READABLE);
        expect(accountNumber(LONGEST) >> 63n).toBe(1n);
    });

    it("is heard for a name of up to 24 characters, hashed or not", () => {
        expect(heard({ account: HASHED })).toEqual({ account: HASHED });
        expect(heard({ account: READABLE })).toEqual({ account: READABLE });
        expect(heard({ account: "a".repeat(19) })).toEqual({ account: "a".repeat(19) });
        expect(heard({ account: LONGEST })).toEqual({ account: LONGEST });
        expect(heard({ account: "our-team-of-2026-treasur" })).toEqual({ account: "our-team-of-2026-treasur" });
        // (A digit may be first: the chain's own rule.)
        expect(heard({ account: "1ourteam" })).toEqual({ account: "1ourteam" });
    });

    it("is a bad ask for what is no name: 25 characters, a capital, the text of a number, a hyphen where none may be", () => {
        expect(heard({ account: LONGEST + "y" })).toBe("bad-ask");
        expect(heard({ account: "Tkbznonku" })).toBe("bad-ask");
        expect(heard({ account: "tkbznonkU" })).toBe("bad-ask");
        // (The text of a hashed account's number names the account to a program, never to a person: a page asks by the name.)
        expect(heard({ account: idText(HASHED) })).toBe("bad-ask");
        expect(heard({ account: "#" + HASHED })).toBe("bad-ask");
        expect(heard({ account: "ourteam-" })).toBe("bad-ask");
        expect(heard({ account: "our--team" })).toBe("bad-ask");
        expect(heard({ account: "-ourteam" })).toBe("bad-ask");
        expect(heard({ account: "ourteam+1" })).toBe("bad-ask");
    });

    // THE REGISTRY AND THE ACCOUNTS SERVICE ANSWER AN ACCOUNT AS THE TEXT OF ITS NUMBER. What is asked is compared
    // with what they list BY NUMBER, so the account is the same account whichever of its two texts a list holds.
    it("(iii) is honoured for a hashed account the registry lists, as its name or as the text of its number", () => {
        expect(asked({ account: HASHED, listed: ["treasury", HASHED] })).toBe("enter");
        expect(asked({ account: HASHED, listed: ["treasury", idText(HASHED)] })).toBe("enter");
        expect(asked({ account: LONGEST, listed: [idText(LONGEST)], listedAtLoad: [] })).toBe("enter");
        // (Another hashed account is another account.)
        expect(asked({ account: HASHED, listed: ["treasury", idText(LONGEST)] })).toBe("not-listed");
        expect(asked({ account: HASHED, listed: ["treasury"] })).toBe("not-listed");
    });

    it("(iv) is ignored for a hashed account the person could act as before the frame was up, whichever text the note holds", () => {
        expect(asked({ account: HASHED, listed: [HASHED], listedAtLoad: ["treasury", HASHED] })).toBe("not-made-here");
        expect(asked({ account: HASHED, listed: [HASHED], listedAtLoad: ["treasury", idText(HASHED)] })).toBe("not-made-here");
        expect(asked({ account: HASHED, listed: [idText(HASHED)], listedAtLoad: [idText(HASHED)] })).toBe("not-made-here");
        expect(asked({ account: HASHED, listed: [idText(HASHED)], listedAtLoad: [idText(LONGEST)] })).toBe("enter");
    });

    it("(i) holds the frame's app to the account's auth service by number", () => {
        const service = "our-own-auth-service";
        expect(accountNumber(service) >> 63n).toBe(1n);
        expect(asked({ app: service, authService: idText(service) })).toBe("enter");
        expect(asked({ app: service, authService: service })).toBe("enter");
        expect(asked({ app: service, authService: idText(LONGEST) })).toBe("not-its-auth-service");
        expect(asked({ app: "auth-multi", authService: idText(service) })).toBe("not-its-auth-service");
        // (What is no account is the same as nothing.)
        expect(asked({ app: "", authService: "" })).toBe("not-its-auth-service");
        expect(asked({ app: "Auth-multi", authService: "Auth-multi" })).toBe("not-its-auth-service");
    });

    it("steps into the registry's own row of the account, found by number", () => {
        const rows = [{ account: "treasury" }, { account: idText(HASHED) }, { account: READABLE }];
        expect(listedRow(rows, HASHED)).toBe(rows[1]);
        expect(listedRow(rows, READABLE)).toBe(rows[2]);
        expect(listedRow(rows, "treasury")).toBe(rows[0]);
        expect(listedRow(rows, LONGEST)).toBeUndefined();
        expect(listedRow([{ account: HASHED }], HASHED)).toEqual({ account: HASHED });
        // (What is no account finds no row, though a row be as bad.)
        expect(listedRow([{ account: "" }], "")).toBeUndefined();
        expect(listedRow([{ account: "No Name" }], "No Name")).toBeUndefined();
    });
});

describe("the dock's note of what was listed when a frame was made", () => {
    it("is what was known then, and never what is listed later", () => {
        const notes = makeLoadNotes<number>();
        notes.made(1, "alice", ["treasury"]);
        notes.known("alice", ["treasury", "ourteam12"]);
        expect(notes.of(1, "alice")).toEqual(["treasury"]);
    });
    it("is the first list known afterwards where none was known then, for the same account in use only", () => {
        const notes = makeLoadNotes<number>();
        notes.made(1, "alice", undefined);
        expect(notes.of(1, "alice")).toBeUndefined();
        notes.known("bob", ["bobs"]);
        expect(notes.of(1, "alice")).toBeUndefined();
        notes.known("alice", ["treasury"]);
        notes.known("alice", ["treasury", "ourteam12"]);
        expect(notes.of(1, "alice")).toEqual(["treasury"]);
        // (Asked as another account in use: the note is not that account's.)
        expect(notes.of(1, "treasury")).toBeUndefined();
        notes.gone(1);
        expect(notes.of(1, "alice")).toBeUndefined();
    });
});

describe("the dock's wiring of the ask (main.ts, by its text)", () => {
    const main = fs.readFileSync(path.resolve(__dirname, "main.ts"), "utf8");
    const body = main.slice(main.indexOf("const enterAskedBy = "), main.indexOf("/** Back to a point on the path"));
    it("takes the frame from the window the message came from, after pages that left and approval pages were turned away", () => {
        const listener = main.slice(main.indexOf("// What a frame may say. Anything else is ignored."));
        const at = listener.indexOf("case ENTER_ACCOUNT:");
        expect(at).toBeGreaterThan(0);
        expect(listener.slice(at, at + 200)).toContain("return enterAskedBy(page, m);");
        // (Both guards stand before the switch the case is in.)
        expect(listener.indexOf("const page = pageOfWindow(event.source);")).toBeLessThan(at);
        expect(listener.indexOf("if (!page || event.origin !== originOf(page.app, here)) return;")).toBeLessThan(at);
        expect(listener.indexOf("if (page.asked) {")).toBeLessThan(at);
        expect(listener.indexOf('if (left.has(app) && m.type !== "go") return;')).toBeLessThan(at);
        expect(body).toContain("frame: { inFront: page.app === active, approval: !!page.asked, left: left.has(page.app) },");
    });
    it("reads the press from the browser as the message arrives, the list of now from the registry, and its own note of the frame's load", () => {
        expect(body).toContain("pressed: pressedNow(navigator),");
        // (Before anything is awaited.)
        expect(body.indexOf("pressedNow(navigator)")).toBeLessThan(body.indexOf("Promise.all"));
        expect(body).toContain("const listedAtLoad = loadNotes.of(page.id, of);");
        expect(body).toContain("Promise.all([roles.rolesOf(of), roles.authServiceOf(heard.account)])");
        expect(body).toContain("enterAsked({ app: page.app, account: heard.account, authService, listed: now.map((r) => r.account), listedAtLoad })");
    });
    // FOUND ON A NODE: the page that asked is in front when the dock goes on as the account. Its frame goes with
    // every frame, and it came up again only if NO app was noted as in front: it still was, so the stage stayed
    // empty under the app's title (after "Switch to it", and after the menu's row with any app up).
    it("loads the page that was in front afresh as the account, though it is still the app noted as in front", () => {
        const changed = main.slice(main.indexOf("const roleChanged = "), main.indexOf("/** One role deeper"));
        expect(changed.indexOf("const front = active;")).toBeLessThan(changed.indexOf("    unloadAll();\n"));
        const after = changed.slice(changed.indexOf("void sayRole().then("));
        expect(after).toContain("if (front && (!active || (active === front && !frames.has(front)))) show(front, at, false);");
        // (Nothing else shows it: the one line above is the only `show` of the step.)
        expect(changed.split("show(").length).toBe(2);
    });
    it("goes on by the menu's own step, and by nothing else", () => {
        expect(body).toContain('if (step !== "enter") return ignored(step);');
        expect(body).toContain("enterListed(as, of, heard.account, now);");
        expect(body).not.toContain("rolePath =");
        const menu = main.slice(main.indexOf("const enterRole = "), main.indexOf("const enterListed = "));
        expect(menu).toContain("enterListed(as, of, account, now);");
        // (The row stepped into is the registry's own of that account, found by number: enter-ask.ts `listedRow`.)
        const step = main.slice(main.indexOf("const enterListed = "), main.indexOf("const enterAskedBy = "));
        expect(step).toContain("const fresh = listedRow(now, account);");
        expect(step).not.toContain("r.account === account");
        // Only the account creation frame waits for a fresh note. Record it before navigation starts.
        expect(main).toContain("if (who && !creator) loadNotes.made(id, inUse(who, rolePath), listedNow());");
        expect(main).toContain("app === OWNED_AUTH");
        expect(main).toContain("if (listed) loadNotes.made(id, of, listed);\n                    start(path);");
    });
});

describe("an app opens the owned-account creation page before the menu has been read", () => {
    it("waits for a full baseline and preserves the original list through later registry reads", async () => {
        const notes = makeLoadNotes<number>();
        let answer!: (rows: { account: string }[]) => void;
        const opened = vi.fn((listed: string[] | undefined) => notes.made(7, "alice", listed));
        const pending = startCreation(() => new Promise((resolve) => { answer = resolve; }), () => true, opened);
        notes.known("alice", []);
        expect(opened).not.toHaveBeenCalled();
        answer([{ account: "already" }]);
        await pending;
        expect(opened).toHaveBeenCalledOnce();
        notes.known("alice", ["already", "newshop"]);
        const check = (account: string) => enterAsked({ app: "auth-delg", account, authService: "auth-delg", listed: ["already", "newshop"], listedAtLoad: notes.of(7, "alice") });
        expect(check("already")).toBe("not-made-here");
        expect(check("newshop")).toBe("enter");
    });

    it("does not start a page for an old frame or an account no longer in use", async () => {
        const opened = vi.fn();
        let current = true;
        const pending = startCreation(async () => [], () => current, opened);
        current = false;
        await pending;
        expect(opened).not.toHaveBeenCalled();
    });

    it("distinguishes a known empty baseline from an unavailable or incomplete one", async () => {
        const opened = vi.fn();
        await startCreation(async () => [], () => true, opened);
        await startCreation(async () => { throw Error("offline"); }, () => true, opened);
        await startCreation(async () => [{ account: "already", more: true }], () => true, opened);
        expect(opened.mock.calls).toEqual([[[]], [undefined], [undefined]]);
    });

    it("a timed-out read never supplies a late baseline", async () => {
        vi.useFakeTimers();
        try {
            let answer!: () => void;
            const opened = vi.fn();
            const pending = startCreation(() => new Promise((resolve) => { answer = () => resolve([]); }), () => true, opened);
            await vi.advanceTimersByTimeAsync(10000);
            await pending;
            answer();
            await vi.runAllTimersAsync();
            expect(opened.mock.calls).toEqual([[undefined]]);
        } finally {
            vi.useRealTimers();
        }
    });
});
