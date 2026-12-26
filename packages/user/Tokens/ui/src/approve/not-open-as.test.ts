// THE APPROVAL PAGE WHERE THE WALLET IS NOT OPEN AS THE ACCOUNT THE REQUEST WAS MADE AS (gofractally/psibase#3337):
// the page itself (main.ts), run whole against a played host and a played plugin, as main.test.ts runs it.
//
// The page then shows ONE LINE and, at the top of its own window, ONE BUTTON, and nothing of a request. The account
// it would name comes from the ADDRESS (`&user=`), which anybody can write into a link. So it is named on the
// line, and offered on the button, ONLY IF THIS DEVICE KNOWS IT: it is the account this page's plugin runs as, or
// one of those connected to the wallet here. A name the device does not know is not repeated from a link: the line
// says who the wallet is open as and nothing else, and the button opens the ordinary chooser. Where the list of
// connected accounts cannot be had, no account is known by it.
//
// The rule and the words are ask.ts's (`knownHere`, `notOpenAsScreen`: ask.test.ts holds them). Held here: that the
// page draws what they say from what the host and the plugin answer, and presses what the button says.
//
// (There is no browser here: an element is its text, `hidden` and `onclick`. The page's two prepared queries are a
// build's output and are not read on this road: the page stops before it opens a live query. They are stood in
// for by name, so that this file runs in a tree that was not built.)
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const lib = vi.hoisted(() => ({
    /** Whether the page is in a frame (under the dock). */
    framed: false,
    /** The account this page's plugin runs as. */
    user: "alice",
    /** Who the page is for: the dock's account in a frame, else who the wallet's own host says it is entered as (null: nobody). */
    whoami: "alice" as string | null,
    /** What the plugin answers `session()`: the accounts connected to the wallet on this device, or that it cannot say. */
    session: (): Promise<unknown> => Promise.resolve({ accounts: ["alice"] }),
    /** Every question the page asked of the plugin's session, and every live query it opened. */
    asked: [] as string[],
    /** Every account the page asked the wallet to be opened as (undefined: the ordinary chooser). */
    switched: [] as (string | undefined)[],
}));

vi.mock("@psibase/common-lib", () => ({
    clientPlugin: () => {
        const state = { status: "ready", user: lib.user };
        return {
            state: () => state,
            onState: (handler: (s: typeof state) => void) => (handler(state), () => {}),
            onSession: () => () => {},
            session: () => (lib.asked.push("session"), lib.session()),
            call: () => Promise.reject(new Error("no call is expected")),
            callAs: () => Promise.reject(new Error("no call is expected")),
            on: () => () => {},
        };
    },
    account: {
        refresh: () => Promise.resolve(lib.whoami),
        switchTo: (to?: string) => (lib.switched.push(to), Promise.resolve()),
        callAs: () => Promise.reject(new Error("no call is expected")),
    },
    dock: { visible: () => true, onVisibility: () => () => {}, every: () => () => {} },
}));
vi.mock("../lib/host", () => ({ framed: () => lib.framed, leaveTo: () => {} }));
vi.mock("../lib/live", () => ({
    watchLive: (name: string) => (lib.asked.push(`live ${name}`), { read: () => ({ data: undefined, error: undefined, block: 0, followed: false }), retry: () => {}, stop: () => {} }),
    written: (said: unknown) => said,
}));
vi.mock("../generated/approveRequest.pql", () => ({ approveRequestQuery: {} }));
vi.mock("../generated/approveToken.pql", () => ({ approveTokenQuery: {} }));

/** What the page touches of an element. */
class Element {
    hidden = false;
    disabled = false;
    className = "";
    href = "";
    dataset: Record<string, string> = {};
    onclick: (() => void) | null = null;
    private text = "";
    private children: (string | Element)[] = [];
    get textContent(): string {
        return this.children.length ? this.children.map((child) => (typeof child === "string" ? child : child.textContent)).join("") : this.text;
    }
    set textContent(text: string) {
        this.text = text;
        this.children = [];
    }
    replaceChildren(...children: (string | Element)[]) {
        this.children = children;
        this.text = "";
    }
    addEventListener() {}
}

let elements: Record<string, Element> = {};
const $ = (name: string) => elements[name];
const ID = "0123456789abcdef0123456789abcdef";

