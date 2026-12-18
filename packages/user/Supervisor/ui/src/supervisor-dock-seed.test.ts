// UNDER THE DOCK THE LEGACY FRAME ENTERS THE APP AS THE DOCK'S ACCOUNT ITSELF (supervisor.ts `seedFromDock`;
// 2026-12-10: being signed in to Home is enough for every app in the dock, the older supervisor path included).
// What is held here: WHEN it does so (only where the browser lists this frame's ancestors as the app's page and,
// at the top, the dock's; only for the page that embeds this frame; only when the app is not already entered as
// the dock's account; once), and AS WHOM (who `home` is entered as, by the plugins' own word, never a message's).
import { createTestSupervisor } from "@/test/supervisor-test-harness";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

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

const remembered: [string, string][] = [];
vi.mock("./sign-in/device", () => ({ rememberChoice: (app: string, account: string) => void remembered.push([app, account]) }));

const SUPERVISOR = "https://supervisor.psibase.example";
const HOME = "https://home.psibase.example";
const FAVOR = "https://favor.psibase.example";
const OTHER = "https://evil.psibase.example";
const CLAIM = { verifyService: "verify-sig", rawData: new Uint8Array([1, 2]) };

/** A legacy frame whose plugins say `entered` (app → account), under the ancestors `above`. */
const frame = (above: string[] | undefined, entered: Record<string, string | undefined>, opts: { loginFails?: boolean } = {}) => {
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: above });
    const supervisor = createTestSupervisor() as unknown as {
        seedFromDock(origin: string): Promise<void>;
        parentOrigination?: { app?: string };
        supervisorCall: (args: { method: string }) => unknown;
        lockedEntry: (origin: string, id: string, args: { service: string; plugin: string; intf: string; method: string; params: unknown[] }) => Promise<unknown>;
        preload: () => Promise<void>;
    };
    const logins: unknown[][] = [];
    const answers = (supervisor as unknown as { ownResults: Map<string, unknown> }).ownResults;
    vi.spyOn(supervisor, "preload").mockResolvedValue(undefined);
    vi.spyOn(supervisor, "supervisorCall").mockImplementation(() => entered[supervisor.parentOrigination?.app ?? ""]);
    vi.spyOn(supervisor, "lockedEntry").mockImplementation(async (origin, id, args) => {
        if (args.method === "resume-for") return void answers.set(id, false);
        if (args.method === "get-account") return void answers.set(id, { authService: "auth-sig" });
        if (args.method === "login-claim") return void answers.set(id, CLAIM);
        logins.push([origin, id.startsWith("own-call-"), args.service, args.plugin, args.intf, args.method, ...args.params]);
        if (opts.loginFails) throw new Error("No key for this account");
        entered[String(args.params[0])] = String(args.params[1]);
    });
    return { supervisor, logins };
};

describe("the legacy frame under the dock enters the app as the dock's account (`seedFromDock`)", () => {
    beforeEach(() => void (remembered.length = 0));
    afterEach(() => vi.restoreAllMocks());

    it("an app that is entered as nobody: entered as who `home` is, as this origin's own call, and the device's record follows", async () => {
        const { supervisor, logins } = frame([FAVOR, HOME], { home: "alice" });
        await supervisor.seedFromDock(FAVOR);
        expect(logins).toEqual([[SUPERVISOR, true, "host", "login", "admin", "login-for", "favor", "alice", CLAIM]]);
        expect(remembered).toEqual([["favor", "alice"]]);
    });

    it("an app entered as ANOTHER account (the dock's account was switched): entered as the dock's", async () => {
        const { supervisor, logins } = frame([FAVOR, HOME], { home: "bob", favor: "alice" });
        await supervisor.seedFromDock(FAVOR);
        expect(logins.map((l) => l.slice(5))).toEqual([["login-for", "favor", "bob", CLAIM]]);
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

    it("the vault does not sign (no key here, or locked): the failure is the caller's to log, and no record is written", async () => {
        const { supervisor } = frame([FAVOR, HOME], { home: "alice" }, { loginFails: true });
        await expect(supervisor.seedFromDock(FAVOR)).rejects.toThrow("No key");
        expect(remembered).toEqual([]);
    });
});
