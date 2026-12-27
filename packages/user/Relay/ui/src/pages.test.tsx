// @vitest-environment happy-dom
//
// The relay app's pages: the networks as cards, one network's page, and
// "Add a network". Drawn from what the relay app's plugin answers (stood
// in for at its calls); Connect is the plugin's own `connect`.
//
// THE CLOCK IS PLAYED: a button of "Add a network" that does something
// takes a press only when those buttons have stood where they are for a
// moment (gofractally/psibase#2945), which `stand()` lets pass
// (`pressStood`). Where a test is about that rule the frame the page is
// shown in is played too (`frame`, further down).
import { type ClientPluginState, STANDING_MS } from "@psibase/common-lib";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type Plugin, relayOf as relayWith } from "@/lib/relay";
import { addressOf, routeOf } from "@/lib/routes";
import { askerOf, readMessage } from "@/lib/talk";
import { type Exchange, NoAnswer, browserExchange } from "@/lib/windows";
import * as W from "@/lib/words";

import { AddNetwork, NetworkPage, Networks } from "./pages";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const THERE = "BB".repeat(32);
const THIRD = "CC".repeat(32);
const HOST = "relay.open.example:8841";
const NOW = 1_797_000_900;

type Row = { channel: string; chain: string; name: string; profile: string; profile_held: boolean; display_name: string; description: string; same_name: string[]; endorsed: boolean; any_one_producer: boolean; checkpoint_time: number };
/** A profile document's id, as carried. */
const DOC = "0155122" + "0" + "ab".repeat(32);
const row = (more: Partial<Row>): Row => ({ channel: "11".repeat(32), chain: THERE, name: "closed-net", profile: "", profile_held: false, display_name: "", description: "", same_name: [], endorsed: true, any_one_producer: false, checkpoint_time: NOW - 300, ...more });

/** The relay app's plugin, stood in for at its calls. */
class Fake implements Plugin {
    rows: Row[] = [];
    providers: Record<string, string> = {};
    /** What the plugin says of a network's bytes, by the address they were exported at. */
    says: Record<string, object> = {};
    wantedOf: Record<string, object> = {};
    afterConnect: Row | null = row({ channel: "44".repeat(32) });
    finishBack = "";
    ownName = "open-net";
    /** What `connect` says the network's profile is (its id; "": it has none), what `profile` answers (null: refused), and how `keep_profile` fails. */
    linkedProfile = DOC;
    document: { id: string; document: string; json: string; name: string; description: string; icon: string; about: string; links: { label: string; url: string }[] } | null = null;
    keepFails = "";
    /** What the plugin's `logo` answers (the image as carried, and its kind); null: refused (the host is not on the person's list). */
    logo: { image: string; content_type: string } | null = null;
    connectFails = "";
    calls: { method: string; args: Record<string, unknown> }[] = [];
    constructor(private user: string) {}
    state = (): ClientPluginState => ({ status: "ready", user: this.user || null }) as unknown as ClientPluginState;
    onState = () => () => {};
    async call(method: string, args: Record<string, unknown>) {
        this.calls.push({ method, args });
        switch (method) {
            case "networks":
                return { rows: this.rows, more: false };
            case "provider":
                return this.providers[args.chain as string] ?? "";
            case "connected":
                return { registered_by: "alicedemo", registered_time: 1_796_947_200, endorsed_time: null };
            case "offered": {
                // (Played: a claim's bytes are the address it was asked at.)
                const said = this.says[text(args.claim as string)];
                if (!said) throw new Error("refused: those bytes are not what a network says of itself");
                return { ...said, name: args.name ? text(args.name as string) : "" };
            }
            case "connect":
                if (this.connectFails) throw new Error(this.connectFails);
                return { channel: "44".repeat(32), chain: THERE, held: false, named: !!args.name, name: args.name ? text(args.name as string) : "", profile: this.linkedProfile };
            case "profile":
                if (!this.document) throw new Error("not-allowed: relay may not contact ipfs.closed.example:8843: it is not on your list of outside hosts");
                return this.document;
            case "keep_profile":
                if (this.keepFails) throw new Error(this.keepFails);
                return { profile: true, icon: true };
            case "network":
                return this.afterConnect;
            case "logo":
                if (!this.logo) throw new Error("not-allowed: branding.closed.example:8843 is not on your list of outside hosts");
                return this.logo;
            case "own_claim":
                return hex("claim-of-open-net");
            case "export_name":
                if (!this.ownName) throw new Error("not-ready: no name can be proven yet");
                return hex(this.ownName);
            case "wanted":
                if (!this.wantedOf[args.request as string]) throw new Error("not-found: no such request");
                return this.wantedOf[args.request as string];
            case "finish":
                return { back: this.finishBack };
        }
        throw new Error(`unknown method ${method}`);
    }
    asked = (method: string) => this.calls.filter((call) => call.method === method).map((call) => call.args);
}

