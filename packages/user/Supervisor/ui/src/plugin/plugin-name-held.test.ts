// A PLUGIN'S ID IS HELD TO ITS FORM BEFORE ANYTHING IS ASKED OF A HOST FOR IT (plugin-name.ts).
//
// The SERVICE is an account's name, by the tree's shared rule (it may begin with a digit: a service is an account).
// The PLUGIN's own name is 1 to 32 of a-z, 0-9 and the hyphen, and does not begin with a hyphen. Both are words from
// outside: a page's message, a plugin's import, what the device kept.
//
// Held at each place a name passes before a host is asked:
//   - THE SET'S TWO DOORS, `Plugins.getPlugin` and `Plugins.getAssertPlugin`. An id that is refused makes no context
//     of a service (the dependency service is asked nothing) and no plugin (no address of its file is made);
//     nothing of it stays in the set or is noted; and whoever asked is told, in the host's words. An id that fits is
//     made as ever.
//   - THE LOADER'S WALK (plugin-loader.ts), which goes through the first door: a walk that reaches a refused id, as
//     one of its roots or as a plugin's import, fails with that refusal.
//   - THE LIST OF WHAT AN APP NEEDED LAST TIME (prefetch.ts `warm`), read from the device's storage at a page's
//     start: a kept name that is refused is passed over, and what fits beside it is asked for.
// (The list an app's build wrote is read by the same rule for a plugin's own name: warm.ts `readList`, warm.test.ts.)
import type { QualifiedPluginId } from "@psibase/common-lib";
import { beforeEach, describe, expect, it, vi } from "vitest";

