// THE DOCK'S "SIGN OUT" AFTER ONE RETURN, WHERE THE BROWSER KEEPS THE FRAME UNDER THE DOCK'S PAGE APART
// (gofractally/psibase#3190). The frame has a record of its own under the sign-in pages' record's name there (an
// account that arrived at the dock is recorded in it: arrived-list.ts `keepArrival`), and the first sign-out marks
// that copy "the dock was left". The person comes back by the sign-in pages and the vault's own page, which place the
// account's keys with the vault's frame beside this one and tell this frame's copy nothing. What is held here, on
// the legacy path that does it (supervisor.ts `seedFromVault`, `hostSignOut`) and on the sign-out itself
// (host/sign-out.ts `signOutOf`): the frame asks the vault's frame who came back WHATEVER ITS OWN COPY SAYS, its
// plugins are told, and the sign-out names that account to the vault and notes it for the sign-in pages. With the
// frame taking its copy for the sign-in pages' record it asked nobody, and the sign-out named no account.
import { createTestSupervisor } from "@/test/supervisor-test-harness";
import { afterEach, describe, expect, it, vi } from "vitest";

import { browserDoors, endSession, endSessionAs, signOutOf } from "./host/sign-out";
import { markSigned, takenUpKey } from "./signed-mark";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

// (The app of an origin is read by the frame's own rule, host/origin.ts, and not by a stand-in.)
vi.mock("./utils", async () => ({
    networkNamePromise: Promise.resolve("network"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "network",
    chainId: "chain-id",
    isEmbedded: true,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (await import("./host/origin")).serviceFromOrigin,
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));

/** The vault's frame beside this one: what it answers to `ks/held`, and each thing asked of it. */
const vault: { holds: unknown; asked: unknown[] } = { holds: undefined, asked: [] };
vi.mock("./vault-client", () => ({
    vaultRequest: async (_caller: string, _plugin: string, request: unknown) => {
        vault.asked.push(request);
        return vault.holds === undefined ? { ok: false } : { ok: true, value: vault.holds };
    },
}));

/** The record this document sees under the sign-in pages' name, read as the sign-in pages' own code reads it for an app. */
vi.mock("./sign-in/device", () => ({
    accountFor: (app: string) => (JSON.parse(window.localStorage.getItem("psibase.accounts.v1") ?? "{}") as { apps?: Record<string, string> }).apps?.[app],
    rememberChoice: () => undefined,
}));

const SUPERVISOR = "https://supervisor.psibase.example";
const HOME = "https://home.psibase.example";
/** The frame's own copy after the first sign-out: the account listed and marked, the dock left. */
const LEFT = JSON.stringify({ accounts: [{ name: "alice", signedOut: true }], current: "alice", apps: { home: "" } });

const top = Object.getOwnPropertyDescriptor(window, "top");
const origin = Object.getOwnPropertyDescriptor(window, "origin");
const above = Object.getOwnPropertyDescriptor(window.location, "ancestorOrigins");
/** This browser is signed in (a page of this origin said so), and this document is the frame under the dock's page. `shared`: the frame sees that page's storage. */
const underTheDock = (shared: boolean) => {
    Object.defineProperty(window, "top", { configurable: true, value: window });
    markSigned(true);
    if (!shared) window.localStorage.clear();
    Object.defineProperty(window, "top", { configurable: true, value: { name: "the dock's page" } });
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [HOME] });
};

/** A frame of the supervisor's origin whose plugins say `entered` (app → account). `adopted`: each account they were told an app is entered as. */
const frame = (entered: Record<string, string | undefined>) => {
    const supervisor = createTestSupervisor() as unknown as {
        hostSignOut(origin: string): Promise<string | undefined>;
        hostSignOutAs(origin: string, account: string): Promise<string | undefined>;
        parentOrigination?: { app?: string };
        supervisorCall: (args: { service: string; plugin?: string; intf?: string; method: string }) => unknown;
        lockedEntry: (origin: string, id: string, args: { service: string; plugin: string; intf: string; method: string; params: unknown[] }) => Promise<unknown>;
        preload: () => Promise<void>;
    };
    const adopted: unknown[][] = [];
    vi.spyOn(supervisor, "preload").mockResolvedValue(undefined);
    vi.spyOn(supervisor, "supervisorCall").mockImplementation((args) => {
        const app = supervisor.parentOrigination?.app ?? "";
        if (args.plugin === "login" && args.intf === "api" && args.method === "logout") delete entered[app];
        return args.plugin === "accounts" && args.intf === "api" && args.method === "get-current-user" ? entered[app] : undefined;
    });
    vi.spyOn(supervisor, "lockedEntry").mockImplementation(async (from, _id, args) => {
        if (from !== SUPERVISOR || `${args.service}:${args.plugin} ${args.intf}.${args.method}` !== "host:login admin.adopt-vault-account-for") throw new Error("not the call that tells the plugins who an app is entered as");
        adopted.push(args.params);
        entered[String(args.params[0])] = String(args.params[1]);
    });
    return { supervisor, adopted, entered };
};

afterEach(() => {
    vi.restoreAllMocks();
    // (The cookie by a date long past: this test document keeps one whose life ended within the same millisecond until its clock moves.)
    document.cookie = "SIGNED=1; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
    window.localStorage.clear();
    if (top) Object.defineProperty(window, "top", top);
    else delete (window as unknown as { top?: unknown }).top;
    if (origin) Object.defineProperty(window, "origin", origin);
    if (above) Object.defineProperty(window.location, "ancestorOrigins", above);
    else delete (window.location as unknown as { ancestorOrigins?: unknown }).ancestorOrigins;
    vault.holds = undefined;
    vault.asked.length = 0;
});