const hex = (letters: string) => Array.from(letters, (c) => c.charCodeAt(0).toString(16).padStart(2, "0")).join("");
const text = (carried: string) => (carried.match(/../g) ?? []).map((pair) => String.fromCharCode(parseInt(pair, 16))).join("");
const letters = (said: string) => Uint8Array.from(said, (c) => c.charCodeAt(0));
/** The other network's window, played: at a known address it hands over its bytes (its claim: the address; its name). */
const NAMES: Record<string, string> = { "closed.example:8843": "closed-net", "unnamed.example": "" };
let windowsAsked: string[] = [];
let windowSays: NoAnswer | null = null;
/** What was handed to the other network's window to connect this network there, and what that window answers. */
let handedThere: { address: string; claim: string; name: string }[] = [];
let thereSays: NoAnswer | null = null;
const exchange: Exchange = async (address, said) => {
    if (said.type === "connect") {
        handedThere.push({ address, claim: String.fromCharCode(...said.claim), name: String.fromCharCode(...said.name) });
        if (thereSays) throw thereSays;
        return { relay: 1, type: "connected", id: "x", name: "open-net" };
    }
    windowsAsked.push(address);
    if (windowSays) throw windowSays;
    if (!(address in NAMES)) throw new NoAnswer("failed", "nothing there");
    return { relay: 1, type: "offered", id: "x", claim: letters(address), name: letters(NAMES[address]) };
};
const relayOf = (plugin: Plugin) => relayWith(plugin, exchange);

let root: Root | null = null;
const settle = async () => {
    for (let i = 0; i < 10; i++) await act(async () => { await vi.advanceTimersByTimeAsync(0); });
};
/** Time passes on the page's clock. */
const pass = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
/** The moment the buttons have to stand before one takes a press. */
const stand = () => pass(STANDING_MS);
const draw = async (page: React.ReactElement) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(page));
    await settle();
};
const one = (testid: string, within: ParentNode = document) => within.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const words = (node: Element | null | undefined) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
/** A press: a button that is held is given nothing, as in a browser. */
const press = async (node: Element | null) => {
    await act(async () => { if (!(node as HTMLButtonElement).disabled) (node as HTMLElement).click(); });
    await settle();
};
/** A press on a button that does something, once the buttons have stood for the moment. */
const pressStood = async (testid: string) => {
    await stand();
    await press(one(testid));
};
const type = async (node: Element | null, text: string) => {
    const input = node as HTMLInputElement;
    await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};
const submit = async (form: Element | null) => {
    await act(async () => { form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })); });
    await settle();
};

beforeEach(() => {
    // (The page's own clock too: the moment is counted on `performance.now`.)
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    document.body.innerHTML = "";
    windowsAsked = [];
    windowSays = null;
    handedThere = [];
    thereSays = null;
    window.localStorage.clear();
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
    vi.clearAllTimers();
    vi.useRealTimers();
});

describe("the networks", () => {
    it("NONE YET: a friendly empty state with the one thing to do", async () => {
        const plugin = new Fake("alicedemo");
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        expect(words(one("title"))).toBe("Networks");
        expect(words(one("no-networks"))).toBe("No networks yetAdd the first one: all it takes is its address.Add a network");
        expect(one("connect-first")!.getAttribute("href")).toBe("/add");
    });

    it("A CARD A NETWORK: mark, name, description, a coloured badge, and four facts as tiles", async () => {
        const plugin = new Fake("alicedemo");
        // (The first network's profile is kept on this network: its name, description and icon are read here.)
        plugin.rows = [row({ profile: DOC, profile_held: true, display_name: "Closed Network", description: "A members' network" }), row({ channel: "22".repeat(32), chain: THIRD, name: "", any_one_producer: true, checkpoint_time: 0 })];
        plugin.providers[THERE] = "closed.example:8843";
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        const [first, second] = all("network-card");
        expect(words(one("network-mark", first))).toBe("C");
        expect(words(one("network-name", first))).toBe("Closed Network");
        expect(words(one("network-proven-name", first))).toBe("closed-net");
        expect(words(one("network-description", first))).toBe("A members' network");
        expect(words(one("network-status", first))).toBe("Connected");
        expect(one("network-status", first)!.className).toContain("emerald");
        expect(words(one("fact-secured", first))).toBe("SecuritySecured by its block producersi");
        expect(words(one("fact-heard", first))).toBe("Last heard from5 minutes ago");
        expect(words(one("fact-connected", first))).toBe("Connected2026-12-11 by @alicedemo");
        expect(words(one("fact-address", first))).toBe("Addressclosed.example:8843");
        expect(one("card-details", first)!.getAttribute("href")).toBe("/network/closed-net");
        // (The ids went to the plugin as it gave them; shown nowhere.)
        expect(plugin.asked("connected")[0]).toEqual({ channel: "11".repeat(32) });
        expect(document.body.textContent).not.toMatch(/bbbbbbbb|BBBBBBBB/);
        // A network with no name and no address here: said so, and what it rests on.
        expect(words(one("network-name", second))).toBe("Unnamed network");
        expect(words(one("fact-secured", second))).toContain("Secured by any one of its block producers");
        expect(words(one("fact-heard", second))).toBe("Last heard fromnot yet");
        expect(one("card-details", second)!.getAttribute("href")).toBe(`/network/${THIRD.toLowerCase()}`);
    });

    it("NOTHING ABOUT WAITING unless relay says the connection is not usable: then one badge and one plain line", async () => {
        const plugin = new Fake("");
        plugin.rows = [row({}), row({ channel: "22".repeat(32), chain: THIRD, name: "third-net", endorsed: false })];
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        const [usable, not] = all("network-card");
        expect(one("not-ready", usable)).toBeNull();
        expect(words(one("network-status", not))).toBe("Not in use");
        expect(one("network-status", not)!.className).toContain("amber");
        expect(words(one("not-ready", not))).toBe("This connection is not in use.");
        // No sentence anywhere says that anybody must accept anything.
        expect(document.body.textContent).not.toMatch(/accept|propos|waiting for/i);
    });

    it("two connections to one network are one card: the usable one", async () => {
        const plugin = new Fake("");
        plugin.rows = [row({ endorsed: false, name: "" }), row({ channel: "33".repeat(32) })];
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        expect(all("network-card")).toHaveLength(1);
        expect(words(one("network-status"))).toBe("Connected");
    });

    it("the same name twice: each card says so, and each page is addressed by its id", async () => {
        const plugin = new Fake("");
        plugin.rows = [row({ same_name: ["22".repeat(32)] }), row({ channel: "22".repeat(32), chain: THIRD, same_name: ["11".repeat(32)] })];
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        expect(all("same-name").map(words)).toEqual([W.SAME_NAME, W.SAME_NAME]);
        expect(one("card-details")!.getAttribute("href")).toBe(`/network/${THERE.toLowerCase()}`);
    });

    it("the list cannot be read: said, not an empty list", async () => {
        const plugin = new Fake("");
        plugin.call = async () => { throw new Error("no"); };
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        expect(words(one("networks-failed"))).toBe("The networks could not be read. Try again.");
        expect(one("no-networks")).toBeNull();
    });
});

