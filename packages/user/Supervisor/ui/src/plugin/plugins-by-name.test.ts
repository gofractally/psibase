// THE SET OF PLUGINS KEEPS ITS SERVICES BY NAME, AND A SERVICE'S NAME IS A WORD FROM OUTSIDE: a page's call, a
// plugin's import, the service of an action, an account's auth service. EVERY NAME IS A NAME LIKE ANY OTHER THERE,
// also one that every object has a member of (`constructor`, `toString`, `hasOwnProperty`, `__proto__`): a service
// of that name has a context of its own, made when it is first asked for and handed back after, and one that was
// never asked for has none.
//
// OF THOSE FOUR NAMES ONE IS AN ACCOUNT'S NAME, `constructor`, and so can be the service of a plugin. The other
// three are not: the set's two doors, `getPlugin` and `getAssertPlugin`, refuse them before a context is made
// (plugin-name-held.test.ts). So the rows of the two doors run over `constructor` and a name no object has a
// member of; what only READS the set by the name (`find`, the start and the disposal of the set's plugins, the
// host's two calls) keeps all five, with the context put there as the test harness puts one.
//
// Held at each reader of the set (`getPlugin`, `find`, `getAssertPlugin`, `instantiateAll`, `disposeAll`), and at
// the host's two calls that ask the set whether a service's plugin is loaded (`render-action` and `working-on` of
// `supervisor:roles/host`, plugin-host.ts): for a service of such a name they answer what they answer for any
// other, the host's plain line or "none" where its plugin is not loaded, and its plugin's own words where it is.
import { beforeEach, describe, expect, it, vi } from "vitest";

/** The questions the dependency service was asked: one for each context of a service that is made. */
const asked = vi.hoisted(() => ({ queries: [] as string[] }));
vi.mock("@psibase/common-lib", async (actual) => ({
    ...(await actual<typeof import("@psibase/common-lib")>()),
    // (The supervisor's own question for the network's name is answered; the dependency service knows no service here: no map.)
    postGraphQLGetJson: vi.fn(async (_url: string, query: string) => {
        asked.queries.push(query);
        return query.includes("networkName") ? { data: { networkName: "network" } } : { errors: [{ message: "no such service" }] };
    }),
}));
vi.mock("../utils", async (actual) => {
    const { DownloadFailed } = await import("../errors");
    return {
        ...(await actual<typeof import("../utils")>()),
        // No site answers for a plugin's file: nothing is fetched, parsed or compiled in these rows.
        wasmFromUrl: vi.fn(async (url: string) => {
            throw new DownloadFailed(url);
        }),
    };
});

import { Supervisor } from "../supervisor";
import { PluginHost } from "./plugin-host";
import { Plugins } from "./plugins";
import { ROLES_HOOK, ROLES_HOST } from "./roles-host";

/** Four names every object has a member of, and one that none has. */
const NAMES = ["constructor", "toString", "hasOwnProperty", "__proto__", "shop"] as const;
/** Those of them that are accounts' names: the set's two doors let no other in. */
const ACCOUNTS = ["constructor", "shop"] as const;

/** The context the set keeps for `service`, reached as the test harness reaches it (test/supervisor-test-harness.ts). */
const contextOf = (plugins: Plugins, service: string) => (plugins as unknown as { getServiceContext(service: string): { plugins: unknown[] } }).getServiceContext(service);
/** The dependency questions asked so far: a context that is made asks one. */
const contextsMade = () => asked.queries.filter((query) => query.includes("depsFor")).length;

describe("the set of plugins, read by a service's name", () => {
    let plugins: Plugins;
    /** A plugin that is there and compiled, put into its service's context. */
    const seeded = (service: string) => {
        const one = { id: { service, plugin: "plugin" }, failed: false, instantiate: vi.fn(async () => undefined), dispose: () => true };
        contextOf(plugins, service).plugins.push(one);
        return one;
    };

    beforeEach(() => {
        asked.queries.length = 0;
        plugins = new Plugins({} as Supervisor, () => undefined, () => undefined);
    });

    it.each(ACCOUNTS)("`getPlugin` of the service %s makes its plugin, and hands that one back the second time", (service) => {
        // FAULT CAUGHT: the name finds something that is no context of a service, and the call fails; the context is made for another service.
        const first = plugins.getPlugin({ service, plugin: "plugin" });
        expect({ new: first.new, id: first.plugin.id }).toEqual({ new: true, id: { service, plugin: "plugin" } });
        // FAULT CAUGHT: the context is not kept under the name, and the second call makes a second plugin.
        const second = plugins.getPlugin({ service, plugin: "plugin" });
        expect({ new: second.new, same: second.plugin === first.plugin }).toEqual({ new: false, same: true });
        // FAULT CAUGHT: a context is made at every call, also where one is kept.
        expect(contextsMade()).toBe(1);
        // FAULT CAUGHT: what the door made is not what the set hands a reader under the same name.
        expect(plugins.find({ service, plugin: "plugin" })).toBe(first.plugin);
    });

    it.each(NAMES)("`find` of the service %s: nothing before its context is there, and nothing is made; its plugin after", (service) => {
        // FAULT CAUGHT: the name finds a member every object has, and that is taken for the service's context.
        expect(plugins.find({ service, plugin: "plugin" })).toBeUndefined();
        // FAULT CAUGHT: looking makes a context for the service.
        expect(contextsMade()).toBe(0);
        const plugin = seeded(service);
        // FAULT CAUGHT: the set is not read under the name it was written under.
        expect(plugins.find({ service, plugin: "plugin" })).toBe(plugin);
        // FAULT CAUGHT: any plugin of the service is handed back, whatever plugin was looked for.
        expect(plugins.find({ service, plugin: "another" })).toBeUndefined();
    });

    it.each(ACCOUNTS)("`getAssertPlugin` of the service %s: the plugin that was loaded; one that was not is refused in the set's own words", (service) => {
        // FAULT CAUGHT: a call of a plugin that was never loaded fails in other words than the set's own, or does not fail.
        expect(() => plugins.getAssertPlugin({ service, plugin: "plugin" })).toThrow(`Tried to call plugin ${service}:plugin before initialization`);
        const { plugin } = plugins.getPlugin({ service, plugin: "other" });
        // FAULT CAUGHT: the context is not kept under the name, and the plugin that was loaded is not found.
        expect(plugins.getAssertPlugin({ service, plugin: "other" })).toBe(plugin);
    });

    it.each(NAMES)("a plugin of the service %s is started with the others and disposed with them", async (service) => {
        const other = seeded("bob");
        // FAULT CAUGHT: the name finds something that is no context, and nothing can be put into it.
        const one = seeded(service);
        await plugins.instantiateAll();
        // FAULT CAUGHT: a service is left out when the set's plugins are started.
        expect({ one: one.instantiate.mock.calls.length, other: other.instantiate.mock.calls.length }).toEqual({ one: 1, other: 1 });
        // FAULT CAUGHT: a service is left out when they are disposed.
        expect(plugins.disposeAll().sort()).toEqual(["bob/plugin", `${service}/plugin`].sort());
    });
});

