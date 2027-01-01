// WHO A PAGE'S OWN APP IS ENTERED AS AND THEIR TOKEN, AS EACH OF THE SUPERVISOR'S TWO FRAMES ANSWERS THE HOST OF
// CLIENT PLUGINS (gofractally/psibase#3738): the `identity` that main.ts (the frame with the plugins' host) and
// host-entry.ts (the host-only frame) hand to host/frame.ts, each taken FROM THE REAL FILE, loaded once, and asked
// as the host asks it. Both call one rule (host/identity-frame.ts), and the same cases are held through each.
//
// WHAT STANDS IN: the host of client plugins (it notes what each frame hands it and does nothing else); the legacy
// key store behind each frame (it notes every entry called on it and answers, for a page, what a case has it say:
// under a prompt that is who THE APP THE PROMPT IS FOR is entered as, with that account's token for the page's app);
// this document's storage as the direct reader sees it (the key store's records, sealed as the legacy writer seals
// them: host/reader-test-stores.ts).
// WHAT DOES NOT: the rule, the direct reader (host/token-reader.ts), the host-only frame's start of the legacy path
// (legacy-start.ts), and `tokenFor` (host/frame.ts), which says what of an answer the host is handed as a token.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { CLIENT_PLUGIN_REQUEST, isSupervisorInitialized } from "@psibase/common-lib/messaging";

import { LATER, stores, text, writer } from "./host/reader-test-stores";

const NETWORK = "net.example:8443";
const MINE = `https://supervisor.${NETWORK}`;
/** The page that asks: a page of the app `host`, in a prompt. */
const HOST_PAGE = `https://host.${NETWORK}`;
const CHAIN = "C0FFEE";
const [ALICE, BOB, CAROL] = ["alice", "bob", "carol"];

type Said = { user: string | undefined; token: string | undefined };
type Services = { identity(origin: string, expected: string): Promise<Said> };

const stood = vi.hoisted(() => {
    const state = {
        /** What each frame handed the host of client plugins, in the order the frames made one. */
        services: [] as unknown[],
        made: undefined as (() => void) | undefined,
        /** The legacy key store: what it answers for a page, every entry of it that was called, and what its take-up does to the records. */
        says: { user: undefined, token: undefined } as { user: string | undefined; token: string | undefined },
        calls: [] as unknown[][],
        takesUp: undefined as (() => void) | undefined,
        /** This document's storage, as the direct reader is handed it. */
        env: undefined as unknown,
        legacy: () =>
            new Proxy(
                {},
                {
                    get: (_target, name) =>
                        typeof name === "string" && name !== "then"
                            ? async (...given: unknown[]) => {
                                  state.calls.push([name, ...given]);
                                  if (name === "seedFor") state.takesUp?.();
                                  return name === "hostIdentity" ? state.says : undefined;
                              }
                            : undefined,
                },
            ),
    };
    return state;
});
vi.mock("./supervisor", () => ({
    Supervisor: function () {
        return stood.legacy();
    },
}));
vi.mock("./host/frame", () => ({
    createClientPluginHost: (services: unknown) => {
        stood.services.push(services);
        stood.made?.();
        return { handle: () => undefined, serves: () => [], reread: async () => false, sawEvent: () => undefined };
    },
}));
vi.mock("./host/token-reader", async (original) => ({ ...(await original<typeof import("./host/token-reader")>()), browserEnv: () => stood.env }));
vi.mock("./host/chain-id", () => ({ askChainId: async () => "C0FFEE" }));
vi.mock("./main-page", () => ({ MainPage: () => null }));
vi.mock("react-dom/client", () => ({ createRoot: () => ({ render: () => undefined }) }));
vi.mock("./utils", () => ({
    networkNamePromise: Promise.resolve("net"),
    chainIdPromise: Promise.resolve("C0FFEE"),
    networkName: "net",
    chainId: "C0FFEE",
    isEmbedded: true,
    setQueryToken: () => undefined,
    serviceFromOrigin: (origin: string) => new URL(origin).hostname.split(".")[0],
    assert: (condition: unknown, message: string) => {
        if (!condition) throw new Error(message);
    },
    wasmFromUrl: async () => new Uint8Array(),
}));
vi.mock("./client-key", () => ({ loadClientKey: async () => undefined }));
vi.mock("./device-storage", () => ({ createDeviceStorage: () => ({}) }));
vi.mock("./vault-client", async (original) => ({ ...(await original<typeof import("./vault-client")>()), vaultRequest: async () => ({ ok: false, code: "unavailable" }) }));
vi.mock("./own-events", () => ({ registerOwnEvents: () => undefined }));

