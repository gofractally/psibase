// THE SWITCHING PAGE AND THE SESSION IT POSTS (sign-in/switch.ts): the account's session is posted to the app's host
// for as long as its token has left, and a session with no life left, or none that can be read, is no session: the
// round is the sign-in page's (in a window of its own: the page's that opened it). The page is loaded as a browser
// loads it, at its address and over its own markup (switch.html), as the app's own switch arrives where the visitor
// set "Don't ask again": the frame under the app's page noted that the app asked. The device's record with the
// plugins, the vault's frame, the node and the page that opened the window are stand-ins that record. The clock is
// set, never waited for: the page stays at what it did first.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const NETWORK = "net.example:8443";
const SUPERVISOR = `https://supervisor.${NETWORK}`;
const APP_ORIGIN = `https://shop.${NETWORK}`;
const NOW = Date.parse("2026-12-02T12:00:00Z");
const SECONDS = NOW / 1000;
const part = (text: string) => Buffer.from(text).toString("base64url");
const jwt = (claims: unknown) => `${part('{"typ":"JWT"}')}.${part(JSON.stringify(claims))}.c2ln`;

/** The page's own markup, without its scripts. */
const BODY = readFileSync(resolve(import.meta.dirname, "../../switch.html"), "utf8")
    .replace(/^[\s\S]*<body[^>]*>/, "")
    .replace(/<\/body>[\s\S]*$/, "")
    .replace(/<script[\s\S]*?<\/script>/g, "");

/** THE DEVICE'S RECORD AND THE PLUGINS: shop is entered as alice; bob is held here and shop was entered as bob before. */
/** (AND THE SAME IS RECORDED OF `x-events`, one of the node's own services, as a browser has it that entered one before that was refused.) */
/** (AND OF THE DOCK, `home`.) */
const ENTERED = vi.hoisted(() => ["shop", "x-events", "home"]);
/**
 * (WHO IS IN is asked of THE REAL RULE, device.ts `inHere`: held, and not signed out by the dock, by this browser's
 * record as the test keeps it (`keep`) and by the note of a sign-out (`notes`). The record says the keys of both are
 * HELD throughout.)
 */
const device = vi.hoisted(() => ({ token: undefined as string | undefined, logins: [] as [string, string][] }));
vi.mock("./device", async (original) => ({
    accountFor: (app: string) => (ENTERED.includes(app) ? "alice" : undefined),
    heldAccounts: () => ["alice", "bob"],
    inHere: (await original<typeof import("./device")>()).inHere,
    connectedAccounts: async (app: string) => (ENTERED.includes(app) ? ["alice", "bob"] : []),
    loginFor: async (app: string, account: string) => void device.logins.push([app, account]),
    rememberChoice: () => undefined,
    tokenFor: async () => device.token,
}));
/** THE VAULT'S FRAME: it sees the vault's own storage (a browser that does not keep a framed origin's storage apart). */
vi.mock("./passkey", () => ({ vaultSharesStorage: async () => true, vaultEnterAs: async () => undefined }));

/** What the page did that its round ends with here: posted the session to the app's host, left for another page, or told the page that opened it. */
type End = { kind: "posted"; fields: Record<string, string> } | { kind: "left"; to: string } | { kind: "told"; message: unknown; to: string };
let ended: (end: End) => void = () => undefined;
/**
 * THE NODE: every request it was sent. An app's host answers under its own name (it is the host that serves the app),
 * but where a test has the node answer for an address from another (`lands`: the address asked, to where its answer
 * came from after the node's redirects).
 */
const node = { seen: [] as string[], lands: {} as Record<string, string> };
const closed: number[] = [];

/** A PAGE THAT OPENED THE WINDOW: it says who it is when greeted (its origin is the browser's word, the event's), and records what it is told. */
const anOpener = () => {
    const opener = {
        closed: false,
        frames: { length: 0 },
        postMessage: (message: { type?: string; n?: string }, to: string) => {
            if (message.type !== "psibase/switch-hello") return ended({ kind: "told", message, to });
            queueMicrotask(() => window.dispatchEvent(new MessageEvent("message", { data: { type: "psibase/switch-opener", v: 1, n: message.n }, origin: APP_ORIGIN, source: opener as unknown as Window })));
        },
    };
    return opener;
};

