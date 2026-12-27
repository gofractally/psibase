// WHO WRITES THE BROWSER'S MARK BY THE RECORD (gofractally/psibase#3415). The mark (../signed-mark.ts: a cookie that
// says "1") is what a start of the page goes by: with it one quiet round at the sign-in pages brings the account
// back, without it none is made. The record's writers (./device.ts) set and deleted it by the record they had just
// written, WHOEVER'S STORAGE THAT WAS. A frame kept apart under the dock's page keeps a copy of its own under the
// record's name; after a return that copy lists no account, and an app opened in the dock (supervisor.ts
// `seedFromDock`, which records the choice) deleted the mark by it.
//
// THE RULE HELD HERE: a document whose storage is not the sign-in pages' own neither sets nor deletes the mark by a
// record that is only its own. A document that sees their storage does both, as before. The arriving frame's own
// line, the sign-out's notes and the page that takes them up are as they were.
//
// Each test is one browser, as in ../signed-mark.test.ts: what its pages and frames keep is this window's storage and
// cookies, and "a frame" is this window with another window at the top. The cookies are kept by a jar of this file's
// (as in ../left-list.test.ts): each line's name and value, and a name written with `Max-Age=0` removed at once.
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";

import { forgetArrival, keepArrival } from "../arrived-list";
import { browserDoors, keyNotes, notes, signOutOf } from "../host/sign-out";
import { forgetKeyStands, forgetLeft, noteAskerLeft, noteKeyStands, noteLeft, noteSignedOut, takeLeft, takeSignedOut, takeUpLeft } from "../left-list";
import { markOwnPage, markSigned, signed } from "../signed-mark";
import { accountFor, appsEnteredAs, clearDevice, dropFromDevice, loadDevice, markSignedOut, rememberChoice, rememberOnDevice } from "./device";

const KEY = "psibase.accounts.v1";
const HOME = "https://home.net.test";
const CONFIG = "https://config.net.test";
const MINE = "https://supervisor.net.test";

const keep = (record: unknown) => window.localStorage.setItem(KEY, JSON.stringify(record));
const kept = () => JSON.parse(window.localStorage.getItem(KEY) ?? "null");
/** An account as the sign-in pages list one. */
const alice = { name: "alice", ownerSeq: "0", activeSeq: "0" } as Parameters<typeof rememberOnDevice>[0];

const jar = new Map<string, string>();
const top = Object.getOwnPropertyDescriptor(window, "top");
/** This document is a page of its own: the top of its tab. */
const asPage = () => void Object.defineProperty(window, "top", { configurable: true, value: window });
/** This document is framed: another window is at the top. */
const asFrame = () => void Object.defineProperty(window, "top", { configurable: true, value: { name: "the page above" } });
/** A page of this origin signed the browser in, and THIS document is a frame kept apart from it: it sees the cookie, and nothing the page stored. */
const keptApartSignedIn = () => {
    asPage();
    markSigned(true);
    window.localStorage.clear();
    asFrame();
};

beforeAll(() => {
    Object.defineProperty(document, "cookie", {
        configurable: true,
        get: () => [...jar].map(([name, value]) => `${name}=${value}`).join("; "),
        set: (line: string) => {
            const [pair, ...attributes] = line.split("; ");
            const at = pair.indexOf("=");
            if (attributes.includes("Max-Age=0")) jar.delete(pair.slice(0, at));
            else jar.set(pair.slice(0, at), pair.slice(at + 1));
        },
    });
});
afterAll(() => void delete (document as unknown as { cookie?: string }).cookie);
beforeEach(() => {
    jar.clear();
    window.localStorage.clear();
});
afterEach(() => {
    if (top) Object.defineProperty(window, "top", top);
    else delete (window as unknown as { top?: unknown }).top;
});

describe("a frame kept apart from the sign-in pages writes the copy it has, and leaves the browser's mark as it is", () => {
    it("AN APP OPENED IN THE DOCK AFTER A RETURN (`rememberChoice` in a frame whose own copy lists nobody), the browser signed in: the choice is in its copy, and THE MARK STANDS", () => {
        keptApartSignedIn();
        rememberChoice("config", "alice");
        expect(kept()).toEqual({ accounts: [], apps: { config: "alice" } });
        expect(signed()).toBe(true);
    });

    it("the same frame, ITS COPY LISTING AN ACCOUNT, in a browser that is NOT signed in: the choice is in its copy, and the mark is not set by it", () => {
        asFrame();
        keep({ accounts: [{ name: "alice" }], current: "alice", apps: { home: "alice" } });
        rememberChoice("config", "alice");
        expect(kept().apps).toEqual({ home: "alice", config: "alice" });
        expect(signed()).toBe(false);
    });

    it("ITS COPY FORGOTTEN WHOLE (`clearDevice`): the copy is gone, and the mark stands", () => {
        keptApartSignedIn();
        keep({ accounts: [], apps: { config: "alice" } });
        clearDevice();
        expect(window.localStorage.getItem(KEY)).toBeNull();
        expect(signed()).toBe(true);
    });
});

