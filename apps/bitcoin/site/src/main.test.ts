// THE BITCOIN APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS
// (gofractally/psibase#2892): what the page's entry DOES, played.
//
// main.tsx is loaded here as a browser loads it, into a window that is
// played: as the top of a tab at the app's own address, in Home's frame,
// and on a developer's own server. The played window keeps every call made
// on it, on its document, on its history and on its place, in order, so
// "nothing" below means nothing: the lists are whole.
//
// Two things are played beside the window:
//   - `./start`, the page itself (the router, the layout, the plugin, the
//     vault): that it was started is kept, and that is all. The entry has
//     no other way to start the page, so "not started" is "nothing drawn,
//     no plugin asked, no frame made";
//   - the ways a page asks anything of anyone (`fetch`, a socket, a worker,
//     a channel): each is kept, none answers.
// `@psibase/common-lib` is NOT played: it is the library's own source, so
// the `onlyInHome` that decides here is the one in the build, and what the
// library does as it loads is done to the played window too.
import { afterEach, describe, expect, it, vi } from "vitest";

const started: string[] = [];
vi.mock("./start", () => ({ start: () => void started.push("the page") }));
// (The page's tests have no aliases: the library is named by where it is.)
vi.mock("@psibase/common-lib", () => import("../../../../packages/user/CommonApi/common/packages/common-lib/src/index"));

type Played = {
    window: Record<string, unknown>;
    /** Every call made on the window, its document, its history or its place, and everything asked, in order. */
    did: string[];
};

/** A window at `address`: the top of its tab, or (`framedBy`) a frame of a page at that address. */
const play = (address: string, framedBy?: string): Played => {
    const at = new URL(address);
    const did: string[] = [];
    const told =
        (what: string) =>
        (...said: unknown[]) =>
            void did.push(`${what}(${said.map((one) => (typeof one === "string" ? one : typeof one)).join(", ")})`);
    // Of a place, a history and a document, what is not played is not
    // there: an entry that reaches for it fails here by name.
    const whole = <T extends object>(name: string, members: T): T =>
        new Proxy(members, {
            get: (target, key, receiver) => {
                if (typeof key === "symbol" || key in target) return Reflect.get(target, key, receiver);
                throw new Error(`the entry reached for ${name}.${key}, which this test does not play`);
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
        replace: told("location.replace"),
        assign: told("location.assign"),
        reload: told("location.reload"),
    });
    const history = whole("history", {
        state: null,
        length: 1,
        replaceState: told("history.replaceState"),
        pushState: told("history.pushState"),
    });
    const document = whole("document", {
        getElementById: told("document.getElementById"),
        querySelector: told("document.querySelector"),
        createElement: told("document.createElement"),
        addEventListener: told("document.addEventListener"),
        removeEventListener: told("document.removeEventListener"),
    });
    const window: Record<string, unknown> = {
        location,
        history,
        document,
        addEventListener: told("window.addEventListener"),
        removeEventListener: told("window.removeEventListener"),
        postMessage: told("window.postMessage"),
        open: told("window.open"),
    };
    const outer = framedBy ? { location: { host: new URL(framedBy).host }, postMessage: told("parent.postMessage") } : window;
    window.self = window;
    window.window = window;
    window.top = outer;
    window.parent = outer;
    return { window, did };
};

/** main.tsx, loaded afresh into that window: what it did there, in order, once everything it loads has loaded. */
const load = async (played: Played) => {
    started.length = 0;
    vi.resetModules();
    vi.stubGlobal("window", played.window);
    vi.stubGlobal("document", played.window.document);
    vi.stubGlobal("location", played.window.location);
    vi.stubGlobal("history", played.window.history);
    for (const way of ["fetch", "WebSocket", "XMLHttpRequest", "Worker", "SharedWorker", "BroadcastChannel", "EventSource"])
        vi.stubGlobal(way, function (...said: unknown[]) {
            played.did.push(`${way}(${said.map(String).join(", ")})`);
            return new Promise(() => {});
        });
    await import("./main");
    // (The page is loaded only when asked for, and started when it has
    // loaded: both have happened before anything is compared.)
    await vi.dynamicImportSettled();
    await new Promise((later) => setTimeout(later, 0));
    return played.did;
};

afterEach(() => vi.unstubAllGlobals());

describe("the Bitcoin app's page, opened", () => {
    it("at its own address, as the top of a tab: hands the tab to Home at the same place, and does nothing more", async () => {
        const played = play("https://btc.psibase.example:8080/tx/00aa?from=bridge&note=two+words#here");
        expect(await load(played)).toEqual(["location.replace(https://home.psibase.example:8080/@btc/tx/00aa?from=bridge&note=two+words#here)"]);
        expect(started).toEqual([]);
    });

    it("at its own address with nothing after it: Home, with the app at its first screen", async () => {
        const played = play("https://btc.psibase.example:8080/");
        expect(await load(played)).toEqual(["location.replace(https://home.psibase.example:8080/@btc/)"]);
        expect(started).toEqual([]);
    });

    it("in Home's frame: the page starts, and the entry itself touches nothing", async () => {
        const played = play("https://btc.psibase.example:8080/bridge/out?amount=5#here", "https://home.psibase.example:8080/@btc/bridge/out?amount=5#here");
        expect(await load(played)).toEqual([]);
        expect(started).toEqual(["the page"]);
    });

    it("on a host with no network above it (a developer's own server): there is no Home for it, and the page starts", async () => {
        const played = play("http://localhost:5173/relay");
        expect(await load(played)).toEqual([]);
        expect(started).toEqual(["the page"]);
    });
});
