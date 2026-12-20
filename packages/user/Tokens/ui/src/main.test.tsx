// THE WALLET IS USED IN HOME, NEVER AT ITS OWN ADDRESS (gofractally/psibase#2892): what the page's entry DOES, played.
//
// main.tsx is loaded here as a browser loads it, with everything it imports, into a window that is played: as the
// top of a tab at the Wallet's own address, and in Home's frame. The played window keeps every call made on it, on
// its document, on its history and on its place, in order, so "nothing" below means nothing: the lists are whole.
// At its own address the page sends the tab to Home at the same place and that is all it does; in Home's frame it
// starts.
//
// Three things are played beside the window:
//   - `react-dom/client`, what the page draws with: what it is handed is kept and nothing is drawn;
//   - the ways a page asks anything of anyone (`fetch`, a socket, a worker, a channel): each is kept, none answers;
//   - `@psibase/common-lib` is NOT played: it is the library's own source, loaded afresh into each window, so the
//     `onlyInHome` that decides here is the one in the build, and what the library does as it loads is done to the
//     played window too (at the top of a tab: nothing; in a frame: it asks Home for its word).
import fs from "node:fs";
import path from "node:path";

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const drawn: { into: unknown; tree: unknown }[] = [];
vi.mock("react-dom/client", () => ({
    createRoot: (into: unknown) => ({
        render: (tree: unknown) => void drawn.push({ into, tree }),
    }),
}));
// (The page's tests cannot find the library by its name, and each of the others plays its own. It is said at every
// load, in `load` below, and not once here: said once, the library would be loaded once and kept, and every later
// window would be answered by a library that was loaded into the first.)
const THE_LIBRARY = () => import("../../../CommonApi/common/packages/common-lib/src/index");

/** The page's own document, as it is served: what its `<meta>` lines say is read from it. */
const INDEX = fs.readFileSync(path.resolve(__dirname, "../index.html"), "utf8");
const metaOf = (selector: string) => {
    const name = /^meta\[name="([a-z-]+)"\]$/.exec(selector)?.[1];
    const content = name && new RegExp(`<meta name="${name}" content="([^"]*)"`).exec(INDEX)?.[1];
    return content ? { getAttribute: (what: string) => (what === "content" ? content : null) } : null;
};

type Played = {
    window: Record<string, unknown>;
    /** Every call made on the window, its document, its history or its place, and everything asked, in order. */
    did: string[];
    /** The element the page draws into. */
    root: object;
};

/** A window at `address`: the top of its tab, or (`framedBy`) a frame of a page at that address. */
const play = (address: string, framedBy?: string): Played => {
    const at = new URL(address);
    const did: string[] = [];
    const told =
        (what: string) =>
        (...said: unknown[]) =>
            void did.push(`${what}(${said.map((one) => (typeof one === "string" ? one : typeof one)).join(", ")})`);
    // Of a place and of a history, what is not played is not there: a page that reaches for it fails here by name.
    const whole = <T extends object>(name: string, members: T): T =>
        new Proxy(members, {
            get: (target, key, receiver) => {
                if (typeof key === "symbol" || key in target) return Reflect.get(target, key, receiver);
                throw new Error(`the page reached for ${name}.${key}, which this test does not play`);
            },
        });
    const root = { id: "root" };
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
        // (A browser that does not list what frames a page. The library then waits for Home's own word before it
        // does anything as "in Home", and no word comes here: what the library does once it has it, to the page's
        // look and height, is its own tests' to hold.)
        ancestorOrigins: undefined,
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
    const element = (tag: string) => ({ tag, appendChild: told(`<${tag}>.appendChild`) });
    const document: Record<string, unknown> = {
        head: { appendChild: (child: { tag?: string }) => void did.push(`head.appendChild(<${child.tag}>)`) },
        body: { appendChild: (child: { tag?: string }) => void did.push(`body.appendChild(<${child.tag}>)`) },
        getElementById: (id: string) => (did.push(`document.getElementById(${id})`), id === "root" ? root : null),
        querySelector: (what: string) => (did.push(`document.querySelector(${what})`), metaOf(what)),
        createElement: (tag: string) => (did.push(`document.createElement(${tag})`), element(tag)),
        createTextNode: (text: string) => (did.push(`document.createTextNode(${text.length} characters)`), { text }),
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
    };
    const outer = framedBy ? { location: { host: new URL(framedBy).host }, postMessage: told("parent.postMessage") } : window;
    window.self = window;
    window.window = window;
    window.top = outer;
    window.parent = outer;
    document.defaultView = window;
    return { window, did, root };
};

