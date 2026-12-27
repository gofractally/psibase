// THE NETWORK'S OWN NAME GIVES A PAGE AND A PLUGIN NOTHING (supervisor.ts). A page at the host named after the
// network is the app of that name to every plugin, as a page at any host is the app of its first label; and a call,
// a preload or a getJson that names the network's name asks THAT service's own plugin, as for every name. Neither is
// taken for another app's.
//
// A real `Supervisor`; the plugins are stand-ins put where the loader would put them, which note who stood behind
// each call. The network is "net". Every assertion names the fault that turns it red (FAULT).
import { serialize } from "@/serialize";
import { TestPlugin } from "@/test/test-plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { QualifiedPluginId } from "@psibase/common-lib";

import { Supervisor } from "./supervisor";

vi.mock("./plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

// (The app of an origin is read by the frame's own rule, host/origin.ts, and not by a stand-in.)
vi.mock("./utils", async () => ({
    networkNamePromise: Promise.resolve("net"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "net",
    chainId: "chain-id",
    isEmbedded: false,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (await import("./host/origin")).serviceFromOrigin,
    parser: () => Promise.resolve({ parse: () => ({}) }),
    assert: (condition: unknown, errorMessage: string) => {
        if (!condition) throw new Error(errorMessage);
    },
    wasmFromUrl: vi.fn(),
}));

const ROOT = "example.test";
const at = (app: string) => `https://${app}.${ROOT}`;
const plugin = (service: string): QualifiedPluginId => ({ service, plugin: "plugin" });
const ping = (service: string) => ({ ...plugin(service), intf: "api", method: "ping", params: [] as unknown[] });

type Door = {
    entry(origin: string, id: string, args: ReturnType<typeof ping>): Promise<unknown>;
    preloadPlugins(origin: string, id: string, plugins: QualifiedPluginId[]): Promise<void>;
    getJson(origin: string, id: string, plugin: QualifiedPluginId): Promise<void>;
    arrivedAs(origin: string, account: string, held?: unknown): Promise<void>;
    getServiceStack(): string[];
    lockedEntry(origin: string, id: string, args: { service: string; plugin: string; intf: string; method: string; params: unknown[] }): Promise<unknown>;
};

/**
 * A supervisor's frame. `asked`: each list of plugins the loader was asked for. `calls`: each call an app's plugin
 * was given, with the apps that stood behind it (the page's first).
 */
const setUp = () => {
    const supervisor = new Supervisor() as unknown as Door;
    const asked: string[][] = [];
    const calls: { plugin: string; method: string; behind: string[] }[] = [];
    vi.spyOn(supervisor as unknown as { doPreload(wanted: QualifiedPluginId[]): Promise<void> }, "doPreload").mockImplementation(async function (this: unknown, wanted) {
        asked.push(wanted.map((id) => `${id.service}:${id.plugin}`));
        const plugins = (this as { plugins: { getServiceContext(service: string): { plugins: TestPlugin[] } } }).plugins;
        for (const id of [...wanted, { service: "transact", plugin: "admin" }]) {
            const context = plugins.getServiceContext(id.service);
            if (context.plugins.some((p) => p.id.plugin === id.plugin)) continue;
            const call = (_intf: string | undefined, method: string) => {
                if (id.service === "transact") return null;
                calls.push({ plugin: `${id.service}:${id.plugin}`, method, behind: supervisor.getServiceStack() });
                return "said";
            };
            context.plugins.push(new TestPlugin(id, { call }));
        }
    });
    // (What the frame posts to the page, answers and progress, goes nowhere here.)
    vi.spyOn(window.parent, "postMessage").mockImplementation(() => undefined);
    return { supervisor, asked, calls };
};

const origin = Object.getOwnPropertyDescriptor(window, "origin");

describe("the network's own name, as a page's host and as a service a page names", () => {
    beforeEach(() => {
        vi.clearAllMocks();
        // (This document is the supervisor's frame on the network: what `serviceFromOrigin` reads a page's app against.)
        Object.defineProperty(window, "origin", { configurable: true, value: at("supervisor") });
    });
    afterEach(() => {
        vi.restoreAllMocks();
        if (origin) Object.defineProperty(window, "origin", origin);
    });

    it("A PAGE AT THE HOST NAMED AFTER THE NETWORK CALLS AS THE APP OF THAT NAME", async () => {
        const t = setUp();
        await serialize(() => t.supervisor.entry(at("net"), "n1", ping("shop")));
        // FAULT (a page at that host taken for another app's, by a branch in `setParentOrigination`): red here, that app behind the call.
        expect(t.calls).toEqual([{ plugin: "shop:plugin", method: "ping", behind: ["net", "shop"] }]);
        // (The control: a page at any other host is the app of its first label, by the same play.)
        const u = setUp();
        await serialize(() => u.supervisor.entry(at("mail"), "n1b", ping("shop")));
        // FAULT (every page taken for the app of the network's name): red here.
        expect(u.calls).toEqual([{ plugin: "shop:plugin", method: "ping", behind: ["mail", "shop"] }]);
    });

    describe("A CALL THAT NAMES THE NETWORK'S NAME ASKS THAT SERVICE'S OWN PLUGIN", () => {
        it("a call", async () => {
            const t = setUp();
            await serialize(() => t.supervisor.entry(at("shop"), "c1", ping("net")));
            // FAULT (the name turned to another service's where a call is taken): red here, that service's plugin called.
            expect(t.calls).toEqual([{ plugin: "net:plugin", method: "ping", behind: ["shop", "net"] }]);
        });

        it("a preload", async () => {
            const t = setUp();
            await serialize(() => t.supervisor.preloadPlugins(at("shop"), "p1", [plugin("net"), plugin("shop")]));
            // FAULT (the name turned to another service's where a preload is taken): red here, that service's plugin asked for.
            expect(t.asked).toEqual([["net:plugin", "shop:plugin"]]);
        });

        it("getJson", async () => {
            const t = setUp();
            await serialize(() => t.supervisor.getJson(at("shop"), "j1", plugin("net")));
            // FAULT (the name turned to another service's where getJson is taken): red here, that service's plugin asked for.
            expect(t.asked).toEqual([["net:plugin"]]);
        });
    });

    it("AN ACCOUNT ARRIVING AT THE HOST NAMED AFTER THE NETWORK: the plugins are told the app of that name is entered as it", async () => {
        const t = setUp();
        const told: unknown[][] = [];
        vi.spyOn(t.supervisor, "lockedEntry").mockImplementation(async (_from, _id, args) => void told.push([`${args.service}:${args.plugin} ${args.intf}.${args.method}`, ...args.params]));
        await t.supervisor.arrivedAs(at("net"), "alice");
        // FAULT (`arrivedAs` taking that host for another app's): red here, that app told.
        expect(told).toEqual([["host:login admin.adopt-vault-account-for", "net", "alice"]]);
    });
});