/**
 * Loads the page at the address of a switch of shop (or `app`) to bob with the one-use value `n` (`more`: the rest of
 * the address); answers how its round ended. `named` false: the address names NO app and no path, and `app` is the
 * one the frame's note and "Don't ask again" are set for.
 */
const load = async (n: string, more = "", app = "shop", named = true) => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${SUPERVISOR}/switch.html?${named ? `app=${app}&` : ""}account=bob${named ? "&path=%2Finbox" : ""}&n=${n}${more}`);
    document.body.innerHTML = BODY;
    Object.defineProperty(window, "opener", { configurable: true, value: more.includes("popup=1") ? anOpener() : null });
    vi.resetModules();
    // "Don't ask again" is set for the app, and the supervisor's frame under the app's page noted that the app asked for this very switch.
    (await import("./fast-switch")).setFast(app, true);
    expect((await import("../asked-list")).noteAsked(app, "bob", n)).toBe(true);
    const end = new Promise<End>((resolve) => (ended = resolve));
    await import("./switch");
    return end;
};

beforeAll(() => {
    Object.defineProperty(window, "origin", { configurable: true, value: SUPERVISOR });
    Object.defineProperty(window, "close", { configurable: true, value: () => void closed.push(1) });
    vi.spyOn(window.location, "replace").mockImplementation((to: string | URL) => ended({ kind: "left", to: String(to) }));
    vi.stubGlobal("fetch", async (url: string, init: RequestInit = {}) => {
        node.seen.push(url);
        // (A post to any host's entering page ends the round here; WHICH host it went to is in what the node saw, `posts`.)
        if (url.endsWith("/common/enter")) ended({ kind: "posted", fields: Object.fromEntries(new URLSearchParams(init.body as string)) });
        return { ok: true, url: node.lands[url] ?? url };
    });
});
afterAll(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
});
/** THIS BROWSER'S RECORD, where the sign-in pages keep it: alice and bob, each with its key (`more`: what else it says of bob). */
const keep = (more: object = {}) =>
    window.localStorage.setItem(
        "psibase.accounts.v1",
        JSON.stringify({ accounts: [{ name: "alice", ownerSeq: "0", activeSeq: "0", held: true }, { name: "bob", ownerSeq: "0", activeSeq: "0", held: true, ...more }], current: "alice", apps: { shop: "alice" } }),
    );
const kept = () => JSON.parse(window.localStorage.getItem("psibase.accounts.v1") ?? "{}") as { accounts: object[] };
/** THE NOTES OF THIS HOST (../left-list.ts), as a script of the supervisor's origin reads and writes them: the frame under the dock's page notes a sign-out there. */
const notes = async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${SUPERVISOR}/`);
    vi.resetModules();
    return import("../left-list");
};

beforeEach(async () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    window.localStorage.clear();
    window.sessionStorage.clear();
    (await notes()).takeSignedOut();
    keep();
    node.seen.length = 0;
    node.lands = {};
    device.logins.length = 0;
    closed.length = 0;
});
afterEach(() => vi.useRealTimers());

/** Sessions that are NO SESSION: [the token's exp in seconds from NOW (nothing: it says none), the clock in milliseconds from NOW]. */
const OUT: Record<string, [number | undefined, number]> = {
    "runs-out-now": [0, 0],
    "ran-out-a-second-ago": [-1, 0],
    "ran-out-a-year-ago": [-365 * 24 * 3600, 0],
    "less-than-a-second-left": [1, 400],
    "says-no-exp": [undefined, 0],
};
/** The switch for each of them, in turn; answers how each round ended. */
const switchOut = async (round: string, more = "") => {
    const ends: Record<string, End> = {};
    for (const [id, [exp, clock]] of Object.entries(OUT)) {
        vi.setSystemTime(NOW + clock);
        device.token = jwt({ sub: "bob", ...(exp === undefined ? {} : { exp: SECONDS + exp }) });
        ends[id] = await load(`${round}-${id}`, more);
    }
    return ends;
};
const posts = () => node.seen.filter((url) => url.endsWith("/common/enter"));