describe("a document that sees the sign-in pages' own storage sets and deletes the mark by their record, as before", () => {
    it("A PAGE AT THE TOP: an account remembered sets it; the last account dropped deletes it", () => {
        asPage();
        rememberOnDevice(alice, true);
        expect(signed()).toBe(true);
        dropFromDevice("alice");
        expect(signed()).toBe(false);
    });

    it("A FRAME THAT FINDS THE PAGES' MARK (a browser that shares a framed origin's storage with its pages): the same", () => {
        asPage();
        markOwnPage();
        asFrame();
        rememberOnDevice(alice, true);
        expect(signed()).toBe(true);
        dropFromDevice("alice");
        expect(signed()).toBe(false);
    });

    it("THE RECORD FORGOTTEN WHOLE (`clearDevice`), at the top and in a frame that shares the pages' storage: the mark is deleted", () => {
        asPage();
        rememberOnDevice(alice, true);
        clearDevice();
        expect(signed()).toBe(false);
        rememberOnDevice(alice, true);
        asFrame();
        expect(signed()).toBe(true);
        clearDevice();
        expect(signed()).toBe(false);
    });
});

describe("the arriving frame, kept apart under the dock's page, sets the mark by its own line", () => {
    it("AN ACCOUNT ARRIVES (`keepArrival`): the mark is set, though this storage is not the pages'; an app the dock then shows (`rememberChoice`) is in the copy, and leaves the mark set", () => {
        asFrame();
        keepArrival({ app: "home", account: "alice", credentialId: "cred", proof: { key: "3036", exp: Math.floor(Date.now() / 1000) + 100, sig: "00" } }, true, true);
        expect(signed()).toBe(true);
        rememberChoice("config", "alice");
        expect(kept().apps).toEqual({ home: "alice", config: "alice" });
        expect(signed()).toBe(true);
    });
});

describe("a sign-out done by a frame kept apart writes its copy and its note, and never the mark", () => {
    /** The doors as both of the supervisor's frames wire them (../main.ts, ../host-entry.ts). The key store says `said`; the vault's frame and the hosts answer that it was done. */
    const doors = (said: string | undefined) =>
        browserDoors(
            async () => said,
            async () => undefined,
            forgetLeft,
            async () => undefined,
            notes(noteLeft, noteSignedOut),
            forgetArrival,
            // (The two doors the sign-out has besides, wired as host/sign-out-frame.ts wires them: what is noted of the
            // account's key, and that the dock was left. What they say is held in host/sign-out.test.ts.)
            keyNotes(noteKeyStands, forgetKeyStands),
            noteAskerLeft,
        );

    it('THE DOCK\'S "Sign out" AFTER A RETURN WITH AN APP OPENED (this frame\'s copy names nobody for the dock; the key store names the account): the copy is written, the mark is as it was, and THE ACCOUNT IS NOTED for the sign-in pages', async () => {
        keptApartSignedIn();
        keep({ accounts: [], apps: { config: "alice" } });
        await signOutOf(HOME, doors("alice"), MINE);
        expect(kept()).toEqual({ accounts: [], apps: { config: "", home: "" } });
        expect(signed()).toBe(true);
        expect(takeSignedOut()).toEqual(["alice"]);
    });

    it('AN APP\'S OWN "Log out" IN THE DOCK (this frame\'s copy says the app is entered as the account): the copy says the app was left, and the mark is as it was', async () => {
        keptApartSignedIn();
        keep({ accounts: [], apps: { config: "alice" } });
        await signOutOf(CONFIG, doors("alice"), MINE);
        expect(kept()).toEqual({ accounts: [], apps: { config: "" } });
        expect(signed()).toBe(true);
    });

    it('AN APP\'S OWN "Log out" UNDER THE APP\'S PAGE (no copy of the record here): THE APP IS NOTED for the sign-in pages', async () => {
        keptApartSignedIn();
        await signOutOf(CONFIG, doors("alice"), MINE);
        expect(takeLeft()).toEqual(["config"]);
    });
});

describe("a sign-in page takes the note up at the top (`takeUpLeft`, wired as sign-in/main.ts wires it): the mark stands, and names nobody to go on as", () => {
    it("THE ONLY ACCOUNT OF THIS BROWSER SIGNED OUT OF THE DOCK: the dock and its other app are left, it stays listed and is marked as signed out, THE MARK STANDS, and the dock is entered as nobody", () => {
        asPage();
        keep({ accounts: [{ name: "alice", ownerSeq: "0", activeSeq: "0", held: true }], current: "alice", apps: { home: "alice", config: "alice" } });
        markSigned(true);
        noteSignedOut("alice");
        takeUpLeft({ entered: appsEnteredAs, leave: (app) => rememberChoice(app, undefined), mark: (account) => markSignedOut(account, true) });
        expect(kept().apps).toEqual({ home: "", config: "" });
        expect(loadDevice().accounts.map((a) => [a.name, a.signedOut])).toEqual([["alice", true]]);
        expect(signed()).toBe(true);
        expect(accountFor("home")).toBe("");
    });
});