const KEY = Buffer.alloc(32, 7).toString("base64url");
const part = (of: string) => Buffer.from(of).toString("base64url");
/** A token of `account`, as the node writes one: live at the stores' own moment. */
const jwt = (account: string) => `${part('{"typ":"JWT"}')}.${part(JSON.stringify({ sub: account, aud: "net.example", exp: LATER }))}.c2ln`;
/**
 * The key store's records as the legacy path leaves them for `app`: who it is entered as, and each of `tokens`'
 * token for it. `entered`: the stored name of the record of who the app is entered as.
 */
const kept = async (app: string, as: string, tokens: string[]) => {
    const w = await writer(KEY);
    const [entered, user] = await w.seal(`${CHAIN}:non-trx:host:logged_in_user:${app}`, text.encode(as));
    const local: Record<string, string> = { [entered]: user };
    for (const account of tokens) {
        const [name, token] = await w.seal(`${CHAIN}:non-trx:host:query_tokens-${account}:${app}`, text.encode(jwt(account)));
        local[name] = token;
    }
    return { local, entered };
};
/** The direct reader is handed these records. */
const holds = (local: Record<string, string>) => void (stood.env = stores({ local, clientKey: KEY }).env);

const NOBODY: Said = { user: undefined, token: undefined };

/** THE PAGE OF `host`: this frame's parent. What a frame told it. */
const told: unknown[] = [];
let onTold: (() => void) | undefined;
const page = {
    postMessage: (message: unknown) => {
        told.push(message);
        onTold?.();
    },
} as unknown as Window;
/** THE SUPERVISOR'S OWN PAGE, with the prompt: the top window. */
const prompt = { location: { origin: MINE }, postMessage: () => undefined } as unknown as Window;