const heard = vi.hoisted(() => ({
    /** Every question asked by GraphQL. */
    questions: [] as string[],
    /** The addresses a plugin made for its own file (plugin.ts), in the order they were made. */
    addresses: [] as string[],
    /** The files `warm` asked the current versions of, one list for each time it asked. */
    versions: [] as { service: string; path: string }[][],
}));
vi.mock("@psibase/common-lib", async (actual) => ({
    ...(await actual<typeof import("@psibase/common-lib")>()),
    // (The supervisor's own question for the network's name is answered; the dependency service knows no service here: no map.)
    postGraphQLGetJson: vi.fn(async (_url: string, query: string) => {
        heard.questions.push(query);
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
vi.mock("./prefetch", async (actual) => {
    const real = await actual<typeof import("./prefetch")>();
    return {
        ...real,
        // The address a plugin makes for its file is noted, and is the real one.
        pluginUrl: (id: QualifiedPluginId) => {
            const url = real.pluginUrl(id);
            heard.addresses.push(url);
            return url;
        },
    };
});
vi.mock("./file-cache", () => ({
    currentVersions: async (files: { service: string; path: string }[]) => {
        heard.versions.push(files);
        return undefined;
    },
    fileKey: ({ service, path }: { service: string; path: string }) => `${service}${path}`,
    // No file is kept on the device in these rows.
    keepFile: async () => undefined,
    keepsAny: async () => false,
    keptFile: async () => undefined,
}));

import type { Supervisor } from "../supervisor";
import { PluginLoader } from "./plugin-loader";
import { Plugins } from "./plugins";

/** An id as it may come from outside: either name may be something that is no text. */
const id = (service: unknown, plugin: unknown) => ({ service, plugin }) as QualifiedPluginId;

/** Ids that are refused, one of each kind. */
const REFUSED = [
    { why: "a service with a capital", given: id("Shop", "plugin") },
    { why: "a service with a dot", given: id("shop.example", "plugin") },
    { why: "a service with an underscore", given: id("sh_op", "plugin") },
    { why: "a service with a slash", given: id("shop/x", "plugin") },
    { why: "a service with a colon", given: id("shop:1", "plugin") },
    { why: "a service with a quote", given: id('sh"op', "plugin") },
    { why: "a service with a space", given: id("sh op", "plugin") },
    { why: "a service, a hyphen first", given: id("-shop", "plugin") },
    { why: "a service of 25", given: id("s".repeat(25), "plugin") },
    { why: "an empty service", given: id("", "plugin") },
    { why: "a service that is no text", given: id(["shop"], "plugin") },
    { why: "a plugin with a slash", given: id("shop", "a/b") },
    { why: "a plugin with dots", given: id("shop", "../a") },
    { why: "a plugin with a capital", given: id("shop", "Plugin") },
    { why: "a plugin, a hyphen first", given: id("shop", "-a") },
    { why: "a plugin of 33", given: id("shop", "p".repeat(33)) },
    { why: "an empty plugin", given: id("shop", "") },
    { why: "a plugin that is no text", given: id("shop", ["plugin"]) },
    { why: "a plugin with a line end", given: id("shop", "plugin\n") },
];

/** Ids that fit, at the edges of the rule. */
const KEPT = [
    { why: "plain names", given: id("shop", "plugin") },
    { why: "a service, a digit first", given: id("1shop", "plugin") },
    { why: "a service of 24", given: id("s".repeat(24), "plugin") },
    { why: "a service with a hyphen", given: id("x-admin", "plugin") },
    { why: "a plugin, a digit first", given: id("shop", "0-plugin") },
    { why: "a plugin of 32", given: id("shop", "p".repeat(32)) },
    { why: "a plugin, two hyphens together", given: id("shop", "a--b") },
    { why: "a plugin, a hyphen last", given: id("shop", "a-") },
];

/** The host's words for an id it refuses. */
const words = (given: QualifiedPluginId) =>
    `Plugin name refused: ${JSON.stringify(given.service)}:${JSON.stringify(given.plugin)} is no plugin's name. The service is an account's name; the plugin's own name is 1 to 32 of a-z, 0-9 and the hyphen, and does not begin with a hyphen.`;
/** What a refusal of `given` is: its kind, its words, and the id it names. */
const refusalOf = (given: QualifiedPluginId) => ({ kind: "PluginNameRefused", words: words(given), of: given });
/** What was thrown, as `refusalOf` says it. */
const thrown = (failure: unknown) => {
    const e = failure as { constructor?: { name?: string }; message?: string; pluginId?: unknown };
    return { kind: e?.constructor?.name, words: e?.message, of: e?.pluginId };
};
/** The questions the dependency service was asked. */
const dependencyQuestions = () => heard.questions.filter((query) => query.includes("depsFor"));
/** The dependency service's question about `service`, as it is asked. */
const questionAbout = (service: string) => `query { depsFor(service: "${service}") { deps { name service }}}`;
/** The address of a plugin's file. */
const addressOf = (given: QualifiedPluginId) => `https://${given.service}.psibase.localhost/${given.plugin}.wasm`;
/** The context the set keeps for `service`, reached as the test harness reaches it (test/supervisor-test-harness.ts). */
const contextOf = (plugins: Plugins, service: string) => (plugins as unknown as { getServiceContext(service: string): { plugins: unknown[] } }).getServiceContext(service);

/** The addresses of the plugins' files the browser was asked to fetch, in order. */
const fetched: string[] = [];
/** The browser's request, played: it is noted, and answered with a file of no bytes. */
const answered = async (input: RequestInfo | URL) => {
    if (String(input).endsWith(".wasm")) fetched.push(String(input));
    return { ok: true, json: async () => ({ data: { depsFor: null } }), arrayBuffer: async () => new ArrayBuffer(0) };
};

beforeEach(() => {
    window.location.href = "https://supervisor.psibase.localhost/";
    window.localStorage.clear();
    heard.questions.length = 0;
    heard.addresses.length = 0;
    heard.versions.length = 0;
    fetched.length = 0;
    vi.stubGlobal("fetch", answered);
});

describe("the set's two doors", () => {
    let plugins: Plugins;
    let noted: QualifiedPluginId[];

    beforeEach(() => {
        noted = [];
        plugins = new Plugins({} as Supervisor, (plugin) => void noted.push(plugin), () => undefined);
    });

    it.each(REFUSED)("`getPlugin` of an id that is refused ($why): the host's refusal, and nothing is made, asked, kept or noted", ({ given }) => {
        let said: unknown = "a plugin was handed back";
        try {
            plugins.getPlugin(given);
        } catch (failure) {
            said = thrown(failure);
        }
        // FAULT CAUGHT: the id is not held to its form at this door; or it is held only after the service's context
        // or the plugin was made, so that the dependency service was asked or an address was made.
        expect({ said, questions: dependencyQuestions(), addresses: heard.addresses, noted, kept: plugins.find(given) }).toEqual({
            said: refusalOf(given),
            questions: [],
            addresses: [],
            noted: [],
            kept: undefined,
        });
    });

    it.each(REFUSED)("`getAssertPlugin` of an id that is refused ($why): the same refusal, and nothing is made, asked or kept", ({ given }) => {
        let said: unknown = "a plugin was handed back";
        try {
            plugins.getAssertPlugin(given);
        } catch (failure) {
            said = thrown(failure);
        }
        // FAULT CAUGHT: the id is not held to its form at this door: the context and the plugin are made, and the
        // caller is told only that the plugin was not loaded before.
        expect({ said, questions: dependencyQuestions(), addresses: heard.addresses, kept: plugins.find(given) }).toEqual({
            said: refusalOf(given),
            questions: [],
            addresses: [],
            kept: undefined,
        });
    });

    it.each(KEPT)("an id that fits ($why) is made as ever: the dependency service is asked about its service, its file's address is made, it is noted, and the second door hands it back", ({ given }) => {
        const first = plugins.getPlugin(given);
        // FAULT CAUGHT: the rule is narrower than it says (a letter first, single hyphens only, a shorter name).
        expect({ new: first.new, of: first.plugin.id, questions: dependencyQuestions(), addresses: heard.addresses, noted }).toEqual({
            new: true,
            of: given,
            questions: [questionAbout(given.service)],
            addresses: [addressOf(given)],
            noted: [given],
        });
        // FAULT CAUGHT: the second door holds an id to another rule than the first.
        expect(plugins.getAssertPlugin(given)).toBe(first.plugin);
    });
});

describe("the loader's walk", () => {
    const SHOP = id("shop", "plugin");
    const BOB = id("bob", "plugin");
    const BAD = id("shop/x", "plugin");

    it("a walk with a refused id among its roots fails with that refusal, and nothing is asked for it", async () => {
        const plugins = new Plugins({} as Supervisor, () => undefined, () => undefined);
        const loader = new PluginLoader(plugins);
        loader.trackPlugins([BOB, BAD]);
        const said = await loader.processPlugins().then(() => "the walk went on", thrown);
        // FAULT CAUGHT: the walk goes on past an id that is refused; or it asks for it first.
        expect({ said, questions: dependencyQuestions(), addresses: heard.addresses }).toEqual({ said: refusalOf(BAD), questions: [questionAbout("bob")], addresses: [addressOf(BOB)] });
    });

    it("a walk that reaches a refused id as a plugin's import fails with that refusal, and nothing is asked for it", async () => {
        const plugins = new Plugins({} as Supervisor, () => undefined, () => undefined);
        // A plugin that is there, and imports one plugin whose id fits and one whose id is refused.
        contextOf(plugins, "shop").plugins.push({ id: SHOP, ready: Promise.resolve(), fetched: Promise.resolve(new Uint8Array()), getDependencies: async () => [BOB, BAD] });
        const loader = new PluginLoader(plugins);
        loader.trackPlugins([SHOP]);
        const said = await loader.processPlugins().then(() => "the walk went on", thrown);
        // FAULT CAUGHT: an import is not held to the rule a page's own call is held to.
        expect({ said, questions: dependencyQuestions(), addresses: heard.addresses }).toEqual({
            said: refusalOf(BAD),
            questions: [questionAbout("shop"), questionAbout("bob")],
            addresses: [addressOf(BOB)],
        });
    });
});

describe("the list of what an app needed last time, read at a page's start (prefetch.ts `warm`)", () => {
    /** The storage's key of the record (prefetch.ts). */
    const KEY = "psibase.plugin-graph.v1";
    const BOB = id("bob", "plugin");
    const ALICE = id("alice", "0-plugin");

    it("a kept name that is refused is passed over: no version, no file and no dependency map is asked for it; what fits beside it is asked for", async () => {
        window.localStorage.setItem(
            KEY,
            JSON.stringify({
                shop: ["bob:plugin", "Bob:plugin", "bob.example:plugin", "bob/x:plugin", "outside.example/:plugin", "bob:a/b", "bob:-a", `bob:${"p".repeat(33)}`, "alice:0-plugin"],
            }),
        );
        vi.resetModules();
        const page = await import("./prefetch");
        const maps: string[] = [];
        page.warm("shop", async (service) => void maps.push(service));
        // (The last name of the list is the last file asked for: once it has been answered, every file was asked for.)
        await page.takeBytes(addressOf(ALICE));
        // FAULT CAUGHT: a kept name is asked for as it stands: its version, its file at the address made of it, or
        // the dependency map of its service.
        expect({ versions: heard.versions, fetched, maps }).toEqual({
            versions: [
                [
                    { service: "bob", path: "/plugin.wasm" },
                    { service: "alice", path: "/0-plugin.wasm" },
                ],
            ],
            fetched: [addressOf(BOB), addressOf(ALICE)],
            maps: ["bob", "alice"],
        });
    });
});
