// THE DOORS OF THE SUPERVISOR'S FRAME (main.ts): which of a page's messages reach an entry of the supervisor, and what
// the frame tells the page for a message that reaches none. The real main.ts is loaded, once. The supervisor behind
// it is a stand-in that notes every entry called on it and answers nothing; the page is a stand-in that notes what
// the frame tells it.
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { buildFunctionCallRequest, buildGetJsonRequest } from "@psibase/common-lib/messaging";
import { buildPreLoadPluginsRequest } from "@psibase/common-lib/messaging/preload-plugins-request";

import { serialize } from "./serialize";

const NETWORK = "net.example:8443";
const PAGE = `https://shop.${NETWORK}`;

/** Every entry of the supervisor that was called, in order: its name, then what it was given. */
const calls = vi.hoisted(() => [] as unknown[][]);
vi.mock("./supervisor", () => ({
    // (Any name is an entry here: the test does not say which ones the supervisor has.)
    Supervisor: function () {
        return new Proxy({}, { get: (_target, name) => (typeof name === "string" && name !== "then" ? async (...given: unknown[]) => void calls.push([name, ...given]) : undefined) });
    },
}));
vi.mock("./main-page", () => ({ MainPage: () => null }));
vi.mock("react-dom/client", () => ({ createRoot: () => ({ render: () => undefined }) }));
vi.mock("./utils", () => ({
    networkNamePromise: Promise.resolve("net"),
    chainIdPromise: Promise.resolve("chain-id"),
    networkName: "net",
    chainId: "chain-id",
    isEmbedded: false,
    setQueryToken: () => undefined,
    serviceFromOrigin: (origin: string) => new URL(origin).hostname.split(".")[0],
    assert: (condition: unknown, message: string) => {
        if (!condition) throw new Error(message);
    },
    wasmFromUrl: async () => new Uint8Array(),
}));
vi.mock("./client-key", () => ({ loadClientKey: async () => undefined }));
vi.mock("./device-storage", () => ({ createDeviceStorage: () => ({}) }));
vi.mock("./vault-client", () => ({ vaultRequest: async () => ({ ok: false, code: "unavailable" }) }));
vi.mock("./own-events", () => ({ registerOwnEvents: () => undefined }));

/** THE APP'S PAGE: this frame's parent and the top window. What the frame told it, in order. */
const told: unknown[] = [];
let onTold: (() => void) | undefined;
const page = {
    postMessage: (message: unknown) => {
        told.push(message);
        onTold?.();
    },
} as unknown as Window;
/** The page says `data` to the frame. */
const say = (data: unknown) => window.dispatchEvent(new MessageEvent("message", { data, origin: PAGE, source: page }));
/** Every call the frame took in so far has run to its end: it runs them one after another (window-messaging.ts, serialize.ts). */
const settled = () => serialize(async () => undefined);

beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/`);
    // (This document's origin, as a browser has it; its parent and top: the app's page, and nothing above it.)
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    Object.defineProperty(window, "parent", { configurable: true, value: page });
    Object.defineProperty(window, "top", { configurable: true, value: page });
    document.body.innerHTML = '<div id="app"></div>';
    // The frame tells the page once how its start went, when its doors are open: waited for, whatever it says.
    const started = new Promise<void>((resolve) => (onTold = resolve));
    await import("./main");
    await started;
});
beforeEach(() => {
    calls.length = 0;
    told.length = 0;
});

describe("the doors of the supervisor's frame for the page that embeds it (main.ts)", () => {
    it("A PAGE'S CALL, PRELOAD AND GETJSON EACH REACH THEIR OWN ENTRY, ONCE, WITH THE PAGE'S ORIGIN", async () => {
        const call = { ...buildFunctionCallRequest({ service: "shop", intf: "api", method: "list", params: [1] }), atLeast: 7 };
        const preload = buildPreLoadPluginsRequest([{ service: "shop", plugin: "plugin" }]);
        const json = buildGetJsonRequest({ service: "shop", plugin: "plugin" });
        for (const message of [call, preload, json]) say(message);
        await settled();
        // FAULT (`shouldHandleMessage` answers no to the page): red here, nothing reached.
        // FAULT (an entry given this frame's own origin in the page's place): red here at that entry.
        expect(calls).toEqual([
            ["entry", PAGE, call.id, call.args, 7],
            ["preloadPlugins", PAGE, preload.id, preload.payload.plugins],
            ["getJson", PAGE, json.id, json.payload.plugin],
        ]);
    });

    it("THE OLD FETCH-AHEAD MESSAGE REACHES NO ENTRY AND IS ANSWERED NOTHING", async () => {
        // (As a page built with the library of before sends it. Beside it a request the frame does take, by the
        // same door: what follows is not said of a door that was shut.)
        const json = buildGetJsonRequest({ service: "shop", plugin: "plugin" });
        say({ type: "WARM_REQUEST", id: "w1", payload: { apps: ["shop"] } });
        say(json);
        await settled();
        // FAULT (a handler for that message back in main.ts, to any entry): red here, that entry before the other.
        expect(calls).toEqual([["getJson", PAGE, json.id, json.payload.plugin]]);
        // FAULT (a handler kept in main.ts only to tell the page no): red here, its answer.
        expect(told).toEqual([]);
    });

    // (Each request the feed of installed apps answered, as a page built with the library of before sends it.)
    it.each([["subscribe"], ["list"], ["access"], ["granted"], ["install", "shop"], ["remove", "shop"], ["retry", "shop"], ["revoke", "shop"]])(
        "THE OLD INSTALLED-APPS MESSAGE `%s` REACHES NO ENTRY AND IS ANSWERED NOTHING",
        async (action, app?: string) => {
            // (Beside it a request the frame does take, by the same door.)
            const json = buildGetJsonRequest({ service: "shop", plugin: "plugin" });
            say({ type: "LIVE_APPS_REQUEST", id: `l-${action}`, action, ...(app ? { app } : {}) });
            say(json);
            await settled();
            // FAULT (a handler for that message back in main.ts, to any entry): red here, that entry before the other.
            expect(calls).toEqual([["getJson", PAGE, json.id, json.payload.plugin]]);
            // FAULT (a handler kept in main.ts only to tell the page no): red here, its answer.
            expect(told).toEqual([]);
        },
    );
});