describe("THE SWITCH IN THE SAME WINDOW: the account's session goes to the app's host for as long as its token has left", () => {
    it("a session with life left is posted to the app's host, as the node's switch, for exactly the seconds left: an hour, one second", async () => {
        for (const [n, life] of [
            ["hour-in-window", 3600],
            ["second-in-window", 1],
        ] as const) {
            device.token = jwt({ sub: "bob", exp: SECONDS + life });
            expect(await load(n), n).toEqual({ kind: "posted", fields: { token: device.token, path: "/common/rootdomain", maxAge: String(life), mode: "switch" } });
        }
        // (The account was logged in to the app through the plugins first, each time.)
        expect(device.logins).toEqual([["shop", "bob"], ["shop", "bob"]]);
    });
    it("a session with NO LIFE LEFT, or none that can be read, is no session: nothing is posted to the app's host, and the round is the sign-in page's", async () => {
        const ends = await switchOut("same");
        for (const id of Object.keys(OUT)) expect(ends[id], id).toEqual({ kind: "left", to: "/sign-in.html?step=account&switch=bob&app=shop&path=%2Finbox" });
        expect(posts()).toEqual([]);
    });
});

describe("THE ACCOUNT ASKED FOR IS ONE THE DOCK SIGNED OUT (device.ts `inHere`; gofractally/psibase#3409)", () => {
    it("nothing is switched, though the record still says its key is held, its session has an hour left and \"Don't ask again\" is set: no log-in is made, nothing is posted to any host, and the round is the sign-in page's, which is NOT told that the visitor said yes", async () => {
        device.token = jwt({ sub: "bob", exp: SECONDS + 3600 });
        keep({ signedOut: true });
        const end = await load("signed-out-of-the-dock");
        const sent = (await import("./switch-sent")).takeSent("shop", "bob");
        // FAULT (the switching page asks whether the key is held, as before): red here: bob is logged in to shop and the session posted to its host.
        // FAULT (the switching page sends the visit on as one the visitor said yes to): red here: `sent` says confirmed, and the sign-in page would enter the app as bob.
        expect({ end, logins: device.logins, posts: posts(), sent }).toEqual({ end: { kind: "left", to: "/sign-in.html?step=account&switch=bob&app=shop&path=%2Finbox" }, logins: [], posts: [], sent: { confirmed: false } });
    });

    // THE DOCK SIGNED IT OUT IN A FRAME THAT KEEPS ITS RECORD APART FROM THIS PAGE'S, AND NO SIGN-IN PAGE HAS STARTED
    // SINCE. This page takes no note up and enters an app by itself: its record does not know of the sign-out, and
    // the note of it (../left-list.ts) is the dock's only word here. Where the vault still held the account's key, the
    // log-in below would be made and the app entered as the account that signed out.
    it("ITS RECORD HERE HAS NO MARK, AND THE NOTE OF ITS SIGN-OUT STANDS: nothing is switched either, the round is the sign-in page's, and the note and the record are left as they stood for that page to take up", async () => {
        device.token = jwt({ sub: "bob", exp: SECONDS + 3600 });
        (await notes()).noteSignedOut("bob");
        const record = kept();
        const end = await load("noted-and-not-marked");
        const sent = (await import("./switch-sent")).takeSent("shop", "bob");
        // FAULT (who is in is asked of the record alone, device.ts `inHere`): red here: bob is logged in to shop and the session posted to its host.
        // FAULT (the rule takes the note it reads): red here: the note names nobody, and the sign-in page would not mark bob.
        expect({ end, logins: device.logins, posts: posts(), sent, record: kept(), noted: (await notes()).takeSignedOut() }).toEqual({
            end: { kind: "left", to: "/sign-in.html?step=account&switch=bob&app=shop&path=%2Finbox" },
            logins: [],
            posts: [],
            sent: { confirmed: false },
            record,
            noted: ["bob"],
        });
    });

    it("THE NOTE OF ANOTHER ACCOUNT'S SIGN-OUT (alice's) stops no switch to bob, who is in: logged in to the app, and its session posted to the app's host", async () => {
        device.token = jwt({ sub: "bob", exp: SECONDS + 3600 });
        (await notes()).noteSignedOut("alice");
        const end = await load("anothers-note");
        // FAULT (a note of anybody's sign-out shuts the door for everybody): red here: the round is the sign-in page's and nothing is posted.
        expect({ end, logins: device.logins }).toEqual({ end: { kind: "posted", fields: { token: device.token, path: "/common/rootdomain", maxAge: "3600", mode: "switch" } }, logins: [["shop", "bob"]] });
    });
});