/** The page at `search`: in a frame (the dock's account is `lib.whoami`) or at the top of its own window (the wallet's own host says `lib.whoami`). */
const at = async (search: string, framed: boolean) => {
    lib.framed = framed;
    vi.stubGlobal("window", { location: { search, host: "tokens.psibase.test", hostname: "tokens.psibase.test" }, addEventListener: () => {} });
    await import("./main");
    await vi.waitFor(() => expect($("other").hidden).toBe(false));
};
/** Everything the page says in the request's place: the line, whatever stands under it, and the button (null: none is offered). */
const shown = () => ({
    line: $("other-title").textContent,
    under: $("other-text").textContent + $("other-note").textContent,
    button: $("other-act").hidden ? null : $("other-act").textContent,
});
/** Presses the button, and answers which accounts the wallet was asked to be opened as (undefined: the ordinary chooser). */
const pressed = () => {
    $("other-act").onclick?.();
    return lib.switched;
};

beforeEach(() => {
    vi.resetModules();
    lib.framed = false;
    lib.user = "alice";
    lib.whoami = "alice";
    lib.session = () => Promise.resolve({ accounts: ["alice"] });
    lib.asked.length = 0;
    lib.switched.length = 0;
    elements = {};
    for (const name of [
        "who", "wait", "decide", "other", "heading", "asker", "through", "asks", "meaning", "memo", "left", "history",
        "standing", "caution", "approve", "approve-also", "decline", "time", "status", "other-title", "other-text",
        "other-act", "other-link", "other-note",
    ])
        elements[name] = new Element();
    // (As approve.html has them before the script runs.)
    $("decide").hidden = true;
    $("other").hidden = true;
    vi.stubGlobal("document", { documentElement: new Element(), getElementById: (name: string) => elements[name], createElement: () => new Element(), addEventListener: () => {} });
    // (The wallet's own host, asked who it is entered as: the page's one request at the top of its own window.)
    vi.stubGlobal("fetch", () => Promise.resolve({ ok: true, json: () => Promise.resolve({ account: lib.whoami }) }));
});
afterEach(() => {
    vi.unstubAllGlobals();
});

describe("the approval page, where the wallet is not open as the account the address names", () => {
    it("AN ACCOUNT THIS DEVICE DOES NOT KNOW IS NOT REPEATED FROM A LINK: neither the line nor the button names it, and the button opens the ordinary chooser", async () => {
        lib.session = () => Promise.resolve({ accounts: ["alice", "bob"] });
        await at(`?request=${ID}&user=mallory`, false);
        expect(shown()).toEqual({ line: "The wallet is open as @alice here.", under: "", button: "Choose the account" });
        expect(pressed()).toEqual([undefined]);
    });

    it("an account connected to the wallet on this device is named, and the button opens the wallet as it: as it was", async () => {
        lib.session = () => Promise.resolve({ accounts: ["alice", "bob"] });
        await at(`?request=${ID}&user=bob`, false);
        expect(shown()).toEqual({ line: "The wallet is open as @alice here, not as @bob.", under: "", button: "Open the wallet as @bob" });
        expect(pressed()).toEqual(["bob"]);
    });

    it("the account this page's plugin runs as is known without the list: named where the wallet's host is entered as another, and the list is not asked for", async () => {
        lib.whoami = "bob";
        lib.session = () => Promise.resolve({ unavailable: true });
        await at(`?request=${ID}&user=alice`, false);
        expect(shown()).toEqual({ line: "The wallet is open as @bob here, not as @alice.", under: "", button: "Open the wallet as @alice" });
        expect(pressed()).toEqual(["alice"]);
        expect(lib.asked).toEqual([]);
    });

    it("no account in the address: the page's own account is the one named, as it was, and nothing is asked of the plugin (no list, nothing of the request)", async () => {
        lib.whoami = null;
        await at(`?request=${ID}`, false);
        expect(shown()).toEqual({ line: "The wallet is open as nobody here, not as @alice.", under: "", button: "Open the wallet as @alice" });
        expect(lib.asked).toEqual([]);
    });

    it("THE LIST NOT TO BE HAD IS NO ACCOUNT KNOWN: a name from the address is not shown, though it may be connected", async () => {
        lib.session = () => Promise.resolve({ unavailable: true });
        await at(`?request=${ID}&user=bob`, false);
        expect(shown()).toEqual({ line: "The wallet is open as @alice here.", under: "", button: "Choose the account" });
        expect(pressed()).toEqual([undefined]);
    });

    it("IN THE DOCK the same rule for the line, and nothing to press: an account the device does not know is not named", async () => {
        lib.session = () => Promise.resolve({ accounts: ["alice", "bob"] });
        await at(`?request=${ID}&user=mallory`, true);
        expect(shown()).toEqual({ line: "The wallet is open as @alice here.", under: "", button: null });
    });

    it("in the dock a connected account is named on the line, and nothing is offered to press: as it was", async () => {
        lib.session = () => Promise.resolve({ accounts: ["alice", "bob"] });
        await at(`?request=${ID}&user=bob`, true);
        expect(shown()).toEqual({ line: "The wallet is open as @alice here, not as @bob.", under: "", button: null });
    });
});