describe("one network's page", () => {
    it("the same identity and facts, larger; a name nobody has: said", async () => {
        const plugin = new Fake("");
        plugin.rows = [row({})];
        await draw(<NetworkPage relay={relayOf(plugin)} name="closed-net" now={NOW} />);
        expect(words(one("network-name"))).toBe("closed-net");
        expect(words(one("fact-connected"))).toContain("by @alicedemo");
        expect(one("back-list")!.getAttribute("href")).toBe("/");
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        await draw(<NetworkPage relay={relayOf(plugin)} name="nobody" now={NOW} />);
        expect(words(one("network-none"))).toBe("There is no such network here.");
    });
});

describe("add a network", () => {
    const there = { chain: THERE, this_network: false, channel: null, profile: DOC, changes: 0, any_one_producer: false };
    const known = (plugin: Fake) => {
        plugin.says["closed.example:8843"] = there;
        return plugin;
    };

    it("ADDRESS -> LOOK UP -> CONFIRM -> CONNECT: that network's window hands over bytes, the plugin says what they say, and Connect is the plugin's own, once, with those bytes", async () => {
        const plugin = known(new Fake("alicedemo"));
        await draw(<AddNetwork relay={relayOf(plugin)} signIn={() => {}} host={HOST} />);
        expect(one("add-found")).toBeNull();
        await type(one("add-address"), " Closed.Example:8843 ");
        await submit(one("add-form"));
        expect(windowsAsked).toEqual(["closed.example:8843"]);
        // BYTES between the pages; hex only at the plugin's door.
        expect(plugin.asked("offered")).toEqual([{ claim: hex("closed.example:8843"), name: hex("closed-net") }]);
        expect(words(one("found-name"))).toBe("closed-net");
        expect(words(one("found-address"))).toBe("closed.example:8843");
        expect(words(one("found-secured"))).toBe("Secured by its block producers");
        expect(plugin.asked("connect")).toEqual([]);
        await pressStood("connect");
        expect(plugin.asked("connect")).toEqual([{ claim: hex("closed.example:8843"), name: hex("closed-net"), provider: "closed.example:8843" }]);
        expect(words(one("done-text"))).toBe("closed-net is connected.");
        expect(one("add-done")!.dataset.usable).toBe("true");
        expect(one("go-back")).toBeNull();
        expect(one("see-all")!.getAttribute("href")).toBe("/");
        // ONE WAY SO FAR. For a person with no account there: one line, and the way for somebody who has one.
        expect(words(one("other-way"))).toBe("No account on closed-net? Until it connects this network, nothing arrives there. Open closed.example:8843 ›");
        expect(one("other-way-link")!.getAttribute("href")).toBe("https://relay.closed.example:8843/add?address=open.example%3A8841");
        // BOTH SIDES IN ONE VISIT: this network's own word of itself (bytes from its own plugin) is handed to that
        // network's window, which does its own Connect; then both ways are said, and the one line is gone.
        expect(words(one("connect-there"))).toBe("Connect this network on closed-net too");
        expect(handedThere).toEqual([]);
        await pressStood("connect-there");
        expect(handedThere).toEqual([{ address: "closed.example:8843", claim: "claim-of-open-net", name: "open-net" }]);
        expect(words(one("done-text"))).toBe("closed-net is connected, both ways.");
        expect(one("connect-there")).toBeNull();
        expect(one("other-way")).toBeNull();
        // (Nothing more was signed HERE for it.)
        expect(plugin.asked("connect")).toHaveLength(1);
        expect(document.body.textContent).not.toMatch(/accept|propos|waiting/i);
    });

    it("the other direction, where that network's window is closed or refuses: said, and the press can be made again; a network that can prove no name yet is handed over without one", async () => {
        const plugin = known(new Fake("alicedemo"));
        plugin.ownName = "";
        await draw(<AddNetwork relay={relayOf(plugin)} signIn={() => {}} host={HOST} address="closed.example:8843" />);
        await submit(one("add-form"));
        await pressStood("connect");
        thereSays = new NoAnswer("closed");
        await pressStood("connect-there");
        expect(words(one("there-bad"))).toBe("closed.example:8843's window was closed before it answered. Press again.");
        expect(words(one("done-text"))).toBe("closed-net is connected.");
        thereSays = new NoAnswer("failed", "Your account has no resources left.");
        await pressStood("connect-there");
        expect(words(one("there-bad"))).toBe("Your account has no resources left.");
        thereSays = null;
        await pressStood("connect-there");
        expect(handedThere.at(-1)).toEqual({ address: "closed.example:8843", claim: "claim-of-open-net", name: "" });
        expect(words(one("done-text"))).toBe("closed-net is connected, both ways.");
    });

    it("A NETWORK'S PROFILE. Kept on this network: name and description from the row and the icon read here, for anybody. Not kept: the proven name and the neutral mark, and for the person signed in the document and icon are asked for quietly; a visitor asks nothing", async () => {
        const png = [0x89, 0x50, 0x4e, 0x47, 1, 2, 3];
        const logo = { image: png.map((b) => b.toString(16).padStart(2, "0")).join("").toUpperCase(), content_type: "image/png" };
        const doc = { id: DOC, document: "AA", json: "{}", name: "Closed Network", description: "A members' network", icon: DOC, about: "Run by its members.\nSince 2026.", links: [{ label: "Site", url: "https://closed.example" }, { label: "", url: "" }] };
        // KEPT HERE, a visitor: everything shows, and the picture is read (this network's own store: no call leaves it).
        const visitor = new Fake("");
        visitor.rows = [row({ profile: DOC, profile_held: true, display_name: "Closed Network", description: "A members' network" })];
        visitor.logo = logo;
        await draw(<Networks relay={relayOf(visitor)} now={NOW} />);
        expect(words(one("network-name"))).toBe("Closed Network");
        expect(one("network-picture")!.getAttribute("src")).toBe(`data:image/png;base64,${btoa(String.fromCharCode(...png))}`);
        expect(visitor.asked("profile")).toEqual([]);
        expect(one("show-icon")).toBeNull();
        // NOT KEPT, a visitor: the proven name, the mark, and nothing is asked.
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const other = new Fake("");
        other.rows = [row({ profile: DOC })];
        other.logo = logo;
        other.document = doc;
        await draw(<Networks relay={relayOf(other)} now={NOW} />);
        expect([words(one("network-name")), words(one("network-mark")), other.asked("logo").length + other.asked("profile").length]).toEqual(["closed-net", "C", 0]);
        // NOT KEPT, signed in, the host not on the person's list: refused, without a word; "Show this network's icon" says what it takes.
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const plugin = new Fake("alicedemo");
        plugin.rows = [row({ profile: DOC })];
        plugin.providers[THERE] = "closed.example:8843";
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        expect(plugin.asked("logo")).toEqual([{ channel: "11".repeat(32) }]);
        expect(plugin.asked("profile")).toEqual([{ channel: "11".repeat(32) }]);
        expect([words(one("network-name")), one("network-picture"), one("show-icon-line")]).toEqual(["closed-net", null, null]);
        await press(one("show-icon"));
        expect(words(one("show-icon-line"))).toBe("Your device would ask ipfs.closed.example:8843 for it, and that host is not on your list of outside hosts for Networks. A page cannot add it for you yet.");
        // ALLOWED: what the verified document says, and its icon.
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        plugin.logo = logo;
        plugin.document = doc;
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        expect([words(one("network-name")), words(one("network-proven-name")), words(one("network-description"))]).toEqual(["Closed Network", "closed-net", "A members' network"]);
        expect(one("network-picture")).not.toBeNull();
        expect(one("show-icon")).toBeNull();
        expect(window.localStorage.length).toBe(0);
        // ITS OWN PAGE: about and links, as text. A link is its label and its address in full, and is no link.
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        await draw(<NetworkPage relay={relayOf(plugin)} name="closed-net" now={NOW} />);
        expect(words(one("network-about"))).toBe("AboutRun by its members. Since 2026.");
        expect(all("network-link").map(words)).toEqual(["Site: https://closed.example"]);
        expect(document.querySelectorAll('[data-testid="network-links"] a').length).toBe(0);
        // A network with no profile at all: nothing is asked.
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const bare = new Fake("alicedemo");
        bare.rows = [row({})];
        await draw(<Networks relay={relayOf(bare)} now={NOW} />);
        expect(bare.asked("logo").length + bare.asked("profile").length).toBe(0);
        expect(one("show-icon")).toBeNull();
    });

    it("the other network's words are text and are cut to a length: markup in a profile is shown as its letters", async () => {
        const plugin = new Fake("alicedemo");
        plugin.rows = [row({ profile: DOC, profile_held: true, display_name: "<b>Bold</b>" + "x".repeat(100), description: "<img src=x onerror=alert(1)>" })];
        await draw(<Networks relay={relayOf(plugin)} now={NOW} />);
        expect(words(one("network-name"))).toBe(("<b>Bold</b>" + "x".repeat(100)).slice(0, 60));
        expect(one("network-card")!.querySelector("b, img:not([data-testid])")).toBeNull();
    });

    it("AFTER CONNECT, “Keep <name>'s profile here” is one press, the relay app's own, with what it costs and gives in one line; where the document cannot be fetched that is said; a network with no profile is offered nothing", async () => {
        const plugin = known(new Fake("alicedemo"));
        await draw(<AddNetwork relay={relayOf(plugin)} signIn={() => {}} host={HOST} address="closed.example:8843" />);
        await submit(one("add-form"));
        await pressStood("connect");
        expect(words(one("keep-profile"))).toBe("Keep closed-net's profile hereUses a little of your storage. Then everyone on this network sees its name, description and icon.");
        plugin.keepFails = "not-allowed: relay may not contact ipfs.closed.example:8843: it is not on your list of outside hosts";
        await pressStood("keep");
        expect(words(one("keep-bad"))).toBe("Its profile could not be fetched: ipfs.closed.example:8843 is not on your list of outside hosts for Networks, and a page cannot add it for you yet.");
        plugin.keepFails = "";
        await pressStood("keep");
        expect(plugin.asked("keep_profile").at(-1)).toEqual({ channel: "44".repeat(32) });
        expect(words(one("kept"))).toBe("Its profile is kept here.");
        expect(one("keep")).toBeNull();
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const none = known(new Fake("alicedemo"));
        none.linkedProfile = "";
        await draw(<AddNetwork relay={relayOf(none)} signIn={() => {}} host={HOST} address="closed.example:8843" />);
        await submit(one("add-form"));
        await pressStood("connect");
        expect(one("keep-profile")).toBeNull();
    });

    it("a network with no name it can prove yet is connected without one; relay's row says it cannot be used yet: one plain line", async () => {
        const plugin = new Fake("alicedemo");
        plugin.says["unnamed.example"] = { ...there, profile: "" };
        plugin.afterConnect = row({ endorsed: false });
        await draw(<AddNetwork relay={relayOf(plugin)} signIn={() => {}} host={HOST} address="unnamed.example" />);
        // (An address that came with the page is filled in; that network's window opens on the person's press.)
        expect((one("add-address") as HTMLInputElement).value).toBe("unnamed.example");
        expect(windowsAsked).toEqual([]);
        await submit(one("add-form"));
        expect(plugin.asked("offered")).toEqual([{ claim: hex("unnamed.example"), name: null }]);
        expect(words(one("found-name"))).toBe("unnamed.example");
        await pressStood("connect");
        expect(plugin.asked("connect")).toEqual([{ claim: hex("unnamed.example"), name: null, provider: "unnamed.example" }]);
        expect(words(one("done-text"))).toBe("unnamed.example is added. This connection is not in use.");
    });

    it("ANOTHER APP ASKED (its request's id in the page's address): the plugin says the address and the app; after Connect one button closes the request and returns the person", async () => {
        const plugin = known(new Fake("alicedemo"));
        plugin.wantedOf["r7"] = { id: "r7", asker: "bridge", address: "closed.example:8843", made: NOW };
        const went: string[][] = [];
        await draw(<AddNetwork relay={relayOf(plugin)} signIn={() => {}} host={HOST} request="r7" go={(...to) => went.push(to)} />);
        expect(plugin.asked("wanted")).toEqual([{ request: "r7" }]);
        expect((one("add-address") as HTMLInputElement).value).toBe("closed.example:8843");
        expect(words(one("asked-by"))).toBe("No relay exists to this network yet. Token Bridge asked to create one.");
        await submit(one("add-form"));
        await pressStood("connect");
        expect(one("asked-by")).toBeNull();
        expect(words(one("go-back"))).toBe("Back to Token Bridge");
        // THE HOST RETURNS THE PERSON (the plugin answers no path): the page goes nowhere by itself.
        await pressStood("go-back");
        expect(plugin.asked("finish")).toEqual([{ request: "r7" }]);
        expect(went).toEqual([]);
        // A client that does not return by itself: the plugin says the path on the asking app's site.
        plugin.finishBack = "/send?to=bobdemo12%40closed.example%3A8843";
        await pressStood("go-back");
        expect(went).toEqual([["https://bridge.open.example:8841/send?to=bobdemo12%40closed.example%3A8843", "bridge", "/send?to=bobdemo12%40closed.example%3A8843"]]);
    });

    it("connected already: said, with the way back and no Connect; this network's own address and a wrong one: refused before any window opens", async () => {
        const plugin = new Fake("alicedemo");
        plugin.says["closed.example:8843"] = { ...there, channel: "11".repeat(32) };
        plugin.wantedOf["r7"] = { id: "r7", asker: "bridge", address: "closed.example:8843", made: NOW };
        await draw(<AddNetwork relay={relayOf(plugin)} signIn={() => {}} host={HOST} request="r7" go={() => {}} />);
        await submit(one("add-form"));
        expect(words(one("found-known"))).toBe("Already connected.Back to Token Bridge");
        expect(one("connect")).toBeNull();
        await type(one("add-address"), "open.example:8841");
        await submit(one("add-form"));
        expect(words(one("add-bad"))).toBe("That is this network's own address.");
        await type(one("add-address"), "not an address");
        await submit(one("add-form"));
        expect(words(one("add-bad"))).toBe("That is not an address. Try a name such as example.org.");
        expect(windowsAsked).toHaveLength(1);
    });

    it("no answer: nothing there, a blocked window, a window closed early: each said; signed out: Sign in instead of Connect; a refused Connect: the plugin's sentence", async () => {
        // SIGNED OUT: an account connects a network, so Sign in comes first and nothing is looked up.
        const out = known(new Fake(""));
        let asked = 0;
        await draw(<AddNetwork relay={relayOf(out)} signIn={() => asked++} host={HOST} address="closed.example:8843" />);
        expect(words(one("add-signed-out"))).toBe("Sign into add a network: an account connects it.");
        expect(one("add-form")).toBeNull();
        await press(one("add-sign-in"));
        expect(asked).toBe(1);
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        // ANOTHER ACCOUNT than the request was made as: said, with the way to open this app as that one.
        const switched: string[] = [];
        await draw(<AddNetwork relay={relayOf(known(new Fake("carol")))} signIn={() => {}} host={HOST} request="r7" asAccount="alicedemo" switchTo={(to) => switched.push(to)} framed={false} />);
        expect(words(one("add-other-account"))).toBe("This was asked for as @alicedemo. Networks is open as @carol here.Open Networks as @alicedemo");
        await press(one("add-switch"));
        expect(switched).toEqual(["alicedemo"]);
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        await draw(<AddNetwork relay={relayOf(known(new Fake("alicedemo")))} signIn={() => {}} host={HOST} />);
        await type(one("add-address"), "nowhere.example");
        await submit(one("add-form"));
        expect(words(one("add-bad"))).toBe("No network answered at nowhere.example. Check the address.");
        windowSays = new NoAnswer("blocked");
        await submit(one("add-form"));
        expect(words(one("add-bad"))).toBe("Your browser blocked the window. Allow pop-ups for this page, then press again.");
        windowSays = new NoAnswer("closed");
        await submit(one("add-form"));
        expect(words(one("add-bad"))).toBe("nowhere.example's window was closed before it answered. Press again.");
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        windowSays = null;
    window.localStorage.clear();
        const plugin = known(new Fake("alicedemo"));
        plugin.connectFails = "refused: Your account has no resources left.";
        await draw(<AddNetwork relay={relayOf(plugin)} signIn={() => {}} host={HOST} address="closed.example:8843" />);
        await submit(one("add-form"));
        await pressStood("connect");
        expect(words(one("add-bad"))).toBe("Your account has no resources left.");
        expect(one("add-done")).toBeNull();
    });
});

