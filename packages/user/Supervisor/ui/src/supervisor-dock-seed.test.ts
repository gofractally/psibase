// UNDER THE DOCK THE LEGACY FRAME ENTERS THE APP AS THE DOCK'S ACCOUNT ITSELF (supervisor.ts `seedFromDock`;
// 2026-12-10: being signed in to Home is enough for every app in the dock, the older supervisor path included).
// What is held here: WHEN it does so (only where the browser lists this frame's ancestors as the app's page and,
// at the top, the dock's; only for the page that embeds this frame; only when the app is not already entered as
// the dock's account; once), and AS WHOM (who `home` is entered as, by the plugins' own word, never a message's).
//
// AND THAT THE DEVICE'S RECORD FOLLOWS, BY THE ONE RULE FOR A SESSION THE KEY STORE SETS (host/session-line.ts;
// gofractally/psibase#3742): `seedFromDock` once wrote the record's line itself, after its log-in. The frame now
// writes it where the node answers the request that set the session, so THE LOG-IN HERE IS THE REAL ONE: the frame's
// own call of host:login, carried to host:auth, whose request leaves through the plugins' host. The plugins and the
// node's cookie door are played (test/played-key-store.ts). UNDER THE DOCK THE LINE IS WRITTEN WHATEVER STORAGE THE
// FRAME SEES (`writesLineHere`): the last case here is the frame kept apart, which finds no mark of the sign-in
// pages and writes its own copy all the same. (Kept apart under any other page it writes none:
// session-line.test.ts.)
import { type Played, RECORD, frameOver, playDoors, played } from "@/test/played-key-store";
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { markSigned, signed } from "./signed-mark";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

const first = (origin: string) => {
    try {
        return new URL(origin).hostname.split(".")[0];
    } catch {
        return undefined;
    }
};
vi.mock("./utils", () => ({
    networkNamePromise: Promise.resolve("network"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "network",
    chainId: "chain-id",
    isEmbedded: true,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (origin: string) => first(origin),
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));

// THE RECORD'S REAL WRITER, LISTENED TO (gofractally/psibase#3415): what it is asked is kept for the cases below, and it
// writes as it does in a browser. No stand-in answers for the line that deleted the browser's mark.
const remembered: [string, string][] = [];
vi.mock("./sign-in/device-store", async (importOriginal) => {
    const real = await importOriginal<typeof import("./sign-in/device-store")>();
    return {
        ...real,
        rememberChoice: (app: string, account: string) => {
            remembered.push([app, account]);
            real.rememberChoice(app, account);
        },
    };
});

const SUPERVISOR = "https://supervisor.psibase.example";
const HOME = "https://home.psibase.example";
const FAVOR = "https://favor.psibase.example";
const OTHER = "https://evil.psibase.example";

type LoginArgs = { service: string; plugin: string; intf: string; method: string; params: unknown[] };

/**
 * A legacy frame whose key store says `entered` (app → account), under the ancestors `above`. `refused`: the node
 * takes no token at any app's cookie door (403). `logins`: each call the frame made for itself, as it was asked;
 * `atLoginEnd`: the device's record as it was kept when each of them ended.
 */
const frame = (above: string[] | undefined, entered: Record<string, string | undefined>, opts: { refused?: boolean } = {}) => {
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: above });
    const world: Played = { ...played(), entered };
    if (opts.refused) world.door = () => 403;
    playDoors(world);
    const supervisor = frameOver(world) as unknown as {
        seedFromDock(origin: string): Promise<void>;
        supervisorCall: (args: { method: string }) => unknown;
        lockedEntry: (origin: string, id: string, args: LoginArgs, since: number) => Promise<unknown>;
    };
    const logins: unknown[][] = [];
    const atLoginEnd: (string | null)[] = [];
    // (Both are listened to and go on as they are: the key store's answers and the log-in are the frame's own calls.)
    vi.spyOn(supervisor, "supervisorCall");
    const login = supervisor.lockedEntry;
    vi.spyOn(supervisor, "lockedEntry").mockImplementation(async (origin, id, args, since) => {
        logins.push([origin, id.startsWith("own-call-"), args.service, args.plugin, args.intf, args.method, ...args.params]);
        await login.call(supervisor, origin, id, args, since);
        atLoginEnd.push(window.localStorage.getItem(RECORD));
    });
    return { supervisor, logins, atLoginEnd, world };
};

