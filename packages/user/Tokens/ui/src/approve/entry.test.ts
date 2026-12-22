// THE WALLET'S QUESTION SHEET IS SHOWN BY HOME, AND IS NOT A PLACE IN THE WALLET (gofractally/psibase#2892): what the
// sheet's entry DOES, played.
//
// approve/main.ts is loaded here as a browser loads it, with everything it imports, into a window that is played: as
// the top of a tab at the Wallet's own address, and in a frame of Home's page. The played window keeps every call
// made on it, on its document, on its history and on its place, in order, so "nothing" below means nothing: the list
// is whole. At the top of a tab the sheet starts nothing and sends the tab to the Wallet's FRONT PAGE in Home, with
// nothing of the request in the address, and that is all it does; in a frame it starts. (Every app's sheet ends this
// one way: its own address handed on, Home would open it in the app's own frame for a request nobody is asking.)
//
// `@psibase/common-lib` is NOT played: it is the library's own source, loaded afresh into each window, so the
// address the tab is sent to is the one the build makes. The ways a page asks anything of anyone (`fetch`, a socket,
// a worker, a channel) are each kept, and none answers. What the sheet does once it has started (what it asks of the
// plugin and draws of an answer) is main.test.ts's to hold.
import { afterEach, describe, expect, it, vi } from "vitest";

const THE_LIBRARY = () => import("../../../../CommonApi/common/packages/common-lib/src/index");

type Played = { window: Record<string, unknown>; did: string[] };

/** A window at `address`: the top of its tab, or (`framedBy`) a frame of a page at that address. */
const play = (address: string, framedBy?: string): Played => {
    const at = new URL(address);
    const did: string[] = [];
    const told =
        (what: string) =>
        (...said: unknown[]) =>
            void did.push(`${what}(${said.map((one) => (typeof one === "string" ? one : typeof one)).join(", ")})`);
    // Of a place and of a history, what is not played is not there: a sheet that reaches for it fails here by name.
    const whole = <T extends object>(name: string, members: T): T =>
        new Proxy(members, {
            get: (target, key, receiver) => {
                if (typeof key === "symbol" || key in target) return Reflect.get(target, key, receiver);
                throw new Error(`the sheet reached for ${name}.${key}, which this test does not play`);
            },
        });
    const location = whole("location", {
        protocol: at.protocol,
        host: at.host,
        hostname: at.hostname,
        port: at.port,
        origin: at.origin,
        href: at.href,
        pathname: at.pathname,
        search: at.search,
        hash: at.hash,
        ancestorOrigins: undefined,
        replace: told("location.replace"),
        assign: told("location.assign"),
        reload: told("location.reload"),
    });
    const history = whole("history", { state: null, length: 1, replaceState: told("history.replaceState"), pushState: told("history.pushState") });
    // AN ELEMENT OF THE SHEET, for the case where it starts: whatever is asked of it is there and does nothing, and
    // what is set on it is kept. (What the sheet draws is main.test.ts's; here it only has to be able to start.)
    const element = (): unknown => {
        const kept: Record<string | symbol, unknown> = {};
        return new Proxy(function () {}, {
            get: (_target, key) => (key in kept ? kept[key] : key === "then" || typeof key === "symbol" ? undefined : (kept[key] = element())),
            set: (_target, key, value) => ((kept[key] = value), true),
            apply: () => undefined,
        });
    };
    const document: Record<string, unknown> = {
        get documentElement() {
            did.push("document.documentElement");
            return element();
        },
        visibilityState: "visible",
        getElementById: (id: string) => (did.push(`document.getElementById(${id})`), element()),
        querySelector: (what: string) => (did.push(`document.querySelector(${what})`), null),
        createElement: (tag: string) => (did.push(`document.createElement(${tag})`), element()),
        addEventListener: told("document.addEventListener"),
        removeEventListener: told("document.removeEventListener"),
    };
    const window: Record<string, unknown> = {
        location,
        history,
        document,
        addEventListener: told("window.addEventListener"),
        removeEventListener: told("window.removeEventListener"),
        postMessage: told("window.postMessage"),
        open: told("window.open"),
        // (The library names its channel to its host by a random id.)
        crypto: globalThis.crypto,
    };
    const outer = framedBy ? { location: { host: new URL(framedBy).host }, postMessage: told("parent.postMessage") } : window;
    window.self = window;
    window.window = window;
    window.top = outer;
    window.parent = outer;
    document.defaultView = window;
    return { window, did };
};