describe("the host's calls that ask the set whether a service's plugin is loaded (`supervisor:roles/host`)", () => {
    const action = (service: string) => ({ sender: "alice", service, method: "buy", rawData: new Uint8Array([1]) });

    /**
     * The host's calls over a real set of plugins. THE SUPERVISOR'S QUESTION TO THE SET (`rolesHookExported`) IS ITS
     * OWN; of its calls of plugins, what these rows need is played and noted: the accounts plugin says `authService`
     * is the auth service of every account, and a plugin's roles hook answers with words of its own.
     */
    const made = (authService?: string) => {
        const plugins = new Plugins({} as Supervisor, () => undefined, () => undefined);
        const called: string[] = [];
        const supervisor: Supervisor = Object.assign(Object.create(Supervisor.prototype), {
            plugins,
            call: (args: { service: string; plugin: string; intf?: string; method: string }) => {
                called.push(`${args.service}:${args.plugin} ${args.intf}.${args.method}`);
                if (args.service === "accounts" && args.method === "get-account") return authService === undefined ? undefined : { authService };
                if (args.intf === ROLES_HOOK && args.method === "render") return { headline: "Buy one", detail: "/orders" };
                if (args.intf === ROLES_HOOK && args.method === "working-on") return { state: "deciding", headline: "Waits for bob", link: "/waiting" };
                throw new Error("a call these rows do not play");
            },
        });
        const host = new PluginHost(supervisor).roles[ROLES_HOST];
        /** The plugin of `service` is loaded, and exports the roles hook. */
        const loaded = (service: string) => void contextOf(plugins, service).plugins.push({ id: { service, plugin: "plugin" }, exports: (intf: string) => intf === ROLES_HOOK });
        return { host, called, loaded };
    };

    it.each(NAMES)("`render-action` for an action of the service %s, whose plugin is not loaded: the host's plain line, and no plugin is asked", (service) => {
        const h = made();
        // FAULT CAUGHT: the question whether its plugin is loaded has no answer for such a name, and the host's call fails;
        // a plugin that is not loaded is taken as loaded, and asked.
        expect({ said: h.host.renderAction(action(service)), called: h.called }).toEqual({ said: { headline: `${service}: buy`, detail: undefined }, called: [] });
    });

    it.each(NAMES)("`render-action` for an action of the service %s, whose plugin is loaded and has the hook: that plugin's words", (service) => {
        const h = made();
        h.loaded(service);
        // FAULT CAUGHT: a plugin that is loaded is not found loaded, and is never asked.
        expect({ said: h.host.renderAction(action(service)), called: h.called }).toEqual({ said: { headline: "Buy one", detail: "/orders" }, called: [`${service}:plugin ${ROLES_HOOK}.render`] });
    });

    it.each(NAMES)("`working-on` for an account whose auth service is %s, whose plugin is not loaded: none, and that plugin is not asked", (service) => {
        const h = made(service);
        // FAULT CAUGHT: the question whether its plugin is loaded has no answer for such a name, and the host's call fails;
        // a plugin that is not loaded is taken as loaded, and asked.
        expect({ said: h.host.workingOn("alice", action("shop")), called: h.called }).toEqual({ said: { state: "none", headline: "", link: undefined }, called: ["accounts:query api.get-account"] });
    });

    it.each(NAMES)("`working-on` for an account whose auth service is %s, whose plugin is loaded and has the hook: what that plugin says", (service) => {
        const h = made(service);
        h.loaded(service);
        // FAULT CAUGHT: a plugin that is loaded is not found loaded, and is never asked.
        expect({ said: h.host.workingOn("alice", action("shop")), called: h.called }).toEqual({
            said: { state: "deciding", headline: "Waits for bob", link: "/waiting" },
            called: ["accounts:query api.get-account", `${service}:plugin ${ROLES_HOOK}.working-on`],
        });
    });
});