/** Each frame's `identity`, as the file handed it to the host of client plugins. */
const frames = {} as Record<"plugins" | "hostOnly", Services>;
/** What of an answer the host is handed as a token (host/frame.ts, the real one). */
let tokenFor: (identity: Said, user: string) => string | undefined;
/** What a frame said to the console's debug line. */
const said: string[] = [];
let heard: { mockRestore(): void } | undefined;

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${MINE}/`);
    Object.defineProperty(window, "origin", { configurable: true, value: MINE });
    Object.defineProperty(window, "parent", { configurable: true, value: page });
    Object.defineProperty(window, "top", { configurable: true, value: prompt });
    document.body.innerHTML = '<div id="app"></div>';
    ({ tokenFor } = await vi.importActual<typeof import("./host/frame")>("./host/frame"));

    // The host-only frame makes its host as its file loads.
    await import("./host-entry");
    frames.hostOnly = stood.services[0] as Services;

    // The frame with the plugins' host makes one when a page first asks for it, once its doors are open.
    const started = new Promise<void>((resolve) => (onTold = () => told.some(isSupervisorInitialized) && resolve()));
    await import("./main");
    await started;
    const made = new Promise<void>((resolve) => (stood.made = resolve));
    window.dispatchEvent(new MessageEvent("message", { data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "close" }, origin: HOST_PAGE, source: page }));
    await made;
    frames.plugins = stood.services[1] as Services;
});
beforeEach(() => {
    stood.says = NOBODY;
    stood.calls.length = 0;
    stood.takesUp = undefined;
    said.length = 0;
    heard = vi.spyOn(console, "debug").mockImplementation((...words: unknown[]) => void said.push(words.join(" ")));
});
afterEach(() => {
    heard?.mockRestore();
});

describe.each([
    // (`takenUp`: what the frame asks of the legacy key store before anything is read.)
    ["the frame with the plugins' host (main.ts)", "plugins", [["seedFor", HOST_PAGE]]],
    ["the host-only frame (host-entry.ts)", "hostOnly", []],
] as const)("who a page's own app is entered as and their token, in a prompt: %s", (_frame, which, takenUp) => {
    it("THE PROMPT'S APP IS ENTERED AS NOBODY: the page of `host` is given `host`'s own token", async () => {
        holds((await kept("host", ALICE, [ALICE])).local);
        stood.says = NOBODY;
        const answer = await frames[which].identity(HOST_PAGE, ALICE);
        // FAULT (main.ts asks the legacy key store alone, as it did): red here in the frame with the plugins' host, nobody and no token.
        // FAULT (host-entry.ts asks the legacy key store alone): red here in the host-only frame, nobody and no token.
        expect({ answer, token: tokenFor(answer, ALICE) }).toEqual({ answer: { user: ALICE, token: jwt(ALICE) }, token: jwt(ALICE) });
    });

    it("THE PROMPT'S APP IS ENTERED AS ANOTHER ACCOUNT: the page of `host` is served as the account `host` ITSELF is entered as, AND THAT IS MEANT (whose page asks decides, not what stands above the frame)", async () => {
        // (`host` entered as alice. The prompt's app is entered as bob, whose token for `host` the key store holds too: that is what the legacy key store answers there.)
        holds((await kept("host", ALICE, [ALICE, BOB])).local);
        stood.says = { user: BOB, token: jwt(BOB) };
        const answer = await frames[which].identity(HOST_PAGE, ALICE);
        // FAULT (main.ts asks the legacy key store alone, as it did): red here in the frame with the plugins' host, bob, and no token for the host.
        // FAULT (the rule asks the legacy key store as well and follows it where it names another account): red here in both frames.
        expect({ answer, token: tokenFor(answer, ALICE), asked: stood.calls }).toEqual({ answer: { user: ALICE, token: jwt(ALICE) }, token: jwt(ALICE), asked: takenUp });
    });

    it.each([
        ["nobody", NOBODY],
        ["another account", { user: BOB, token: jwt(BOB) }],
    ])(
        "`host` IS ENTERED AS NOBODY (it was left since the host started; its token's record still stands): NO TOKEN, and what the legacy key store says is handed on as it came (the prompt's app entered as %s)",
        async (_as, says) => {
            const { local, entered } = await kept("host", ALICE, [ALICE, BOB]);
            holds(local);
            stood.says = says;
            // (Asked while `host` is entered as alice, and answered from the records. Then `host` is left: the record of who it is entered as goes.)
            await frames[which].identity(HOST_PAGE, ALICE);
            delete local[entered];
            stood.calls.length = 0;
            const answer = await frames[which].identity(HOST_PAGE, ALICE);
            // FAULT (the rule keeps what it answered for a page and an account): red here, alice's token from before `host` was left.
            // FAULT (the rule hands the legacy key store's token on as the account's the host was started for): red here where it says another account, that account's token.
            // FAULT (the line reworded, or not said): red here.
            // FAULT (main.ts asks the legacy key store alone, as it did): red here in the frame with the plugins' host, no line.
            expect({ answer, token: tokenFor(answer, ALICE), asked: stood.calls, said }).toEqual({
                answer: says,
                token: undefined,
                asked: [...takenUp, ["hostIdentity", HOST_PAGE]],
                said: ["client host: the token is read the legacy way (no record of who the app is entered as)"],
            });
        },
    );
});

describe("the frame with the plugins' host (main.ts) takes the sign-in up before the records are read, as the legacy key store's own answer begins", () => {
    it("THE APP WAS ENTERED AS ANOTHER ACCOUNT SINCE, WHICH THE TAKE-UP TELLS THE KEY STORE: the host that was started for the earlier account is given NO TOKEN", async () => {
        // (`host` entered as alice, as the records have it until the take-up; keys were placed since for carol.)
        const { local } = await kept("host", ALICE, [ALICE]);
        const after = await kept("host", CAROL, [CAROL]);
        holds(local);
        // The take-up (Supervisor `seedFor`), as it leaves the records: `host` entered as carol, with her token for it.
        stood.takesUp = () => void Object.assign(local, after.local);
        stood.says = { user: CAROL, token: jwt(CAROL) };
        const answer = await frames.plugins.identity(HOST_PAGE, ALICE);
        // FAULT (main.ts gives the rule no take-up): red here, alice's token from the records as they were.
        // FAULT (the rule reads the records before the take-up): red here, the same.
        expect({ answer, token: tokenFor(answer, ALICE), asked: stood.calls, said }).toEqual({
            answer: { user: CAROL, token: jwt(CAROL) },
            token: undefined,
            asked: [
                ["seedFor", HOST_PAGE],
                ["hostIdentity", HOST_PAGE],
            ],
            said: ["client host: the token is read the legacy way (the app is entered as another account)"],
        });
    });
});
