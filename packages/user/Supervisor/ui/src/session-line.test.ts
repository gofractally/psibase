// A SESSION THE KEY STORE SETS AT AN APP'S HOST GETS ITS LINE IN THE SIGN-IN PAGES' RECORD, BY THE FRAME THAT CARRIED
// THE REQUEST (host/session-line.ts, supervisor.ts `sessionAnswered`, plugin/plugin-host.ts `sendRequest`;
// gofractally/psibase#3742).
//
// The dock's sign-out ends the sessions that record lists for the account that leaves (host/sign-out.ts). `host`'s
// own page that connects an account made a session through the plugins (host:login `login-to-app`) and wrote no
// line: the sign-out left that host answering as the account. What is held here:
//   - the line is written for every session the key store sets, whoever called it, and it names the account of THAT
//     session (a second account's log-in names the second);
//   - the real sign-out, over the record that is left, ends that session;
//   - the line is written where the node answered, not where the call ended well: a plugin that fails after the
//     cookie was set has it;
//   - nothing else writes one, and nothing takes one away: a token the node refused, a request of another value
//     than the one the key store handed over, a request to another host, a caller that is not the key store's, a
//     call that names no account or no token;
//   - this host's own session has no line, as before.
//
// THE FRAME IS THE REAL ONE (`Supervisor`, its `call`, the plugins' host and its `sendRequest`); the plugins and the
// node's cookie door are played (test/played-key-store.ts says how).
import { type Played, RECORD, SUPERVISOR_ORIGIN, frameOver, originOf, playDoors, played, recordedApps } from "@/test/played-key-store";
import { mockParentReplies } from "@/test/supervisor-test-harness";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { browserDoors, signOutOf } from "./host/sign-out";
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
    });

    it("`host`'s own page connects an account (host:login `login-to-app`): the node set the session, and the record says `host` is entered as it", async () => {
        await connect("alice");
        expect({ posted: world.posted, apps: recordedApps() }).toEqual({ posted: [{ app: "host", name: "SESSION", valued: true, status: 200 }], apps: { host: "alice" } });
    });

    it("THE DOCK'S SIGN-OUT THEN ENDS IT: over the record that connecting left, the real sign-out as that account asks for the session at `host` to be ended", async () => {
        recorded({ home: "alice" });
        await connect("alice");
        expect(await dockSignsOut("alice")).toEqual([
            ["host", "alice"],
            ["supervisor", "alice"],
        ]);
    });

    it("TWO ACCOUNTS: the second's log-in leaves the line naming the second, and the second's sign-out of the dock ends that session", async () => {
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
        await call(SUPERVISOR_ORIGIN, "login", "admin", "adopt-vault-account-for", ["supervisor", "alice"]);
        expect({ posted: world.posted, record: window.localStorage.getItem(RECORD) }).toEqual({ posted: [{ app: "supervisor", name: "SESSION", valued: true, status: 200 }], record: null });
    });
});
