// THE DOCK'S SIGN-OUT ENDS THE SUPERVISOR'S OWN HOST'S SESSION TOO (host/sign-out.ts), by the same call as any other
// app's (supervisor.ts `hostSignOutAs`), given THIS DOCUMENT'S OWN ORIGIN. What is held here: the frame does not
// refuse its own origin, and the app the plugins are then asked about is `supervisor`, the name the sign-in pages
// signed in (sign-in/device.ts `adoptFromVault("supervisor", ...)`): who it is entered as is read there, and it is
// logged out there, only if that is the account named. (The plugins' side of the two calls is Host accounts
// `get-current-user` and `active-app logout`, which act on the app at the bottom of the call stack.)
import { createTestSupervisor } from "@/test/supervisor-test-harness";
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

/** A frame of the supervisor's origin whose plugins say `entered` (app → account). `asked`: each call made of them, with the app it was made about. */
const frame = (entered: Record<string, string | undefined>) => {
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    const supervisor = createTestSupervisor() as unknown as {
        hostSignOutAs(origin: string, account: string): Promise<string | undefined>;
        parentOrigination?: { app?: string; origin?: string };
        supervisorCall: (args: { intf?: string; method: string }) => unknown;
        preload: () => Promise<void>;
    };
    const asked: string[] = [];
    vi.spyOn(supervisor, "preload").mockResolvedValue(undefined);
    vi.spyOn(supervisor, "supervisorCall").mockImplementation((args) => {
        const app = supervisor.parentOrigination?.app ?? "";
        asked.push(`${app}@${supervisor.parentOrigination?.origin}: ${args.intf}.${args.method}`);
        if (args.method === "logout") delete entered[app];
        return args.method === "get-current-user" ? entered[app] : undefined;
    });
    return { supervisor, asked, entered };
};

describe("the frame logs its own host out as an account (`hostSignOutAs` with this document's own origin)", () => {
    afterEach(() => vi.restoreAllMocks());

    it("THE APP ASKED ABOUT IS `supervisor`, at this origin: entered as the account named, it is logged out there, and the frame says who it was", async () => {
        const { supervisor, asked, entered } = frame({ supervisor: "alice", chat: "alice" });
        expect(await supervisor.hostSignOutAs(SUPERVISOR, "alice")).toBe("alice");
        expect(asked).toEqual([`supervisor@${SUPERVISOR}: api.get-current-user`, `supervisor@${SUPERVISOR}: active-app.logout`]);
        // (Its own app and no other.)
        expect(entered).toEqual({ chat: "alice" });
        // (Nothing of the turn is left behind: the next one, for another app, is that app's.)
        expect(await supervisor.hostSignOutAs(CHAT, "alice")).toBe("alice");
        expect(asked.slice(2)).toEqual([`chat@${CHAT}: api.get-current-user`, `chat@${CHAT}: active-app.logout`]);
    });

    it("ENTERED AS ANOTHER ACCOUNT, or as nobody: it is asked who, nothing is logged out, and the frame says who it is", async () => {
        const another = frame({ supervisor: "bob" });
        expect(await another.supervisor.hostSignOutAs(SUPERVISOR, "alice")).toBe("bob");
        expect(another.asked).toEqual([`supervisor@${SUPERVISOR}: api.get-current-user`]);
        expect(another.entered).toEqual({ supervisor: "bob" });
        const nobody = frame({});
        expect(await nobody.supervisor.hostSignOutAs(SUPERVISOR, "alice")).toBeUndefined();
        expect(nobody.asked).toEqual([`supervisor@${SUPERVISOR}: api.get-current-user`]);
    });
});
