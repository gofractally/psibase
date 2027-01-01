// A SESSION THE KEY STORE SETS AT AN APP'S HOST GETS ITS LINE IN THE SIGN-IN PAGES' RECORD, BY THE FRAME THAT CARRIED
// THE REQUEST (host/session-line.ts, supervisor.ts `sessionAnswered`, plugin/plugin-host.ts `sendRequest`;
// gofractally/psibase#3742).
//
// The dock's sign-out ends the sessions that record lists for the account that leaves (host/sign-out.ts). `host`'s
// own page that connects an account made a session through the plugins (host:login `login-to-app`) and wrote no
// line: the sign-out left that host answering as the account. What is held here:
//   - the line is written for a session the key store sets, whichever page had it set, and it names the account of
//     THAT session (a second account's log-in names the second);
//   - the real sign-out, over the record that is left, ASKS for that session to be ended. The door it asks only
//     records here: that the session is then ended, and when it is not, is host/sign-out.ts `endSessionAs`, held by
//     its own cases (host/sign-out-person.test.ts, "ending the account's session at another app");
//   - the line is written where the node answered, not where the call began or ended well: a log-in that fails
//     before anything is asked of the node has none, a plugin that fails after the cookie was set has it;
//   - nothing else writes one, and nothing takes one away: a token the node refused, a request of another value
//     than the one the key store handed over, a request to another host, a caller that is not the key store's, a
//     call that names no account or no token;
//   - this host's own session has no line, as before;
//   - WHERE IT IS WRITTEN AND WHERE NOT (host/session-line.ts `writesLineHere`): a frame that finds the sign-in
//     pages' mark writes it; a frame kept apart from them, under a page that is not an app's page the dock shows,
//     writes NOTHING under the record's name, and the app's own "Log out" there still notes the app for the sign-in
//     pages. (Kept apart UNDER the dock: supervisor-dock-seed.test.ts, its last case.)
//
// THE FRAME IS THE REAL ONE (`Supervisor`, its `call`, the plugins' host and its `sendRequest`); the plugins and the
// node's cookie door are played (test/played-key-store.ts says how). The cases above the last group run in a window
// that is the top of its tab: the storage it sees is the pages' own by that alone (signed-mark.ts `seesOwnPage`).
// In the last group this window is A FRAME: another window is at the top, and the browser's list of the pages above
// it is the case's.
import { type Played, RECORD, SUPERVISOR_ORIGIN, frameOver, originOf, playDoors, played, recordedApps } from "@/test/played-key-store";
import { mockParentReplies } from "@/test/supervisor-test-harness";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { browserDoors, signOutOf } from "./host/sign-out";
import { markOwnPage } from "./signed-mark";
import type { Supervisor } from "./supervisor";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

