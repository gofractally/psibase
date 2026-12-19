// "Switch to it": when the dock goes on as an account a page asks for (enter-ask.ts). Each condition alone refuses.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { enterAsked, enterHeard, makeLoadNotes } from "./enter-ask";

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
    // every frame, and it comes up again only if no app is in front by then: with the app still noted as in front,
    // the stage stayed empty under the app's title (after "Switch to it", and after the menu's row with any app up).
    it("has no app in front while the frame is asked, so that the page that was in front is loaded afresh as the account", () => {
        const changed = main.slice(main.indexOf("const roleChanged = "), main.indexOf("/** One role deeper"));
        const cleared = changed.indexOf("    active = undefined;\n");
        expect(cleared).toBeGreaterThan(changed.indexOf("    unloadAll();\n"));
        expect(cleared).toBeLessThan(changed.indexOf("void sayRole().then("));
        // (Noted before it is cleared, and shown where nothing else was opened meanwhile.)
        expect(changed.indexOf("const front = active;")).toBeLessThan(cleared);
        expect(changed).toContain("if (front && !active) show(front, at, false);");
    });
    it("goes on by the menu's own step, and by nothing else", () => {
        expect(body).toContain('if (step !== "enter") return ignored(step);');
        expect(body).toContain("enterListed(as, of, heard.account, now);");
        expect(body).not.toContain("rolePath =");
        const menu = main.slice(main.indexOf("const enterRole = "), main.indexOf("const enterListed = "));
        expect(menu).toContain("enterListed(as, of, account, now);");
        // (A frame's note is taken as it is made, from what the dock holds then.)
        expect(main).toContain("if (who) loadNotes.made(nextPage, inUse(who, rolePath), listedNow());\n    pages.set(nextPage++, { app, frame });");
    });
});
