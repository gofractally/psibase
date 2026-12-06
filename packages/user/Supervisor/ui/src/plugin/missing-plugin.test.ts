// ONE PLUGIN THAT CANNOT BE HAD MUST NOT TAKE THE OTHERS WITH IT.
//
// What happened (2026-12-05, the wallet on a demo chain): a page asked for
// the plugin of "virtual-server" (the name of an interface package; the
// account that serves it is `vserver`). No such site: its file could not
// be fetched, and the dependency service's answer for it had no `data`.
// `getServiceMap` threw a TypeError reading `data.depsFor`, the plugin
// stayed in the supervisor's set for ever, never compiled, and from then on
// EVERY entry failed at `instantiateAll` with "Plugin either invalid or
// called before ready." of that plugin, whichever plugin was called.
//
// Held here: an answer without `data` is "no map"; a plugin that could not
// be loaded is left out of `instantiateAll`, so the others are started and
// answer; and a call of the missing plugin itself fails naming that plugin
// and the address that was tried.
import { beforeEach, describe, expect, it, vi } from "vitest";

const answers = vi.hoisted(() => ({ deps: {} as unknown }));
vi.mock("@psibase/common-lib", async (actual) => ({
    ...(await actual<typeof import("@psibase/common-lib")>()),
    // (The supervisor's own question for the network's name is answered; every other is the dependency service's.)
    postGraphQLGetJson: vi.fn(async (_url: string, query: string) => (query.includes("networkName") ? { data: { networkName: "network" } } : answers.deps)),
}));
vi.mock("../utils", async (actual) => {
    const { DownloadFailed } = await import("../errors");
    return {
        ...(await actual<typeof import("../utils")>()),
        // No site answers for the plugin's file.
        wasmFromUrl: vi.fn(async (url: string) => {
            throw new DownloadFailed(url);
        }),
    };
});

import type { Supervisor } from "../supervisor";
import { Plugins } from "./plugins";
import { getServiceMap } from "./service-context";

const MISSING = { service: "virtual-server", plugin: "plugin" };

describe("the dependency service's answer for a service it does not know", () => {
    it("without `data` is no map, not a TypeError", async () => {
        answers.deps = { errors: [{ message: "no such service" }] };
        await expect(getServiceMap("virtual-server")).resolves.toBeNull();
        answers.deps = {};
        await expect(getServiceMap("virtual-server")).resolves.toBeNull();
    });
    it("with a list is the map", async () => {
        answers.deps = { data: { depsFor: { deps: [{ name: "tokens2", service: "tokens2" }] } } };
        await expect(getServiceMap("exchange")).resolves.toEqual({ tokens2: "tokens2" });
    });
});

describe("a plugin whose file cannot be fetched", () => {
    let plugins: Plugins;
    const good = { id: { service: "tokens2", plugin: "plugin" }, instantiate: vi.fn(async () => undefined), dispose: () => false };

    beforeEach(() => {
        answers.deps = { errors: [{ message: "no such service" }] };
        good.instantiate.mockClear();
        plugins = new Plugins({} as Supervisor, () => undefined, () => undefined);
        // A plugin that is there and compiled (as the test harness seeds one).
        const context = (plugins as unknown as { getServiceContext(service: string): { plugins: unknown[] } }).getServiceContext("tokens2");
        context.plugins.push(good);
    });

    it("does not stop the other plugins from being started", async () => {
        const { plugin } = plugins.getPlugin(MISSING);
        await plugin.ready.catch(() => undefined);
        await expect(plugins.instantiateAll()).resolves.toBeUndefined();
        expect(good.instantiate).toHaveBeenCalledTimes(1);
    });

    it("fails its own call, naming the plugin and the address that was tried", async () => {
        const { plugin } = plugins.getPlugin(MISSING);
        await expect(plugin.ready).rejects.toThrow(/virtual-server:plugin.*https?:\/\/virtual-server[.:][^ ]*\/plugin\.wasm/);
        await plugins.instantiateAll();
        expect(() => plugin.call("billing", "fuel", [])).toThrow(/virtual-server:plugin.*https?:\/\/virtual-server[.:][^ ]*\/plugin\.wasm/);
        // Its dependencies are none: whoever loads the page's plugins goes on with the rest.
        await expect(plugin.getDependencies()).resolves.toEqual([]);
    });
});