vi.mock("./utils", () => ({
    networkNamePromise: Promise.resolve("network"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "network",
    chainId: "chain-id",
    isEmbedded: true,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (origin: string) => new URL(origin).hostname.split(".")[0],
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));

const top = Object.getOwnPropertyDescriptor(window, "top");
const listed = Object.getOwnPropertyDescriptor(window.location, "ancestorOrigins");

describe("a session the key store sets at an app's host, and the sign-in pages' record", () => {
    let world: Played;
    let supervisor: Supervisor;
    let replies: Map<string, unknown>;
    let calls = 0;

    /** A page at `origin` calls a plugin of `host`: the id its answer is kept under. */
    const call = async (origin: string, plugin: string, intf: string, method: string, params: unknown[]): Promise<string> => {
        const id = `call-${++calls}`;
        await supervisor.entry(origin, id, { service: "host", plugin, intf, method, params });
        return id;
    };
    /** `host`'s own page connects `account`, as its row's press does. */
    const connect = (account: string) => call(originOf("host"), "login-prompt", "api", "connect-account", [account]);
    /** The frame's own taking up of a sign-in for `app`: the plugins are told it is entered as `account`, as this origin's own page tells them (supervisor.ts `seedFromVault`). */
    const takeUp = (app: string, account: string) => call(SUPERVISOR_ORIGIN, "login", "admin", "adopt-vault-account-for", [app, account]);
    /**
     * THIS WINDOW AS A FRAME: another window is at the top, and the browser lists the pages above this one as `above`
     * (the nearest first). `marked`: a page of this origin, opened as a page, left its mark in the storage this frame
     * sees (it is left first, while this window is still the top of its tab); not `marked`: the frame is kept apart.
     */
    const asFrame = (above: string[], marked: boolean) => {
        if (marked) markOwnPage();
        Object.defineProperty(window, "top", { configurable: true, value: { name: "the page at the top" } });
        Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: above });
    };
    /** The record as a browser has it where the sign-in pages wrote `apps` (no account is listed: nothing is taken up for a page). */
    const recorded = (apps: Record<string, string>) => window.localStorage.setItem(RECORD, JSON.stringify({ accounts: [], apps }));
    /** The dock's sign-out, the real one, where the key store says the dock is entered as `account`: the sessions it asked to be ended. */
    const dockSignsOut = async (account: string): Promise<[string, string][]> => {
        const ends: [string, string][] = [];
        const nothing = () => undefined;
        const doors = browserDoors(async () => account, async (app, as) => void ends.push([app, as]), nothing, async () => undefined, nothing, nothing, nothing, nothing);
        await signOutOf(originOf("home"), doors);
        return ends;
    };

    beforeEach(() => {
        window.location.href = `${SUPERVISOR_ORIGIN}/`;
        Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR_ORIGIN });
        window.localStorage.clear();
        world = played();
        playDoors(world);
        replies = mockParentReplies();
        supervisor = frameOver(world);
    });
    afterEach(() => {
        vi.restoreAllMocks();
        window.localStorage.clear();
        if (top) Object.defineProperty(window, "top", top);
        else delete (window as unknown as { top?: unknown }).top;
        if (listed) Object.defineProperty(window.location, "ancestorOrigins", listed);
        else delete (window.location as unknown as { ancestorOrigins?: unknown }).ancestorOrigins;
    });

    it("`host`'s own page connects an account (host:login `login-to-app`): the node set the session, and the record says `host` is entered as it", async () => {
        await connect("alice");
        expect({ posted: world.posted, apps: recordedApps() }).toEqual({ posted: [{ app: "host", name: "SESSION", valued: true, status: 200 }], apps: { host: "alice" } });
    });

    it("THE DOCK'S SIGN-OUT THEN ASKS FOR IT TO BE ENDED: over the record that connecting left, the real sign-out as that account asks its door for the session at `host` (the door here records what it is asked)", async () => {
        recorded({ home: "alice" });
        await connect("alice");
        expect(await dockSignsOut("alice")).toEqual([
            ["host", "alice"],
            ["supervisor", "alice"],
        ]);
    });

    it("TWO ACCOUNTS: the second's log-in leaves the line naming the second, and the second's sign-out of the dock asks for that session to be ended", async () => {
        recorded({ home: "bob" });
        await connect("alice");
        await connect("bob");
        const apps = recordedApps();
        expect({ apps, ends: await dockSignsOut("bob") }).toEqual({
            apps: { home: "bob", host: "bob" },
            ends: [
                ["host", "bob"],
                ["supervisor", "bob"],
            ],
        });
    });

    it("THE LOG-IN FAILS BEFORE ANYTHING IS ASKED OF THE NODE (no key signs it): the page is told of the failure, no request reached a cookie door, and no record is written", async () => {
        world.signIn = () => {
            throw new Error("played: no key signs this log-in");
        };
        const id = await connect("alice");
        expect({ told: (replies.get(id) as Error | undefined)?.message, posted: world.posted, record: window.localStorage.getItem(RECORD) }).toEqual({
            told: "played: no key signs this log-in",
            posted: [],
            record: null,
        });
    });

    it("THE PLUGIN FAILS AFTER THE COOKIE WAS SET: the page is told of the failure, the key store recorded no log-in, and the line is there", async () => {
        world.afterCookie = () => {
            throw new Error("played: failed after the cookie was set");
        };
        const id = await connect("alice");
        expect({ told: (replies.get(id) as Error | undefined)?.message, entered: world.entered.host, apps: recordedApps() }).toEqual({
            told: "played: failed after the cookie was set",
            entered: undefined,
            apps: { host: "alice" },
        });
    });

    it("THE NODE TAKES NEITHER THE KEPT TOKEN NOR A NEW ONE (403 twice): no session was set, no line is written, and the line that stood is as it was", async () => {
        recorded({ host: "carol" });
        world.kept.set("alice at host", "made-up-kept-session");
        world.door = () => 403;
        await connect("alice");
        expect({ answered: world.posted.map((one) => one.status), apps: recordedApps() }).toEqual({ answered: [403, 403], apps: { host: "carol" } });
    });

    it("A `set-session` OF NO TOKEN (an empty value is the door's way to take a cookie away), answered 2xx: no line", async () => {
        recorded({ favor: "carol" });
        await call(originOf("host"), "auth", "api", "set-session", ["alice", "favor", ""]);
        expect({ posted: world.posted, apps: recordedApps() }).toEqual({ posted: [{ app: "favor", name: "SESSION", valued: false, status: 200 }], apps: { favor: "carol" } });
    });

    it("A REQUEST OF ANOTHER VALUE THAN THE ONE THE KEY STORE HANDED OVER, inside its own call and answered 2xx: no line", async () => {
        recorded({ host: "carol" });
        world.posts = { value: "a-value-the-key-store-did-not-make" };
        await connect("alice");
        expect({ posted: world.posted, apps: recordedApps() }).toEqual({ posted: [{ app: "host", name: "SESSION", valued: true, status: 200 }], apps: { host: "carol" } });
    });

    it("A REQUEST TO ANOTHER APP'S HOST THAN THE CALL NAMES, answered 2xx: no line for either app", async () => {
        recorded({ host: "carol" });
        world.posts = { app: "shop" };
        await connect("alice");
        expect({ posted: world.posted, apps: recordedApps() }).toEqual({ posted: [{ app: "shop", name: "SESSION", valued: true, status: 200 }], apps: { host: "carol" } });
    });

    it("A CALLER THAT IS NOT THE KEY STORE'S (another app's page calls host:auth's `set-session` itself), answered 2xx: no line", async () => {
        recorded({ favor: "carol" });
        await call(originOf("evil"), "auth", "api", "set-session", ["alice", "favor", "a-value-of-its-own"]);
        expect({ posted: world.posted, apps: recordedApps() }).toEqual({ posted: [{ app: "favor", name: "SESSION", valued: true, status: 200 }], apps: { favor: "carol" } });
    });

    it("A CALL THAT NAMES NO ACCOUNT, answered 2xx: the line that stood is not taken away (the empty name is the record's word for an app that was left)", async () => {
        recorded({ favor: "carol" });
        await call(originOf("host"), "auth", "api", "set-session", ["", "favor", "some-value"]);
        expect({ posted: world.posted, apps: recordedApps() }).toEqual({ posted: [{ app: "favor", name: "SESSION", valued: true, status: 200 }], apps: { favor: "carol" } });
    });

    it("THIS HOST'S OWN SESSION (the sign-in pages sign it in as each account they bring): set by the same call, and the record lists it no more than before", async () => {
        await takeUp("supervisor", "alice");
        expect({ posted: world.posted, record: window.localStorage.getItem(RECORD) }).toEqual({ posted: [{ app: "supervisor", name: "SESSION", valued: true, status: 200 }], record: null });
    });

    describe("WHERE THE LINE IS WRITTEN: this window as a frame, under the pages the browser lists above it", () => {
        it("A FRAME THAT FINDS THE SIGN-IN PAGES' MARK, under `host`'s own page at the top of a tab: the line is written, into the record the pages read", async () => {
            asFrame([originOf("host")], true);
            await connect("alice");
            expect({ posted: world.posted, apps: recordedApps() }).toEqual({ posted: [{ app: "host", name: "SESSION", valued: true, status: 200 }], apps: { host: "alice" } });
        });

        it("A FRAME KEPT APART (no mark in the storage it sees), under an app's own page, and under the dock's own page: the node sets the session, and NOTHING is under the record's name", async () => {
            for (const app of ["favor", "home"]) {
                asFrame([originOf(app)], false);
                await takeUp(app, "alice");
                expect({ app, posted: world.posted[world.posted.length - 1], record: window.localStorage.getItem(RECORD) }).toEqual({ app, posted: { app, name: "SESSION", valued: true, status: 200 }, record: null });
            }
        });

        it('THE APP\'S OWN "Log out" IN THAT FRAME, after that log-in, by the real sign-out over that same storage: THE APP IS NOTED FOR THE SIGN-IN PAGES, and nothing is under the record\'s name', async () => {
            asFrame([originOf("favor")], false);
            await takeUp("favor", "alice");
            const noted: [string, string | undefined][] = [];
            const nothing = () => undefined;
            const doors = browserDoors(async () => "alice", async () => undefined, nothing, async () => undefined, (app, account) => void noted.push([app, account]), nothing, nothing, nothing);
            expect({ done: await signOutOf(originOf("favor"), doors), noted, record: window.localStorage.getItem(RECORD) }).toEqual({ done: true, noted: [["favor", undefined]], record: null });
        });
    });
});
