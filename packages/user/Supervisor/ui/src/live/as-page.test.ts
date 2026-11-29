// `Supervisor.asPage`: the one turn with the plugins that live/ is
// given. The plugins here are fakes put where the loader would put them.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Plugins } from "@/plugin/plugins";
import { Supervisor } from "@/supervisor";

import { NeedsUser, NotAllowed, UNAUTHORIZED_CODE } from "./home-page";

vi.mock("../plugin/plugin-loader", () => ({
    PluginLoader: class {
        trackPlugins() {}
        async processPlugins() {}
        async awaitReady() {}
    },
}));

// The network is "net"; a page's app is the first label of its host.
vi.mock("../utils", () => ({
    networkNamePromise: Promise.resolve("net"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "net",
    chainId: "chain-id",
    isEmbedded: false,
    setQueryToken: vi.fn(),
    serviceFromOrigin: (origin: string) => new URL(origin).hostname.split(".")[0],
    assert: (condition: unknown, message: string) => {
        if (!condition) throw new Error(message);
    },
    wasmFromUrl: vi.fn(),
}));

const HOME = "https://www.psibase.localhost";

type Call = { plugin: string; intf?: string; method: string; params: unknown[]; stack: string[] };

/** A supervisor whose plugins are `answer`; every call into one is in `calls`. */
const setUp = (answer: (call: Call, supervisor: Supervisor) => unknown) => {
    const supervisor = new Supervisor();
    const calls: Call[] = [];
    let instances = 0;
    const fake = (service: string, plugin: string) => {
        let live = false;
        return {
            id: { service, plugin },
            instantiate: async () => {
                if (!live) ++instances;
                live = true;
            },
            dispose: () => {
                const was = live;
                if (was) --instances;
                live = false;
                return was;
            },
            call: (intf: string | undefined, method: string, params: unknown[]) => {
                if (!live) throw new Error(`${service}:${plugin} is not instantiated`);
                const call = {
                    plugin: `${service}:${plugin}`,
                    intf,
                    method,
                    params,
                    stack: supervisor.getServiceStack(),
                };
                calls.push(call);
                return answer(call, supervisor);
            },
        };
    };
    // Where the loader would have put them.
    vi.spyOn(supervisor as any, "doPreload").mockImplementation(async function (
        this: Supervisor,
        ...args: unknown[]
    ) {
        const plugins = (this as unknown as { plugins: Plugins }).plugins as any;
        const wanted = [
            ...(args[0] as { service: string; plugin: string }[]),
            { service: "host", plugin: "accounts" },
            { service: "perms", plugin: "plugin" },
            { service: "transact", plugin: "admin" },
        ];
        for (const { service, plugin } of wanted) {
            const context = plugins.getServiceContext(service);
            if (!context.plugins.some((p: any) => p.id.plugin === plugin))
                context.plugins.push(fake(service, plugin));
        }
    });
    return { supervisor, calls, instances: () => instances };
};

/** The host's plugins: alice is signed in and has these tokens. */
const host = (call: Call) => {
    if (call.method === "get-current-user") {
        // As the real plugin does: who is signed in is read from
        // localStorage, which is what the supervisor's check of a change of
        // user watches. (Through the prototype: the test environment's
        // storage hands out a cached `getItem`.)
        Object.getPrototypeOf(localStorage).getItem.call(localStorage, "fake.current-user");
        return "alice";
    }
    if (call.method === "get-active-query-token")
        return { tokens2: "tok-tokens2", www: "tok-home" }[call.params[0] as string] ?? null;
    if (call.plugin === "transact:admin") return null;
    throw new Error(`unexpected ${call.plugin} ${call.method}`);
};

beforeEach(() => vi.clearAllMocks());
afterEach(() => vi.restoreAllMocks());

describe("Supervisor.asPage", () => {
    it("calls the app's host:home/view as the page that asked, with the token for that app", async () => {
        const t = setUp((call) =>
            call.plugin === "tokens2:plugin" ? `${call.method} said` : host(call),
        );
        const got = await t.supervisor.asPage(HOME, "tokens2", (turn) => ({
            caller: turn.caller,
            user: turn.user,
            token: turn.token,
            said: turn.view("query", [1, "two"]),
        }));
        expect(got).toEqual({
            caller: "www",
            user: "alice",
            token: "tok-tokens2",
            said: "query said",
        });

        const view = t.calls.find((c) => c.plugin === "tokens2:plugin")!;
        expect(view).toMatchObject({ intf: "view", method: "query", params: [1, "two"] });
        // The plugin sees the home page as its caller: its own
        // authorization is asked about "www", not about the supervisor.
        expect(view.stack).toEqual(["www", "tokens2"]);
        // The token was asked for the app named to the turn, and the user
        // signed in at the home page.
        expect(
            t.calls.filter((c) => c.method === "get-active-query-token").map((c) => c.params),
        ).toEqual([["tokens2", "alice"]]);
        // A view only reads: the transaction context is emptied before and
        // after, and never finished.
        const tx = t.calls.filter((c) => c.plugin === "transact:admin").map((c) => c.method);
        expect(tx).toEqual(["start-tx", "start-tx"]);
        expect(t.calls.at(-1)!.method).toBe("start-tx");
        // Every plugin instance is gone afterwards.
        expect(t.instances()).toBe(0);
    });

    it("says who the page is from its origin, and calls as that app", async () => {
        const t = setUp((call) => (call.plugin === "tokens2:plugin" ? "ok" : host(call)));
        const as = (origin: string) =>
            t.supervisor.asPage(origin, "tokens2", (turn) => {
                turn.view("query", []);
                return turn.caller;
            });
        expect(await as("https://mail.psibase.localhost")).toBe("mail");
        // The older homepage app, under the network's name: not `www`.
        expect(await as("https://net.psibase.localhost")).toBe("homepage");
        expect(await as(HOME)).toBe("www");
        // Each plugin was asked as that app: its authorization decides.
        expect(t.calls.filter((c) => c.plugin === "tokens2:plugin").map((c) => c.stack[0])).toEqual([
            "mail",
            "homepage",
            "www",
        ]);
    });

    it("asks the user with the permission prompt, about the page's app and nobody else", async () => {
        let answer: () => unknown = () => true;
        const t = setUp((call) =>
            call.plugin === "perms:plugin" ? answer() : host(call),
        );
        const ask = () =>
            t.supervisor.asPage("https://mail.psibase.localhost", undefined, (turn) =>
                turn.askUser("See things"),
            );
        expect(await ask()).toBe(true);
        const asked = t.calls.find((c) => c.plugin === "perms:plugin")!;
        expect(asked).toMatchObject({
            intf: "api",
            method: "is-authorized",
            // Who is asking is the page's app; nobody is pre-approved.
            params: ["mail", "high", ["", "", "See things"], "live-apps", []],
        });
        // The supervisor is the one asked about: the plugin's caller.
        expect(asked.stack).toEqual(["mail", "supervisor", "perms"]);
        answer = () => false;
        expect(await ask()).toBe(false);
        // The user has to be asked: the stored question is left alone (the
        // transaction context is not emptied after it).
        answer = () => t.supervisor.requestPrompt();
        t.calls.length = 0;
        await expect(ask()).rejects.toBeInstanceOf(NeedsUser);
        expect(t.calls.at(-1)).toMatchObject({ plugin: "perms:plugin" });
        expect(t.instances()).toBe(0);
    });

    it("reports the storage entries the user was read from, and refuses a turn that is not synchronous", async () => {
        localStorage.setItem("who", "alice");
        sessionStorage.setItem("elsewhere", "x");
        const t = setUp((call) => {
            if (call.method !== "get-current-user") return host(call);
            // As host:accounts does: from the supervisor's storage. (Read
            // through the prototype, which is how a browser finds
            // `getItem`; the test environment's storage hands out a method
            // it looked up once, so a call written plainly here would not
            // pass through what `asPage` watches.)
            const read = (storage: Storage, key: string) =>
                Object.getPrototypeOf(storage).getItem.call(storage, key);
            read(sessionStorage, "elsewhere");
            read(localStorage, "absent");
            return read(localStorage, "who");
        });
        // Read outside the question: not part of the mark.
        localStorage.getItem("other");
        const turn = await t.supervisor.asPage(HOME, undefined, (found) => ({
            user: found.user,
            userKeys: found.userKeys,
        }));
        expect(turn).toEqual({
            user: "alice",
            userKeys: [
                { key: "absent", value: null },
                { key: "who", value: "alice" },
            ],
        });
        // Reading is as it was afterwards.
        expect(localStorage.getItem("who")).toBe("alice");

        await expect(
            t.supervisor.asPage(HOME, undefined, async (found) => found.user),
        ).rejects.toThrow("A turn with the plugins must be synchronous");
        expect(t.instances()).toBe(0);
    });

    it("gives no token without an app, and none the user does not have", async () => {
        const t = setUp((call) => (call.plugin === "mail:plugin" ? "ok" : host(call)));
        expect(
            await t.supervisor.asPage(HOME, undefined, (turn) => [turn.user, turn.token]),
        ).toEqual(["alice", undefined]);
        expect(t.calls.some((c) => c.method === "get-active-query-token")).toBe(false);
        // Without an app there is no view to call.
        await expect(
            t.supervisor.asPage(HOME, undefined, (turn) => turn.view("query", [])),
        ).rejects.toThrow("This turn names no app");
        // Alice has no token for mail: not the home page's, not tokens2's.
        expect(await t.supervisor.asPage(HOME, "mail", (turn) => turn.token)).toBeUndefined();
    });

    it("turns a plugin that would ask the user, or says no, into NotAllowed", async () => {
        const asks = setUp((call, supervisor) =>
            call.plugin === "chat:plugin" ? supervisor.requestPrompt() : host(call),
        );
        await expect(
            asks.supervisor.asPage(HOME, "chat", (turn) => turn.view("query", [])),
        ).rejects.toBeInstanceOf(NotAllowed);

        const refuses = setUp((call) => {
            if (call.plugin !== "chat:plugin") return host(call);
            throw {
                name: "ComponentError",
                message: "Unauthorized call to: query",
                payload: {
                    code: UNAUTHORIZED_CODE,
                    message: "Unauthorized call to: query",
                    producer: { service: "chat", plugin: "plugin" },
                },
            };
        });
        await expect(
            refuses.supervisor.asPage(HOME, "chat", (turn) => turn.view("query", [])),
        ).rejects.toBeInstanceOf(NotAllowed);
        // Any other failure of the plugin is its own.
        const fails = setUp((call) => {
            if (call.plugin !== "chat:plugin") return host(call);
            throw new Error("it broke");
        });
        await expect(
            fails.supervisor.asPage(HOME, "chat", (turn) => turn.view("query", [])),
        ).rejects.toThrow("it broke");
        // After each, the context is emptied and the instances are gone.
        for (const t of [asks, refuses, fails]) {
            expect(t.calls.at(-1)).toMatchObject({ plugin: "transact:admin", method: "start-tx" });
            expect(t.instances()).toBe(0);
        }
    });

    it("fails a turn in which finding the current user read nothing from localStorage", async () => {
        // If who is signed in ever stops being read from localStorage, the
        // check of a change of user could no longer notice one. That must
        // break loudly, not pass for ever.
        const { withStorageMark, unchanged } = await import("./home-page");
        expect(() => withStorageMark(() => "alice")).toThrow(/read nothing from localStorage/);
        expect(unchanged([])).toBe(false);
    });
});
