// A NEW ACCOUNT ARRIVES AT AN APP WHERE THE BROWSER KEEPS THE SUPERVISOR'S FRAMES APART (Safari; Playwright's WebKit
// on a network's hosts): THE ARRIVING FRAME'S TELLING OF THE PLUGINS IS THE TAKING UP, AND IS NOTED AS ONE
// (supervisor.ts `arrivedAs`). The app's own frame loads next, in the same storage, and asks whether anything is left
// to take up (host/entered-as.ts `takeUpFor`, `nothingLeft`); once a frame knows by the mark that it is kept apart
// (gofractally/psibase#3190) that is the one thing that keeps the legacy path from being loaded on every page. With
// no note left by the arrival it found "something", and the account's first page in Home loaded the whole legacy
// supervisor to learn that the app is entered as the account that had just arrived.
//
// What is held here, on the two sides that must agree: what `arrivedAs` writes, and what `takeUpFor` then decides
// for the SAME storage and the SAME answers of the vault's frame; and that a real later change (other keys placed,
// in another tab) is still taken up, by the legacy path that does it (`seedFor`).
import { createTestSupervisor } from "@/test/supervisor-test-harness";
import { afterEach, describe, expect, it, vi } from "vitest";

import { takeUpFor } from "./host/entered-as";
import type { SessionRead } from "./host/session-reader";
import { markSigned, takenUp, takenUpKey } from "./signed-mark";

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

/** The vault's frame beside this one: what it answers to `ks/held` now, and each thing asked of it. */
const vault: { holds: unknown; asked: unknown[] } = { holds: undefined, asked: [] };
vi.mock("./vault-client", () => ({
    vaultRequest: async (_caller: string, _plugin: string, request: unknown) => {
        vault.asked.push(request);
        return vault.holds === undefined ? { ok: false } : { ok: true, value: vault.holds };
    },
}));

vi.mock("./sign-in/device", () => ({
    accountFor: (app: string) => (JSON.parse(window.localStorage.getItem("psibase.accounts.v1") ?? "{}") as { apps?: Record<string, string> }).apps?.[app],
    rememberChoice: () => undefined,
}));

const SUPERVISOR = "https://supervisor.psibase.example";
const HOME = "https://home.psibase.example";
/** When the vault's own page placed the arriving account's keys for the app. */
const PLACED = 1797774710212;

const top = Object.getOwnPropertyDescriptor(window, "top");
const origin = Object.getOwnPropertyDescriptor(window, "origin");
const above = Object.getOwnPropertyDescriptor(window.location, "ancestorOrigins");
/**
 * This document is a frame of the supervisor's origin under a page of Home's, KEPT APART: the browser is signed in
 * (the cookie, which the arriving frame sets too) and no page of this origin left its mark in the storage seen here.
 */
const underHomeApart = () => {
    Object.defineProperty(window, "top", { configurable: true, value: window });
    markSigned(true);
    window.localStorage.clear();
    Object.defineProperty(window, "top", { configurable: true, value: { name: "Home's page" } });
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    Object.defineProperty(window.location, "ancestorOrigins", { configurable: true, value: [HOME] });
};

type Frame = {
    arrivedAs(origin: string, account: string, held?: unknown): Promise<void>;
    seedFor(origin: string, again?: boolean): Promise<void>;
    parentOrigination?: { app?: string };
    supervisorCall: (args: { service: string; plugin?: string; intf?: string; method: string }) => unknown;
    lockedEntry: (origin: string, id: string, args: { service: string; plugin: string; intf: string; method: string; params: unknown[] }) => Promise<unknown>;
    preload: () => Promise<void>;
};
/**
 * A frame of the supervisor's origin (a document of its own: the arriving frame, then the app's frame) over ONE key
 * store, `entered` (app → account): what the plugins say, and what they are told. `takes`: whether the plugins take
 * what they are told (a telling that fails without a word leaves them as they were).
 */
