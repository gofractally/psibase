// THE DOCK'S SIGN-OUT ENDS THE SUPERVISOR'S OWN HOST'S SESSION TOO (host/sign-out.ts), by the same call as any other
// app's (supervisor.ts `hostSignOutAs`), given THIS DOCUMENT'S OWN ORIGIN. What is held here: the frame does not
// refuse its own origin, and the app the plugins are then asked about is `supervisor`, the name the sign-in pages
// signed in (sign-in/device.ts `adoptFromVault("supervisor", ...)`): who it is entered as is read there, and it is
// logged out there, only if that is the account named. (The plugins' side of the two calls is host:accounts
// `api.get-current-user` and host:login `api.logout`, which act on the app at the bottom of the call stack.)
//
// THE PLUGINS HERE ANSWER ONLY WHAT THE REAL ONES EXPORT: the stand-in reads the two plugins' own interface files
// (Host/plugin/accounts and Host/plugin/login, `wit/world.wit`) and refuses a function that is not in them, as the
// real plugin has nothing to call. A logout asked of an interface that was moved or renamed fails here, where a
// stand-in that answered any name let it pass.
import { createTestSupervisor } from "@/test/supervisor-test-harness";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it, vi } from "vitest";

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

const SUPERVISOR = "https://supervisor.psibase.example";
const CHAT = "https://chat.psibase.example";

/** What a plugin of Host exports, by its own interface file: interface → the functions in it. */
const exportsOf = (plugin: string): Map<string, Set<string>> => {
    // (A path, not `new URL(..., import.meta.url)`: the test runner turns that form into an address of its own for a file it does not know.)
    const wit = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "../../../Host/plugin", plugin, "wit/world.wit"), "utf8");
    const found = new Map<string, Set<string>>();
    for (const part of wit.split(/^interface\s+/m).slice(1)) {
        const name = /^([a-z][a-z0-9-]*)\s*\{/.exec(part)?.[1];
        if (!name) continue;
        found.set(name, new Set([...part.slice(0, part.indexOf("\n}")).matchAll(/^\s+([a-z][a-z0-9-]*):\s*func\(/gm)].map((m) => m[1])));
    }
    return found;
};
const HOST: Record<string, Map<string, Set<string>>> = { accounts: exportsOf("accounts"), login: exportsOf("login") };

/** A frame of the supervisor's origin whose plugins say `entered` (app → account). `asked`: each call made of them, with the app it was made about. */
const frame = (entered: Record<string, string | undefined>) => {
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    const supervisor = createTestSupervisor() as unknown as {
        hostSignOutAs(origin: string, account: string): Promise<string | undefined>;
        parentOrigination?: { app?: string; origin?: string };
        supervisorCall: (args: { service: string; plugin?: string; intf?: string; method: string }) => unknown;
        preload: () => Promise<void>;
    };
    const asked: string[] = [];
    vi.spyOn(supervisor, "preload").mockResolvedValue(undefined);
    vi.spyOn(supervisor, "supervisorCall").mockImplementation((args) => {
        const app = supervisor.parentOrigination?.app ?? "";
        asked.push(`${app}@${supervisor.parentOrigination?.origin}: ${args.service}:${args.plugin} ${args.intf}.${args.method}`);
        // (As the real plugin: a function it does not export is not there to be called.)
        if (args.service !== "host" || !HOST[args.plugin ?? ""]?.get(args.intf ?? "")?.has(args.method)) {
            throw new Error(`${args.service}:${args.plugin} exports no ${args.intf}.${args.method}`);
        }
        // (WHICH PLUGIN DOES WHAT: host:login's logout ends the session; host:accounts' answer is the record.)
        if (args.plugin === "login" && args.intf === "api" && args.method === "logout") delete entered[app];
        return args.plugin === "accounts" && args.intf === "api" && args.method === "get-current-user" ? entered[app] : undefined;
    });
    return { supervisor, asked, entered };
};

describe("the frame logs its own host out as an account (`hostSignOutAs` with this document's own origin)", () => {
    afterEach(() => vi.restoreAllMocks());

    it("THE APP ASKED ABOUT IS `supervisor`, at this origin: entered as the account named, it is logged out there, and the frame says who it was", async () => {
        const { supervisor, asked, entered } = frame({ supervisor: "alice", chat: "alice" });
        expect(await supervisor.hostSignOutAs(SUPERVISOR, "alice")).toBe("alice");
        expect(asked).toEqual([`supervisor@${SUPERVISOR}: host:accounts api.get-current-user`, `supervisor@${SUPERVISOR}: host:login api.logout`]);
        // (Its own app and no other.)
        expect(entered).toEqual({ chat: "alice" });
        // (Nothing of the turn is left behind: the next one, for another app, is that app's.)
        expect(await supervisor.hostSignOutAs(CHAT, "alice")).toBe("alice");
        expect(asked.slice(2)).toEqual([`chat@${CHAT}: host:accounts api.get-current-user`, `chat@${CHAT}: host:login api.logout`]);
        expect(entered).toEqual({});
    });

    it("the stand-in knows the plugins as they are: the logout is host:login's, and host:accounts has none to call", () => {
        expect(HOST.login.get("api")?.has("logout")).toBe(true);
        expect(HOST.accounts.get("api")?.has("get-current-user")).toBe(true);
        expect([...HOST.accounts.values()].some((functions) => functions.has("logout"))).toBe(false);
    });

    it("ENTERED AS ANOTHER ACCOUNT, or as nobody: it is asked who, nothing is logged out, and the frame says who it is", async () => {
        const another = frame({ supervisor: "bob" });
        expect(await another.supervisor.hostSignOutAs(SUPERVISOR, "alice")).toBe("bob");
        expect(another.asked).toEqual([`supervisor@${SUPERVISOR}: host:accounts api.get-current-user`]);
        expect(another.entered).toEqual({ supervisor: "bob" });
        const nobody = frame({});
        expect(await nobody.supervisor.hostSignOutAs(SUPERVISOR, "alice")).toBeUndefined();
        expect(nobody.asked).toEqual([`supervisor@${SUPERVISOR}: host:accounts api.get-current-user`]);
    });
});