describe("add a network: its buttons take a press only when they have stood still (gofractally/psibase#2945)", () => {
    /**
     * THE FRAME THE PAGE IS SHOWN IN, PLAYED (happy-dom lays nothing out):
     * as it was seen of the Wallet's sheet, 508 tall under a page of 560,
     * the page scrolled by 52; made 53 taller, the page came back to its
     * top and every button stood 52 lower. A press is made at a height in
     * it (`pressAt`) and goes to the button that stands there then.
     */
    const frame = { height: 508, scrolled: 52 };
    /** Where the buttons are in the PAGE (their tops; each is 48 tall, one under the other as a narrow sheet wraps them). What was made comes where Connect stood. */
    const IN_PAGE: Record<string, number> = { connect: 350, "connect-there": 350, "go-back": 402, keep: 454 };
    const TALL = 48;
    /** The middle of the first button's place (Connect, then "Connect there") and of the second's ("Back to ..."), as the frame first shows them. */
    const FIRST = 350 - 52 + TALL / 2;
    const SECOND = FIRST + 52;
    /** The buttons that do something for the person, by what the tests know them as. */
    const answering = () => Array.from(document.querySelectorAll<HTMLButtonElement>(Object.keys(IN_PAGE).map((testid) => `[data-testid="${testid}"]`).join(",")));
    const standsAt = (y: number) =>
        answering().find((button) => {
            const { top, height } = button.getBoundingClientRect();
            return height > 0 && y >= top && y < top + height;
        });
    /** A press at `y` in the frame: it goes to whatever stands there NOW. Says which button that was. */
    const pressAt = async (y: number) => {
        const button = standsAt(y);
        if (button) await press(button);
        return button?.dataset.testid;
    };
    /** Home makes the sheet as tall as the page said: the page comes back to its top. `told`: the window says so. */
    const madeTaller = async (told: boolean) => {
        frame.height = 561;
        frame.scrolled = 0;
        if (told) await act(async () => { window.dispatchEvent(new Event("resize")); });
    };
    /** Which answering buttons are on screen, and whether each is held. */
    const held = () => Object.fromEntries(answering().map((button) => [button.dataset.testid, button.disabled]));

    const placed = HTMLElement.prototype.getBoundingClientRect;
    beforeEach(() => {
        frame.height = 508;
        frame.scrolled = 52;
        HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
            const top = IN_PAGE[this.dataset.testid ?? ""];
            return (top === undefined ? { left: 0, top: 0, width: 0, height: 0 } : { left: 16, top: top - frame.scrolled, width: 408, height: TALL }) as DOMRect;
        };
        Object.defineProperty(window, "innerHeight", { configurable: true, get: () => frame.height });
        Object.defineProperty(window, "scrollY", { configurable: true, get: () => frame.scrolled });
    });
    afterEach(() => {
        HTMLElement.prototype.getBoundingClientRect = placed;
    });

    /** Another app's request, its network found: Connect is on screen. */
    const found = async () => {
        const plugin = new Fake("alicedemo");
        plugin.says["closed.example:8843"] = { chain: THERE, this_network: false, channel: null, profile: DOC, changes: 0, any_one_producer: false };
        plugin.wantedOf["r7"] = { id: "r7", asker: "bridge", address: "closed.example:8843", made: NOW };
        await draw(<AddNetwork relay={relayOf(plugin)} signIn={() => {}} host={HOST} request="r7" go={() => {}} />);
        await submit(one("add-form"));
        expect(one("connect")).not.toBeNull();
        return plugin;
    };
    /** What the page did for the person: the plugin's calls that change something, and what was handed to the other network's window. */
    const done = (plugin: Fake) => [...plugin.calls.map((call) => call.method).filter((method) => ["connect", "keep_profile", "finish"].includes(method)), ...handedThere.map(() => "handed there")];

    // THE FAULT THIS CATCHES: a button that is live the instant it is
    // drawn, and one left live while the others are held. Planted:
    // `!live` taken out of "Back to ..."'s `disabled` where what was
    // made is drawn (pages.tsx); seen red ("Back to Token Bridge" was
    // drawn live the instant it came under where Connect had stood),
    // restored.
    it("Connect is not live until it has stood for the moment; what comes in its place when it is done is held again, so a second press does nothing", async () => {
        const plugin = await found();
        expect(held()).toEqual({ connect: true });
        expect(await pressAt(FIRST)).toBe("connect");
        await pass(STANDING_MS - 1);
        expect(held()).toEqual({ connect: true });
        expect(await pressAt(FIRST)).toBe("connect");
        expect(done(plugin)).toEqual([]);

        await pass(1);
        expect(held()).toEqual({ connect: false });
        expect(await pressAt(FIRST)).toBe("connect");
        expect(done(plugin)).toEqual(["connect"]);

        // What was made stands where Connect stood: "Connect there" at its place, "Back to ..." and "Keep" under it.
        expect(held()).toEqual({ "connect-there": true, "go-back": true, keep: true });
        expect(await pressAt(FIRST)).toBe("connect-there");
        expect(await pressAt(SECOND)).toBe("go-back");
        expect(await pressAt(SECOND + 52)).toBe("keep");
        await pass(STANDING_MS - 1);
        expect(held()).toEqual({ "connect-there": true, "go-back": true, keep: true });
        expect(await pressAt(SECOND)).toBe("go-back");
        expect(done(plugin)).toEqual(["connect"]);

        await pass(1);
        expect(held()).toEqual({ "connect-there": false, "go-back": false, keep: false });
        expect(await pressAt(SECOND)).toBe("go-back");
        expect(done(plugin)).toEqual(["connect", "finish"]);
    });

    // THE FAULT THIS CATCHES: the one that was seen. A sheet made taller
    // after the first paint puts "Connect there" where "Back to ..."
    // was, and a press on its way to "Back to ..." hands this network
    // over to the other one. Planted: the word "moved" not heeded
    // (pages.tsx, what `standing` is given to tell: `live` set only at
    // "still"); seen red (the buttons were still drawn live the instant
    // the sheet was made taller), restored.
    it("a sheet made taller after the first paint: a press at a button's old place does nothing", async () => {
        const plugin = await found();
        await stand();
        expect(await pressAt(FIRST)).toBe("connect");
        await stand();
        expect(held()).toEqual({ "connect-there": false, "go-back": false, keep: false });
        expect(standsAt(SECOND)?.dataset.testid).toBe("go-back");

        await madeTaller(true);
        // What stands where "Back to ..." was is "Connect there", and it takes no press; nor does any other.
        expect(standsAt(SECOND)?.dataset.testid).toBe("connect-there");
        expect(held()).toEqual({ "connect-there": true, "go-back": true, keep: true });
        expect(await pressAt(SECOND)).toBe("connect-there");
        expect(await pressAt(SECOND + 52)).toBe("go-back");
        await pass(STANDING_MS - 1);
        expect(held()).toEqual({ "connect-there": true, "go-back": true, keep: true });
        expect(await pressAt(SECOND)).toBe("connect-there");
        expect(done(plugin)).toEqual(["connect"]);

        // It has stood for the moment: live again, and "Back to ..." is taken where it now stands.
        await pass(1);
        expect(held()).toEqual({ "connect-there": false, "go-back": false, keep: false });
        expect(await pressAt(SECOND + 52)).toBe("go-back");
        expect(done(plugin)).toEqual(["connect", "finish"]);
    });

    // THE FAULT THIS CATCHES: a move in the same instant as the press,
    // before any event of it was told: the button still looks live, and
    // only a look at the press itself sees that it has moved. Planted:
    // the look taken out of `pressed` (pages.tsx: it ran what it was
    // given at once); seen red (this network was handed to the other
    // one's window: the press meant for "Back to ..." landed on "Connect
    // there"), restored.
    it("a move in the same instant as the press, told by no event yet: the press is not taken", async () => {
        const plugin = await found();
        await stand();
        expect(await pressAt(FIRST)).toBe("connect");
        await stand();
        await madeTaller(false);
        expect(held()).toEqual({ "connect-there": false, "go-back": false, keep: false });
        expect(await pressAt(SECOND)).toBe("connect-there");
        expect(done(plugin)).toEqual(["connect"]);
        // And they are drawn held from that press on, for the moment.
        expect(held()).toEqual({ "connect-there": true, "go-back": true, keep: true });
        await stand();
        expect(held()).toEqual({ "connect-there": false, "go-back": false, keep: false });
        expect(await pressAt(SECOND + 104)).toBe("keep");
        expect(done(plugin)).toEqual(["connect", "keep_profile"]);
    });
});