const frame = (entered: Record<string, string | undefined>, takes = true) => {
    const supervisor = createTestSupervisor() as unknown as Frame;
    const adopted: unknown[][] = [];
    vi.spyOn(supervisor, "preload").mockResolvedValue(undefined);
    vi.spyOn(supervisor, "supervisorCall").mockImplementation((args) => {
        const app = supervisor.parentOrigination?.app ?? "";
        return args.plugin === "accounts" && args.intf === "api" && args.method === "get-current-user" ? entered[app] : undefined;
    });
    vi.spyOn(supervisor, "lockedEntry").mockImplementation(async (from, _id, args) => {
        if (from !== SUPERVISOR || `${args.service}:${args.plugin} ${args.intf}.${args.method}` !== "host:login admin.adopt-vault-account-for") throw new Error("not the call that tells the plugins who an app is entered as");
        adopted.push(args.params);
        if (takes) entered[String(args.params[0])] = String(args.params[1]);
    });
    return { supervisor, adopted };
};

/**
 * THE APP'S OWN FRAME, NEXT, IN THE SAME STORAGE (host-entry.ts over host/frame.ts `takeUp`): whether it has the
 * legacy path take a sign-in up before it answers who Home is entered as. The key store's record is `entered`'s
 * (read as the session reader reads it), the note is read from this storage as that frame reads it (`takenUp`), and
 * the vault's frame answers what it holds now. Returns each call of the legacy path's door.
 */
const appFrameTakesUp = async (entered: Record<string, string | undefined>) => {
    const legacy: unknown[][] = [];
    const read: SessionRead = { ok: true, session: { user: entered.home ?? null, accounts: [] }, names: undefined };
    await takeUpFor(
        async (...args) => void legacy.push(args),
        HOME,
        false,
        "home",
        // (Under the dock's page the arriving frame records the account in this storage too: arrived-list.ts `keepArrival`.)
        () => entered.home,
        async () => read,
        () => false,
        { held: async () => vault.holds, mark: takenUp, dock: () => false },
    );
    return legacy;
};
const noted = () => JSON.parse(window.localStorage.getItem(takenUpKey("home")) ?? "null") as unknown;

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