describe("THE ADDRESS NAMES ONE OF THE NODE'S OWN SERVICES FOR THE APP (node-own.ts; gofractally/psibase#3386)", () => {
    it("nothing is switched there, though the record says it is entered and \"Don't ask again\" is set for it: no log-in is made, nothing is posted to any host, and the sign-in page is given the name, which it says is no app", async () => {
        device.token = jwt({ sub: "bob", exp: SECONDS + 3600 });
        const end = await load("the-nodes-own", "", "x-events");
        // FAULT (the name the address gave taken for an app, destination.ts `readDestination`): red here: bob is logged in to `x-events` and the session posted to its host.
        // FAULT (the switching page leaves for the sign-in page without the name): red here: the address has no `app`, and the sign-in page says nothing.
        expect({ end, logins: device.logins, posts: posts() }).toEqual({ end: { kind: "left", to: "/sign-in.html?step=account&switch=bob&app=x-events" }, logins: [], posts: [] });
    });
});

describe("THE APP'S NAME ONLY REDIRECTS (destination.ts `servedAsAsked`): the node answers for its host from another app's, as for a renamed app's old name", () => {
    it("nothing is switched under either name, though bob is in, his session has an hour left and \"Don't ask again\" is set: no log-in is made, nothing is posted to any host, and the round is the sign-in page's, which follows the name", async () => {
        device.token = jwt({ sub: "bob", exp: SECONDS + 3600 });
        node.lands[`${APP_ORIGIN}/common/rootdomain`] = `https://newname.${NETWORK}/common/rootdomain`;
        const end = await load("a-name-that-only-redirects");
        // FAULT (the switching page takes the origin that answered, whatever name serves it): red here: bob is logged in to `shop` and the session posted to the other app's host.
        expect({ end, logins: device.logins, posts: posts() }).toEqual({ end: { kind: "left", to: "/sign-in.html?step=account&switch=bob&app=shop&path=%2Finbox" }, logins: [], posts: [] });
    });
});

describe("THE ADDRESS NAMES NO APP (destination.ts: it is the dock's address, exactly as `app=home&path=/`)", () => {
    it("NO APP: THE DOCK IS WHAT IS SWITCHED, by the dock's own rules: bob is logged in to the dock and his session posted to the dock's host", async () => {
        device.token = jwt({ sub: "bob", exp: SECONDS + 3600 });
        const end = await load("no-app-in-the-address", "", "home", false);
        // FAULT (an address with no app not taken for the dock's, destination.ts `readDestination`): red here: nobody is logged in, nothing is posted, and the round is the sign-in page's with no app named.
        expect({ end, logins: device.logins, posts: posts() }).toEqual({
            end: { kind: "posted", fields: { token: device.token, path: "/common/rootdomain", maxAge: "3600", mode: "switch" } },
            logins: [["home", "bob"]],
            posts: [`https://home.${NETWORK}/common/enter`],
        });
    });
});

describe("THE SWITCH IN A WINDOW OF ITS OWN (`popup=1`, opened by the app's page): the same session, the same rule", () => {
    it("a session with life left is posted to the app's host for exactly the seconds left", async () => {
        device.token = jwt({ sub: "bob", exp: SECONDS + 3600 });
        expect(await load("hour-own-window", "&popup=1")).toEqual({ kind: "posted", fields: { token: device.token, path: "/common/rootdomain", maxAge: "3600", mode: "switch" } });
        device.token = jwt({ sub: "bob", exp: SECONDS + 1 });
        expect(await load("second-own-window", "&popup=1")).toMatchObject({ kind: "posted", fields: { maxAge: "1" } });
    });
    it("a session with NO LIFE LEFT, or none that can be read, is no session: nothing is posted to the app's host, the page that opened the window is told to make the round itself, and the window closes", async () => {
        const ends = await switchOut("own", "&popup=1");
        for (const id of Object.keys(OUT))
            expect(ends[id], id).toEqual({ kind: "told", message: { type: "psibase/switch-outcome", v: 1, n: `own-${id}`, outcome: "fallback", account: "bob" }, to: APP_ORIGIN });
        expect(posts()).toEqual([]);
        expect(closed).toHaveLength(Object.keys(OUT).length);
    });
});