// WHAT TWO LIBRARIES DO THE FIRST TIME THEY ARE LOADED, and so in whichever case below runs first and in no other
// (a test cannot load them twice): the toasts' library puts its stylesheet in the document's head, and another asks
// the window whether it takes passive listeners. A stylesheet with nothing to style shows nothing; neither is asked
// of anyone. They are left out of the lists so that the lists do not depend on the order of the cases.
const ONCE_BY_A_LIBRARY = [
    /^document\.createElement\(style\)$/,
    /^head\.appendChild\(<style>\)$/,
    /^document\.createTextNode\(\d+ characters\)$/,
    /^<style>\.appendChild\(object\)$/,
    /^window\.(add|remove)EventListener\(test, object, object\)$/,
];

// WHAT THE PAGE'S FILES DO AS THEY ARE LOADED, wherever the page is: the shared supervisor module asks the page's
// own document whether this page uses only the host (index.html says it does, and so no supervisor is asked for),
// and the shared account menu listens for the tab being shown again. Nothing is drawn, asked or framed by either.
const AS_ITS_FILES_LOAD = ['document.querySelector(meta[name="psibase-plugins"])', "window.addEventListener(pageshow, function)"];

/** main.tsx, loaded afresh into that window: what it did there, in order. */
const load = async (played: Played) => {
    drawn.length = 0;
    vi.resetModules();
    vi.doMock("@psibase/common-lib", THE_LIBRARY);
    vi.stubGlobal("window", played.window);
    vi.stubGlobal("document", played.window.document);
    vi.stubGlobal("location", played.window.location);
    vi.stubGlobal("history", played.window.history);
    // (No clock runs: what the page's files leave waiting on one, the library's wait for Home's word among them,
    // never comes due in a later case's window.)
    vi.useFakeTimers();
    for (const way of ["fetch", "WebSocket", "XMLHttpRequest", "Worker", "SharedWorker", "BroadcastChannel", "EventSource"])
        vi.stubGlobal(way, function (...said: unknown[]) {
            played.did.push(`${way}(${said.map(String).join(", ")})`);
            return new Promise(() => {});
        });
    await import("./main");
    return played.did.filter((what) => !ONCE_BY_A_LIBRARY.some((one) => one.test(what)));
};

afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

// THE PAGE'S FILES ARE MANY, and the first load of them all is slow where the machine is busy (seconds). It is done
// once here, where nothing is asserted and it may take its time, so that no case below is ever cut short while its
// load is still going on (a load cut short goes on into the next case's window).
const LOAD_MS = 120_000;
beforeAll(async () => {
    await load(play("http://localhost:5173/"));
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
}, LOAD_MS);

describe("the Wallet's page, opened", { timeout: LOAD_MS }, () => {
    it("at its own address, as the top of a tab: hands the tab to Home at the same place, and does nothing more", async () => {
        const played = play("https://tokens.psibase.example:8080/token/3/addresses?kind=2&memo=two+words#here");
        expect(await load(played)).toEqual([
            ...AS_ITS_FILES_LOAD,
            "location.replace(https://home.psibase.example:8080/@tokens/token/3/addresses?kind=2&memo=two+words#here)",
        ]);
        // (Said again by kind, for whoever reads a failure: nothing drawn, no element of the page looked up, no
        // frame, the tab's history not written, nobody asked.)
        expect(drawn).toEqual([]);
        expect(played.did.filter((what) => /getElementById|iframe|history\.|postMessage|fetch|Socket|Worker|Channel|XMLHttp|EventSource|open\(/.test(what))).toEqual([]);
    });

    it("at its own address with nothing after it: Home, with the Wallet at its first page", async () => {
        const played = play("https://tokens.psibase.example:8080/");
        expect(await load(played)).toEqual([...AS_ITS_FILES_LOAD, "location.replace(https://home.psibase.example:8080/@tokens/)"]);
        expect(drawn).toEqual([]);
    });

    it("in Home's frame: starts, at the place it was opened at", async () => {
        const played = play("https://tokens.psibase.example:8080/token/3/addresses?kind=2#here", "https://home.psibase.example:8080/@tokens/token/3/addresses?kind=2#here");
        expect(await load(played)).toEqual([
            // The library, as it loads in a frame: it listens for Home, and asks Home (at Home's own origin and
            // nowhere else) for its word.
            "window.addEventListener(message, function)",
            "parent.postMessage(object, https://home.psibase.example:8080)",
            ...AS_ITS_FILES_LOAD,
            // The router is made (it reads the place, marks the tab's history and listens to it) ...
            "history.replaceState(object, )",
            "window.addEventListener(popstate, function)",
            "window.addEventListener(pagehide, function)",
            // ... and the page is drawn into its element.
            "document.getElementById(root)",
        ]);
        expect(drawn).toHaveLength(1);
        expect(drawn[0].into).toBe(played.root);
        expect(drawn[0].tree).toBeTruthy();
    });

    it("on a host with no network above it (a developer's own server): there is no Home for it, and it starts", async () => {
        const played = play("http://localhost:5173/token/3");
        const did = await load(played);
        expect(did.filter((what) => what.startsWith("location."))).toEqual([]);
        expect(did).toContain("document.getElementById(root)");
        expect(drawn).toHaveLength(1);
    });
});