describe("a new account arrives at Home in a frame kept apart: the telling is noted as this storage's taking up (`arrivedAs`)", () => {
    it("THE ARRIVAL IS NOTED, WITH THE MOMENT THE VAULT'S FRAME SAID THE KEYS WERE PLACED, and Home's own frame then finds NOTHING LEFT: the legacy path is not asked on the account's first page", async () => {
        underHomeApart();
        vault.holds = { partition: true, accounts: ["alice"], at: PLACED };
        const entered: Record<string, string | undefined> = {};
        const arriving = frame(entered);
        await arriving.supervisor.arrivedAs(HOME, "alice", vault.holds);
        expect(arriving.adopted).toEqual([["home", "alice"]]);
        expect(noted()).toEqual({ account: "alice", at: PLACED });
        // (The arriving frame asked the vault's frame nothing more for it: the answer it had was handed in.)
        expect(vault.asked).toEqual([]);
        expect(await appFrameTakesUp(entered)).toEqual([]);
    });

    it("WITHOUT THE NOTE the same frame has the legacy path asked (what the account's first page did): the note is what decides", async () => {
        underHomeApart();
        vault.holds = { partition: true, accounts: ["alice"], at: PLACED };
        expect(await appFrameTakesUp({ home: "alice" })).toEqual([[HOME, false, false]]);
    });

    it("KEYS PLACED SINCE THE ARRIVAL ARE STILL TAKEN UP (another account's, placed for Home in another tab): something is left, and the legacy path follows them and notes them", async () => {
        underHomeApart();
        vault.holds = { partition: true, accounts: ["alice"], at: PLACED };
        const entered: Record<string, string | undefined> = {};
        await frame(entered).supervisor.arrivedAs(HOME, "alice", vault.holds);
        vault.holds = { partition: true, accounts: ["bob", "alice"], at: PLACED + 60_000 };
        expect(await appFrameTakesUp(entered)).toEqual([[HOME, false, false]]);
        const next = frame(entered);
        await next.supervisor.seedFor(HOME);
        expect(next.adopted).toEqual([["home", "bob"]]);
        expect(noted()).toEqual({ account: "bob", at: PLACED + 60_000 });
        expect(await appFrameTakesUp(entered)).toEqual([]);
    });

    it("THE SAME ACCOUNT'S KEYS PLACED ANEW since the arrival (it left and came back in another tab): another moment than the note names, so something is left", async () => {
        underHomeApart();
        vault.holds = { partition: true, accounts: ["alice"], at: PLACED };
        const entered: Record<string, string | undefined> = {};
        await frame(entered).supervisor.arrivedAs(HOME, "alice", vault.holds);
        vault.holds = { partition: true, accounts: ["alice"], at: PLACED + 1 };
        expect(await appFrameTakesUp(entered)).toEqual([[HOME, false, false]]);
    });

    it("THE PLUGINS DID NOT TAKE THE TELLING: nothing is noted, and Home's own frame has the sign-in taken up itself (the keys placed are followed)", async () => {
        underHomeApart();
        vault.holds = { partition: true, accounts: ["alice"], at: PLACED };
        const entered: Record<string, string | undefined> = {};
        const arriving = frame(entered, false);
        await arriving.supervisor.arrivedAs(HOME, "alice", vault.holds);
        expect(arriving.adopted).toEqual([["home", "alice"]]);
        expect(noted()).toBeNull();
        expect(await appFrameTakesUp(entered)).toEqual([[HOME, false, false]]);
        const next = frame(entered);
        await next.supervisor.seedFor(HOME);
        expect(next.adopted).toEqual([["home", "alice"]]);
        expect(noted()).toEqual({ account: "alice", at: PLACED });
    });

    it("THE VAULT'S FRAME DID NOT NAME THE ARRIVING ACCOUNT AS PLACED LAST (another's keys are first; it is not kept apart; it did not answer; nothing was handed in): the plugins are told, and nothing is noted", async () => {
        for (const held of [{ partition: true, accounts: ["bob", "alice"], at: PLACED }, { partition: true, accounts: [], at: PLACED }, { partition: false, accounts: ["alice"], at: PLACED }, { accounts: ["alice"], at: PLACED }, undefined, null]) {
            underHomeApart();
            const entered: Record<string, string | undefined> = {};
            const arriving = frame(entered);
            await arriving.supervisor.arrivedAs(HOME, "alice", held);
            expect(arriving.adopted, JSON.stringify(held)).toEqual([["home", "alice"]]);
            expect(entered, JSON.stringify(held)).toEqual({ home: "alice" });
            expect(noted(), JSON.stringify(held)).toBeNull();
        }
    });

    it("AN ARRIVAL OVER AN EARLIER NOTE (another account was taken up here before): the note is the arriving account's from then on", async () => {
        underHomeApart();
        window.localStorage.setItem(takenUpKey("home"), JSON.stringify({ account: "bob", at: 1000 }));
        vault.holds = { partition: true, accounts: ["alice", "bob"], at: PLACED };
        const entered: Record<string, string | undefined> = { home: "bob" };
        await frame(entered).supervisor.arrivedAs(HOME, "alice", vault.holds);
        expect(noted()).toEqual({ account: "alice", at: PLACED });
        expect(await appFrameTakesUp(entered)).toEqual([]);
    });

    it("NOBODY IS BROUGHT BACK BY WHAT THE ARRIVAL LEFT BEHIND: the account logs out of Home here, and the keys that were there when it arrived are not followed", async () => {
        underHomeApart();
        vault.holds = { partition: true, accounts: ["alice"], at: PLACED };
        const entered: Record<string, string | undefined> = {};
        await frame(entered).supervisor.arrivedAs(HOME, "alice", vault.holds);
        delete entered.home;
        const next = frame(entered);
        await next.supervisor.seedFor(HOME);
        expect(next.adopted).toEqual([]);
        expect(entered).toEqual({});
    });
});