describe("the other network's window", () => {
    it("is asked at that network's relay app's origin until it answers, read only from that window and origin, and closed", async () => {
        const posted: [unknown, string][] = [];
        let closed = false;
        const peer = { postMessage: (message: unknown, origin: string) => void posted.push([message, origin]), closed: false, close: () => void (closed = true) };
        let heard: (from: unknown, origin: string, data: unknown) => void = () => {};
        const opened: string[] = [];
        const asker = browserExchange((address) => (opened.push(address), peer), (on) => ((heard = on), () => {}));
        const answer = asker("closed.example:8843", { type: "which" });
        expect(opened).toEqual(["https://relay.closed.example:8843/offer.html"]);
        const [which, origin] = posted[0] as [{ id: string; type: string }, string];
        expect([which.type, origin]).toEqual(["which", "https://relay.closed.example:8843"]);
        const offer = { relay: 1, type: "offered", id: which.id, claim: Uint8Array.from([1, 2]), name: new Uint8Array() };
        // Another window, another origin, text for bytes: not read.
        heard({}, origin, offer);
        heard(peer, "https://relay.elsewhere.example", offer);
        heard(peer, origin, { ...offer, claim: "0102" });
        expect(closed).toBe(false);
        heard(peer, origin, offer);
        expect(await answer).toEqual(offer);
        expect(closed).toBe(true);
        // "CONNECT MY NETWORK THERE TOO": the bytes go as bytes, and only that window's "connected" ends it.
        closed = false;
        posted.length = 0;
        const there = asker("closed.example:8843", { type: "connect", claim: Uint8Array.from([7]), name: new Uint8Array() });
        const [connect] = posted[0] as [{ id: string; type: string; claim: Uint8Array }, string];
        expect([connect.type, connect.claim]).toEqual(["connect", Uint8Array.from([7])]);
        heard(peer, origin, { ...offer, id: connect.id });
        expect(closed).toBe(false);
        heard(peer, origin, { relay: 1, type: "connected", id: connect.id, name: "open-net" });
        expect(await there).toEqual({ relay: 1, type: "connected", id: connect.id, name: "open-net" });
        expect(closed).toBe(true);
    });
    it("no window: blocked", async () => {
        await expect(browserExchange(() => null, () => () => {})("closed.example", { type: "which" })).rejects.toMatchObject({ kind: "blocked" });
    });
    it("who may ask the window: another network's relay page, or its home page (the dock); a message is exactly one of the shapes", () => {
        expect(askerOf("https://relay.open.example:8841")).toEqual({ network: "open.example:8841", through: "relay" });
        expect(askerOf("https://home.open.example:8841")).toEqual({ network: "open.example:8841", through: "home" });
        expect(askerOf("https://bridge.open.example:8841")).toBeNull();
        expect(askerOf("http://relay.open.example")).toBeNull();
        const id = "ab".repeat(12);
        expect(readMessage({ relay: 1, type: "which", id })).toEqual({ relay: 1, type: "which", id });
        expect(readMessage({ relay: 1, type: "which", id, more: 1 })).toBeNull();
        expect(readMessage({ relay: 1, type: "offered", id, claim: new Uint8Array(), name: new Uint8Array() })).toBeNull();
        expect(readMessage({ relay: 1, type: "offered", id, claim: Uint8Array.from([1]), name: new Uint8Array() })).not.toBeNull();
        expect(readMessage({ bridge: 1, type: "which", id })).toBeNull();
        expect(readMessage({ relay: 1, type: "connect", id, claim: Uint8Array.from([1]), name: new Uint8Array() })).not.toBeNull();
        expect(readMessage({ relay: 1, type: "connect", id, claim: "01", name: "" })).toBeNull();
        expect(readMessage({ relay: 1, type: "connected", id, name: "open-net" })).not.toBeNull();
    });
});