describe("the frame under the dock's page, kept apart, after the account came back by the sign-in pages (`seedFromVault`, `hostSignOut`)", () => {
    it("ITS OWN COPY OF THE RECORD SAYS THE DOCK WAS LEFT, and the vault's frame holds keys placed since: the account is taken up, and the sign-out says who leaves", async () => {
        underTheDock(false);
        window.localStorage.setItem("psibase.accounts.v1", LEFT);
        window.localStorage.setItem(takenUpKey("home"), JSON.stringify({ account: "alice", at: 1000 }));
        vault.holds = { partition: true, accounts: ["alice"], at: 2000 };
        const { supervisor, adopted, entered } = frame({});
        expect(await supervisor.hostSignOut(HOME)).toBe("alice");
        expect(vault.asked).toEqual([{ op: "ks/held", app: "home" }]);
        expect(adopted).toEqual([["home", "alice"]]);
        // (Taken up, noted as taken up at the moment those keys were placed, and then logged out.)
        expect(JSON.parse(window.localStorage.getItem(takenUpKey("home")) ?? "null")).toEqual({ account: "alice", at: 2000 });
        expect(entered).toEqual({});
        // (The frame's copy is what it was: nothing here writes the record.)
        expect(window.localStorage.getItem("psibase.accounts.v1")).toBe(LEFT);
    });

    it("keys that were there when the frame last took a sign-in up are NOT followed: nobody is brought back by what a sign-out left behind", async () => {
        underTheDock(false);
        window.localStorage.setItem("psibase.accounts.v1", LEFT);
        window.localStorage.setItem(takenUpKey("home"), JSON.stringify({ account: "alice", at: 2000 }));
        vault.holds = { partition: true, accounts: ["alice"], at: 2000 };
        const { supervisor, adopted } = frame({});
        expect(await supervisor.hostSignOut(HOME)).toBeUndefined();
        expect(vault.asked).toEqual([{ op: "ks/held", app: "home" }]);
        expect(adopted).toEqual([]);
    });

    it("WHERE THE FRAME SEES THE SIGN-IN PAGES' OWN STORAGE (their mark) and their record says the dock was left: the vault's frame is not asked, and nobody is taken up", async () => {
        underTheDock(true);
        window.localStorage.setItem("psibase.accounts.v1", LEFT);
        vault.holds = { partition: true, accounts: ["alice"], at: 2000 };
        const { supervisor, adopted } = frame({});
        expect(await supervisor.hostSignOut(HOME)).toBeUndefined();
        expect(vault.asked).toEqual([]);
        expect(adopted).toEqual([]);
    });

    it("the vault's frame answers that it is NOT kept apart: nobody is taken up, the frame knows its storage for the sign-in pages' from then on, and the next frame does not ask", async () => {
        underTheDock(false);
        window.localStorage.setItem("psibase.accounts.v1", LEFT);
        vault.holds = { partition: false };
        const first = frame({});
        expect(await first.supervisor.hostSignOut(HOME)).toBeUndefined();
        expect(first.adopted).toEqual([]);
        expect(vault.asked).toEqual([{ op: "ks/held", app: "home" }]);
        const next = frame({});
        expect(await next.supervisor.hostSignOut(HOME)).toBeUndefined();
        expect(vault.asked).toEqual([{ op: "ks/held", app: "home" }]);
    });
});

describe("the dock's sign-out after one return, whole (`signOutOf` over that frame)", () => {
    it("THE VAULT IS TOLD WHICH ACCOUNT LEFT, AND THE ACCOUNT IS NOTED FOR THE SIGN-IN PAGES, though the frame's own copy of the record names nobody for the dock", async () => {
        underTheDock(false);
        window.localStorage.setItem("psibase.accounts.v1", LEFT);
        window.localStorage.setItem(takenUpKey("home"), JSON.stringify({ account: "alice", at: 1000 }));
        vault.holds = { partition: true, accounts: ["alice"], at: 2000 };
        const { supervisor } = frame({});
        const dropped: string[] = [];
        vi.spyOn(globalThis, "fetch").mockImplementation((async (url: string) => {
            dropped.push(url);
            return { ok: true, status: 200 };
        }) as unknown as typeof fetch);
        const told: unknown[][] = [];
        const noted: unknown[][] = [];
        const forgot: unknown[][] = [];
        const done = await signOutOf(
            HOME,
            browserDoors(
                (of) => endSession(of, supervisor),
                (app, account) => endSessionAs(app, account, supervisor),
                () => undefined,
                async (app, account) => void told.push([app, account]),
                (app, account) => void noted.push([app, account]),
                (app, account) => void forgot.push([app, account]),
                // (What is said of the account's key after the vault's step: host/sign-out-person.test.ts.)
                () => undefined,
                // (What is said for the sign-in probe, that the dock was left: host/sign-out.test.ts.)
                () => undefined,
            ),
            SUPERVISOR,
        );
        expect(done).toBe(true);
        expect(told).toEqual([["home", "alice"]]);
        expect(noted).toContainEqual(["home", "alice"]);
        expect(forgot).toEqual([["home", "alice"]]);
        // (Home's own session, and this host's, which is the account's too.)
        expect(dropped).toEqual([`${HOME}/common/set-host-cookie`, `${SUPERVISOR}/common/set-host-cookie`]);
    });
});