describe("the legacy frame under the dock enters the app as the dock's account (`seedFromDock`)", () => {
    beforeEach(() => void (remembered.length = 0));
    afterEach(() => {
        vi.restoreAllMocks();
        // (What the record's writer kept, in this test document's storage.)
        window.localStorage.clear();
    });

    it("an app that is entered as nobody: entered as who `home` is, as this origin's own call, and the device's record follows", async () => {
        const { supervisor, logins } = frame([FAVOR, HOME], { home: "alice" });
        await supervisor.seedFromDock(FAVOR);
        expect(logins).toEqual([[SUPERVISOR, true, "host", "login", "admin", "login-for", "favor", "alice"]]);
        expect(remembered).toEqual([["favor", "alice"]]);
    });

    it("THE RECORD'S LINE IS THE FRAME'S, WRITTEN AS THE NODE ANSWERS: it is there when the log-in's own call ends, and `seedFromDock` writes none after it", async () => {
        const { supervisor, atLoginEnd, world } = frame([FAVOR, HOME], { home: "alice" });
        await supervisor.seedFromDock(FAVOR);
        expect({ answered: world.posted, atLoginEnd: atLoginEnd.map((record) => JSON.parse(record ?? "null")), written: remembered.length }).toEqual({
            answered: [{ app: "favor", name: "SESSION", valued: true, status: 200 }],
            atLoginEnd: [{ accounts: [], apps: { favor: "alice" } }],
            written: 1,
        });
    });

    it("an app entered as ANOTHER account (the dock's account was switched): entered as the dock's", async () => {
        const { supervisor, logins } = frame([FAVOR, HOME], { home: "bob", favor: "alice" });
        await supervisor.seedFromDock(FAVOR);
        expect(logins.map((l) => l.slice(5))).toEqual([["login-for", "favor", "bob"]]);
        expect(remembered).toEqual([["favor", "bob"]]);
    });

    it("already the dock's account: nothing is done; and it is looked at once for a page", async () => {
        const { supervisor, logins } = frame([FAVOR, HOME], { home: "alice", favor: "alice" });
        await supervisor.seedFromDock(FAVOR);
        await supervisor.seedFromDock(FAVOR);
        expect(logins).toEqual([]);
        expect(remembered).toEqual([]);
        expect(supervisor.supervisorCall).toHaveBeenCalledTimes(2);
    });

    it("NOT under the dock: an app's page at its own address, a page framed by another app, the dock not at the top, a browser that lists no ancestors", async () => {
        for (const above of [[FAVOR], [FAVOR, OTHER], [FAVOR, HOME, OTHER], [HOME, FAVOR], undefined]) {
            const { supervisor, logins } = frame(above, { home: "alice", evil: "alice" });
            await supervisor.seedFromDock(FAVOR);
            expect(logins, JSON.stringify(above)).toEqual([]);
            expect(supervisor.supervisorCall, JSON.stringify(above)).not.toHaveBeenCalled();
        }
    });

    it("only for the page that embeds this frame: a caller that is not the browser's first ancestor is not entered", async () => {
        const { supervisor, logins } = frame([FAVOR, HOME], { home: "alice" });
        await supervisor.seedFromDock(OTHER);
        expect(logins).toEqual([]);
    });

    it("nobody is signed in to the dock on this device: nobody is entered anywhere", async () => {
        const { supervisor, logins } = frame([FAVOR, HOME], { favor: "mallory" });
        await supervisor.seedFromDock(FAVOR);
        expect(logins).toEqual([]);
        expect(remembered).toEqual([]);
    });

    it("the node takes neither the token kept nor a new one at the app's cookie door (no session was set): no record is written", async () => {
        const { supervisor, world } = frame([FAVOR, HOME], { home: "alice" }, { refused: true });
        world.kept.set("alice at favor", "made-up-kept-session");
        await supervisor.seedFromDock(FAVOR);
        expect({ answered: world.posted.map((one) => one.status), remembered }).toEqual({ answered: [403, 403], remembered: [] });
    });
});

// THE SAME ENTRY, AND THE BROWSER'S MARK (gofractally/psibase#3415; signed-mark.ts). In a browser that keeps a framed
// origin's storage apart, the frame under the dock's page has a copy of the record of its own, which lists no account
// after a return. The record's writer deleted the mark by that copy. This test is one browser, as in
// signed-mark.test.ts: "a frame" is this window with another window at the top, and the cookies are kept by a jar of
// this file's (a name written with `Max-Age=0` is removed at once).
describe("an app the dock shows after a return, in a frame kept apart from the sign-in pages (`seedFromDock` with the record's real writer)", () => {
    const top = Object.getOwnPropertyDescriptor(window, "top");
    const jar = new Map<string, string>();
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
        remembered.length = 0;
        jar.clear();
        window.localStorage.clear();
    });
    afterEach(() => {
        vi.restoreAllMocks();
        window.localStorage.clear();
        if (top) Object.defineProperty(window, "top", top);
        else delete (window as unknown as { top?: unknown }).top;
    });

    it("THE CHOICE GOES INTO THIS FRAME'S OWN COPY OF THE RECORD, AND THE BROWSER'S MARK STANDS", async () => {
        // (A page of this origin signed the browser in. This frame's storage is another: nothing of the page's is in it.)
        markSigned(true);
        window.localStorage.clear();
        Object.defineProperty(window, "top", { configurable: true, value: { name: "the dock's page" } });
        const { supervisor } = frame([FAVOR, HOME], { home: "alice" });
        await supervisor.seedFromDock(FAVOR);
        expect(JSON.parse(window.localStorage.getItem("psibase.accounts.v1") ?? "null")).toEqual({ accounts: [], apps: { favor: "alice" } });
        expect(signed()).toBe(true);
    });
});