describe("addresses", () => {
    it("which page an address is", () => {
        expect(routeOf({ pathname: "/", search: "" })).toEqual({ page: "list" });
        expect(routeOf({ pathname: "/network/closed-net", search: "" })).toEqual({ page: "network", key: "closed-net" });
        expect(routeOf({ pathname: "/add", search: "?address=closed.example%3A8843" })).toEqual({ page: "add", address: "closed.example:8843", request: "", user: "" });
        // WHERE THE HOST SENDS A PERSON for another app's request: the id and the account it was made as, nothing else.
        expect(routeOf({ pathname: "/approve.html", search: "?request=r7&user=alicedemo" })).toEqual({ page: "add", address: "", request: "r7", user: "alicedemo" });
        expect(routeOf({ pathname: "/approve.html", search: "?request=r7&user=Not%20One" })).toEqual({ page: "add", address: "", request: "r7", user: "" });
        expect(routeOf({ pathname: "/anything", search: "" })).toEqual({ page: "list" });
    });
    it("an address as a person types one", () => {
        expect(addressOf("https://Closed.Example:8843/")).toBe("closed.example:8843");
        expect(addressOf("a b")).toBeNull();
    });
    it("how long ago", () => {
        expect(W.ago(NOW - 10, NOW)).toBe("just now");
        expect(W.ago(NOW - 7200, NOW)).toBe("2 hours ago");
        expect(W.ago(NOW - 3 * 86400, NOW)).toBe("3 days ago");
    });
});