/** approve/main.ts, loaded afresh into that window: what it did there, in order. */
const load = async (played: Played) => {
    vi.resetModules();
    vi.doMock("@psibase/common-lib", THE_LIBRARY);
    vi.stubGlobal("window", played.window);
    vi.stubGlobal("document", played.window.document);
    vi.stubGlobal("location", played.window.location);
    vi.stubGlobal("history", played.window.history);
    // (No clock runs: what the sheet's files leave waiting on one never comes due in a later case's window.)
    vi.useFakeTimers();
    for (const way of ["fetch", "WebSocket", "XMLHttpRequest", "Worker", "SharedWorker", "BroadcastChannel", "EventSource"])
        vi.stubGlobal(way, function (...said: unknown[]) {
            played.did.push(`${way}(${said.map(String).join(", ")})`);
            return new Promise(() => {});
        });
    await import("./main");
    return played.did;
};

afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

const LOAD_MS = 60_000;

// WHAT THE LIBRARY DOES AS IT LOADS, wherever the page is: it holds the document's root to the person's light or dark
// (common-lib preferences.ts, `hold`: a mark and a class on `<html>`). It asks nobody, and draws nothing of a sheet.
const THE_LOOK = "document.documentElement";

describe("the Wallet's question sheet (approve.html), opened", { timeout: LOAD_MS }, () => {
    it("at the top of a tab: the tab goes to the Wallet's front page in Home, with nothing of the request, and nothing more is done", async () => {
        const played = play("https://tokens.psibase.example:8080/approve.html?request=7&user=alice#asked");
        expect(await load(played)).toEqual([THE_LOOK, "location.replace(https://home.psibase.example:8080/@tokens/)"]);
        // (Said again by kind, for whoever reads a failure: no element of the sheet looked up, nothing listened for,
        // no plugin made, the tab's history not written, nobody asked.)
        expect(played.did.filter((what) => /getElementById|addEventListener|history\.|postMessage|fetch|Socket|Worker|Channel|XMLHttp|EventSource|open\(/.test(what))).toEqual([]);
    });

    it("in a frame of Home's page: the tab goes nowhere, and the sheet starts", async () => {
        const played = play("https://tokens.psibase.example:8080/approve.html?request=7&user=alice", "https://home.psibase.example:8080/@chat/");
        const did = await load(played);
        expect(did.filter((what) => what.startsWith("location."))).toEqual([]);
        // The library, as it loads in a frame: it listens for Home, and asks Home (at Home's own origin and nowhere
        // else) for its word. Then the sheet's own first line: it marks its document as a sheet in a frame.
        expect(did.slice(0, 4)).toEqual([THE_LOOK, "window.addEventListener(message, function)", "parent.postMessage(object, https://home.psibase.example:8080)", "document.documentElement"]);
        // ... and it went on to the end of `start`: its buttons are found, and it listens for the person's hand and
        // for being shown again.
        expect(did).toContain("document.getElementById(decline)");
        expect(did).toContain("document.addEventListener(pointermove, function, boolean)");
        expect(did).toContain("window.addEventListener(pageshow, function)");
    });

    it("at the top of a tab on a host with no network above it (a developer's own server): there is no Home to go to, and it starts nothing", async () => {
        const played = play("http://localhost:5173/approve.html?request=7&user=alice");
        expect(await load(played)).toEqual([THE_LOOK]);
    });
});
