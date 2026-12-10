// @vitest-environment happy-dom
//
// The bridge's front page, a network's own page, and "Add a network":
// drawn from the plugin's `networks` alone; adding one asks the other
// network's window which it is and then the plugin to connect it.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type Network, type NetworkToken, fromPlugin, toPlugin } from "@/lib/plugin";
import { lastUpdate } from "@/lib/portal-words";
import { leaving, leftFor, routeOf } from "@/lib/routes";
import { readMessage } from "@/lib/talk";
import { FakePlugin, HERE, THERE } from "@/test/fake-plugin";

import { AddNetwork, NetworkPage, Portal } from "./portal";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** A plugin whose relay knows no network yet (each test says what it knows). */
const fresh = (user: string) => {
    const plugin = new FakePlugin(user);
    plugin.networkRows = [];
    return plugin;
};
const HOST = "bridge.open.example:8841";
const DOMAIN = "closed.example:8843";
const THIRD = "cc".repeat(32);

let root: Root | null = null;
const settle = async () => {
    for (let i = 0; i < 10; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const draw = async (page: React.ReactElement) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(page));
    await settle();
};
const one = (testid: string, within: ParentNode = document) => within.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, within: ParentNode = document) => Array.from(within.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const words = (node: Element | null | undefined) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
const press = async (node: Element | null) => {
    await act(async () => { (node as HTMLElement).click(); });
    await settle();
};
const type = async (node: Element | null, text: string) => {
    const input = node as HTMLInputElement;
    await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
};

const token = (more: Partial<NetworkToken>): NetworkToken => ({
    token: 1, token_name: "PSI", received_here: false, home_name: "", home_issuer: "", standing: "60.0000", sent: "3", sent_amount: "155.0000", received: "1", received_amount: "40.0000",
    returned: "0", returned_amount: "0.0000", sent_today: "0", sent_amount_today: "0.0000", received_today: "0", received_amount_today: "0.0000", ...more,
});
const closed: Network = {
    chain: THERE, name: "closed-net", name_time: 1_797_000_000, same_name: false, provider: DOMAIN, status: "connected", changes: 2, last_update: 1_797_000_600, sent: "3", received: "3",
    tokens: [token({}), token({ token: 3, token_name: "bridge.closed.GOLD", received_here: true, home_name: "GOLD", home_issuer: "goldsmith", standing: "2.50", sent: "0", sent_amount: "0.00", received: "2", received_amount: "2.50", received_today: "1", received_amount_today: "1.00" })],
};
const proposed: Network = { chain: THIRD, name: "", name_time: 0, same_name: false, provider: "", status: "proposed", changes: 0, last_update: 0, tokens: [], sent: "0", received: "0" };

beforeEach(() => {
    document.body.innerHTML = "";
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
});

describe("the front page", () => {
    it("A FIRST VISIT, no network connected: the welcome, the person's address with Copy, History and Send, and the way to connect the first one", async () => {
        const plugin = fresh("alicedemo");
        const copied: string[] = [];
        Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: (text: string) => (copied.push(text), Promise.resolve()) } });
        await draw(<Portal plugin={plugin} signIn={() => {}} host={HOST} />);
        expect(words(one("welcome"))).toBe("Welcome to Psibase Bridge");
        expect(words(one("welcome-line"))).toBe("Send and receive tokens between this network and other psibase networks.");
        expect((one("to-history") as HTMLAnchorElement).getAttribute("href")).toBe("/history");
        expect((one("to-send") as HTMLAnchorElement).getAttribute("href")).toBe("/send");
        // THE ADDRESS: the account at this network's own address, as it was reached (the bridge's host without "bridge.").
        expect(words(one("address"))).toBe("alicedemo@open.example:8841");
        expect(words(one("your-address"))).toContain("Give this to someone on another network: they type it in “To” and the tokens arrive here for you.");
        await press(one("copy-address"));
        expect(copied).toEqual(["alicedemo@open.example:8841"]);
        expect(words(one("copy-address"))).toBe("Copied");
        // Nothing connected: said, with the one way on.
        expect(words(one("networks-title"))).toBe("Connected networks (0)");
        expect(words(one("no-networks"))).toBe("No networks are connected yet. Connect the first one.");
        expect((one("connect-first") as HTMLAnchorElement).getAttribute("href")).toBe("/add");
        expect((one("add-network") as HTMLAnchorElement).getAttribute("href")).toBe("/add");
        expect(all("network-card")).toHaveLength(0);
        // One read, and nothing signed.
        expect(plugin.calls.map((call) => call.method)).toEqual(["networks"]);
    });

    it("NOBODY SIGNED IN: no address, one Sign in; the networks are shown all the same", async () => {
        const plugin = fresh("");
        plugin.networkRows = [closed];
        let asked = 0;
        await draw(<Portal plugin={plugin} signIn={() => asked++} host={HOST} />);
        expect(one("address")).toBeNull();
        expect(words(one("your-address"))).toBe("Sign inSign in to see your address, send, and see what arrived for you.");
        await press(one("portal-sign-in"));
        expect(asked).toBe(1);
        expect(all("network-card")).toHaveLength(1);
    });

    it("A CARD: a mark made from the name (no picture is fetched), the confirmed name, where this device reaches it, how it is secured in plain words, each token with what stands behind it, the transfers, Send and Details", async () => {
        const plugin = fresh("alicedemo");
        plugin.networkRows = [closed, proposed];
        await draw(<Portal plugin={plugin} signIn={() => {}} host={HOST} />);
        expect(words(one("networks-title"))).toBe("Connected networks (2)");
        const [card, waiting] = all("network-card");
        expect(words(one("network-mark", card))).toBe("C");
        expect(document.querySelectorAll("img")).toHaveLength(0);
        expect(words(one("network-name", card))).toBe("closed-net");
        expect(words(one("network-address", card))).toBe("Reached at closed.example:8843");
        expect(one("network-status", card)!.dataset.status).toBe("connected");
        expect(words(one("network-status", card))).toBe("Connected · secured by its block producersi");
        expect(all("network-token", card).map(words)).toEqual(["Sent there · PSI · 60.0000 held here", "Received here · bridge.closed.GOLD · 2.50 issued here"]);
        expect(words(one("network-transfers", card))).toBe("3 transfers sent there · 3 received");
        expect((one("card-send", card) as HTMLAnchorElement).getAttribute("href")).toBe("/send?to=%40closed.example%3A8843");
        expect((one("card-details", card) as HTMLAnchorElement).getAttribute("href")).toBe("/network/closed-net");
        // THE (i): what "secured by its block producers" means, on a press.
        expect(one("help-text", card)).toBeNull();
        await press(one("help", card));
        expect(words(one("help-text", card))).toBe("What this network accepts from it is signed by a large share of its block producers, and this network's own block producers accepted the connection.");
        // PROPOSED: no name yet, nothing crossed, NO Send; its page is addressed by its id, which is never shown.
        expect(words(one("network-name", waiting))).toBe("A network with no confirmed name yet");
        expect(words(one("network-status", waiting))).toBe("Proposed · waiting for this network's block producersi");
        expect(words(one("network-transfers", waiting))).toBe("No transfers yet");
        expect(one("card-send", waiting)).toBeNull();
        expect((one("card-details", waiting) as HTMLAnchorElement).getAttribute("href")).toBe(`/network/${THIRD}`);
        expect(words(waiting)).not.toContain(THIRD.slice(0, 8));
        // No word of the machinery anywhere on the page.
        expect(words(document.body)).not.toMatch(/\b(proof|channel|endorse|consensus|chain)\b/i);
    });

    it("two networks of one name: each card says so, and neither is addressed by the name", async () => {
        const plugin = fresh("alicedemo");
        plugin.networkRows = [{ ...closed, same_name: true }, { ...closed, chain: THIRD, same_name: true, provider: "other.example" }];
        await draw(<Portal plugin={plugin} signIn={() => {}} host={HOST} />);
        expect(all("same-name").map(words)).toEqual(Array(2).fill("Another network known here calls itself the same. Check the address before you send: a name alone does not tell them apart."));
        expect(all("card-details").map((link) => link.getAttribute("href"))).toEqual([`/network/${THERE}`, `/network/${THIRD}`]);
    });

    it("what could not be read is said, and nothing is made up", async () => {
        const plugin = fresh("alicedemo");
        plugin.refuse.networks = "the bridge service's answer has no data";
        await draw(<Portal plugin={plugin} signIn={() => {}} host={HOST} />);
        expect(words(one("networks-failed"))).toBe("The networks could not be read. Try again.");
        expect(one("no-networks")).toBeNull();
    });
});

describe("a network's own page", () => {
    it("everything its card has, and every token: direction, who issues it there, what stands behind it now, what moved, how many transfers, and today", async () => {
        const plugin = fresh("alicedemo");
        plugin.networkRows = [closed];
        await draw(<NetworkPage plugin={plugin} name="closed-net" />);
        expect(words(one("network-name"))).toBe("closed-net");
        expect(all("network-facts")[0].textContent).toContain("It confirmed its name on 2026-12-11.");
        expect(words(one("network-facts"))).toContain("This network has followed 2 changes of its block producers.");
        // WHEN THIS NETWORK LAST HEARD FROM IT (hidden where nothing is held).
        expect(words(one("last-update"))).toMatch(/^Last update from closed-net: .*2026.*\.$/);
        expect(lastUpdate({ name: "closed-net", provider: "", last_update: 1_797_000_600 }, (seconds) => `t${seconds}`)).toBe("Last update from closed-net: t1797000600.");
        expect(lastUpdate({ name: "", provider: "", last_update: 0 })).toBe("");
        const rows = all("token-row").map((row) => Array.from(row.children, words));
        expect(rows).toEqual([
            ["PSI", "Sent there", "issued on this network", "60.0000 held here", "155.0000 sent · 40.0000 received", "3 sent · 1 received"],
            ["bridge.closed.GOLD", "Received here", "@goldsmith (as GOLD)", "2.50 issued here", "0.00 sent · 2.50 receivedToday: 1.00 received", "0 sent · 2 received"],
        ]);
        expect((one("network-send") as HTMLAnchorElement).getAttribute("href")).toBe("/send?to=%40closed.example%3A8843");
        expect((one("back-home") as HTMLAnchorElement).getAttribute("href")).toBe("/");
    });
    it("a proposed one says what happens next; a name that is no network here is said so", async () => {
        const plugin = fresh("alicedemo");
        plugin.networkRows = [{ ...proposed, provider: DOMAIN }];
        await draw(<NetworkPage plugin={plugin} name={THIRD} />);
        expect(words(one("what-next"))).toBe(
            "What happens next: this network's block producers accept it. For tokens to move both ways, closed.example:8843 must also know this network, and its block producers accept that.",
        );
        expect(one("network-send")).toBeNull();
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        await draw(<NetworkPage plugin={plugin} name="nosuch" />);
        expect(words(one("network-none"))).toBe("There is no such network here.");
    });
});

/** The other network's window, played. */
const window_ = () => {
    let hear: ((from: unknown, origin: string, data: unknown) => void) | null = null;
    const made = {
        opened: [] as string[],
        posted: [] as { type: string; id: string }[],
        blocked: false,
        peer: { closed: false, postMessage: (message: unknown) => void made.posted.push(message as { type: string; id: string }) },
        windows: {
            open: (address: string) => (made.blocked ? null : (made.opened.push(address), made.peer)),
            onMessage: (heard: (from: unknown, origin: string, data: unknown) => void) => ((hear = heard), () => { hear = null; }),
        },
        say: async (data: unknown) => {
            await act(async () => hear?.(made.peer, `https://bridge.${DOMAIN}`, data));
            await settle();
        },
    };
    return made;
};
/** (Played: a network's claim is its id's bytes; its name's proof the name's letters.) */
const claimOf = (chain: string) => Uint8Array.from(chain.match(/../g)!, (pair) => parseInt(pair, 16));
const NAME_BYTES = Uint8Array.from([0x63, 0x6c, 0x6f, 0x73, 0x65, 0x64]);

describe("add a network", () => {
    const lookedUp = async (plugin: FakePlugin, framed = false) => {
        const win = window_();
        await draw(<AddNetwork plugin={plugin} windows={win.windows} signIn={() => {}} framed={framed} host={HOST} />);
        await type(one("add-domain"), DOMAIN);
        await press(one("look-up"));
        return win;
    };
    it("STEP 1: what is no address, and this network's own, are refused before anything opens", async () => {
        const plugin = fresh("alicedemo");
        const win = window_();
        await draw(<AddNetwork plugin={plugin} windows={win.windows} signIn={() => {}} framed={false} host={HOST} />);
        await type(one("add-domain"), "not an address");
        await press(one("look-up"));
        expect(words(one("add-said"))).toBe("That is not an address: a name such as example.org, with a port where it has one.");
        await type(one("add-domain"), "open.example:8841");
        await press(one("look-up"));
        expect(words(one("add-said"))).toBe("That is this network's own address.");
        expect(win.opened).toEqual([]);
        expect(plugin.calls.filter((call) => call.method !== "networks")).toEqual([]);
    });
    it("LOOK IT UP opens that network's bridge's window and asks which network it is; STEP 2 shows the address large, how it is secured and the three checks; CONNECT is one call, and what happens next is said with the way to finish there", async () => {
        const plugin = fresh("alicedemo");
        const win = await lookedUp(plugin);
        expect(win.opened).toEqual([`https://bridge.${DOMAIN}/check.html`]);
        expect(win.posted[0]).toMatchObject({ bridge: 1, type: "network" });
        expect(words(one("add-said"))).toBe(`Asking ${DOMAIN} which network it is. A window of ${DOMAIN} opens: leave it open.`);
        expect(one("add-step-2")).toBeNull();
        // The window says which network it is, with what this network's relay will check.
        await win.say({ bridge: 1, type: "offered", id: win.posted[0].id, chain: THERE, claim: claimOf(THERE), name: NAME_BYTES });
        expect(plugin.made("offered")).toHaveLength(1);
        expect(words(one("found-domain"))).toBe(DOMAIN);
        expect(all("found-facts")[0].textContent).toContain("Secured by a large share of its block producers");
        expect(words(one("found-facts"))).toContain("Its block producers have changed 2 times since it started.");
        expect(Array.from(one("found-checks")!.children, words)).toEqual([
            `You typed ${DOMAIN} yourself, or got it from someone you trust: anyone can run a network with a name close to one you know.`,
            "Connecting it moves nothing. Tokens move only when someone sends them, and only after this network's block producers accept the connection.",
            "You sign once here, and it uses a little of your account's resources.",
        ]);
        // Nothing was connected by looking.
        expect(plugin.made("connect")).toEqual([]);
        await press(one("connect"));
        // (At the plugin's door, and only there, the bytes are carried as text.)
        expect(plugin.made("connect")).toEqual([{ claim: THERE, name_proof: "636c6f736564", provider: DOMAIN }]);
        expect(words(one("connected-text"))).toBe("closed is now known to this network. It waits for this network's block producers to accept it; until then nothing can be sent to it or received from it.");
        expect((one("finish-there") as HTMLAnchorElement).getAttribute("href")).toBe(`https://bridge.${DOMAIN}/add?network=open.example%3A8841`);
        expect(words(one("finish-there"))).toBe(`Finish on ${DOMAIN} ›`);
        expect((one("see-it") as HTMLAnchorElement).getAttribute("href")).toBe("/");
        expect(words(document.body)).not.toMatch(/\b(proof|channel|endorse|consensus|chain)\b/i);
    });
    it("IN THE DOCK the page says to press Open in the dock's bar; a window not opened is said so", async () => {
        const plugin = fresh("alicedemo");
        await lookedUp(plugin, true);
        expect(words(one("add-said"))).toBe(`Press “Open” in the bar at the top to open ${DOMAIN}'s window. Asking ${DOMAIN} which network it is. A window of ${DOMAIN} opens: leave it open.`);
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const win = window_();
        win.blocked = true;
        await draw(<AddNetwork plugin={plugin} windows={win.windows} signIn={() => {}} framed={false} host={HOST} />);
        await type(one("add-domain"), DOMAIN);
        await press(one("look-up"));
        expect(words(one("add-said"))).toBe("Your browser blocked the window. Allow pop-ups for this page, then press again.");
    });
    it("a network already known is said so and is not connected again; an answer about another network than it claims is not taken; nobody signed in is asked to sign in", async () => {
        const plugin = fresh("alicedemo");
        plugin.networkRows = [closed];
        const win = await lookedUp(plugin);
        await win.say({ bridge: 1, type: "offered", id: win.posted[0].id, chain: THERE, claim: claimOf(THERE), name: new Uint8Array(0) });
        expect(words(one("found-known"))).toBe("This network is connected to it already, as closed-net.");
        expect(one("connect")).toBeNull();
        // Its id and what its claim is of do not agree: not taken.
        const other = fresh("alicedemo");
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const win2 = await lookedUp(other);
        await win2.say({ bridge: 1, type: "offered", id: win2.posted[0].id, chain: THIRD, claim: claimOf(THERE), name: new Uint8Array(0) });
        expect(words(one("add-said"))).toBe(`${DOMAIN} did not answer. Check the address; it must be a psibase network with the Bridge app.`);
        expect(one("add-step-2")).toBeNull();
        // Signed out: looked up all the same; to connect, sign in.
        const visitor = fresh("");
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const win3 = await lookedUp(visitor);
        await win3.say({ bridge: 1, type: "offered", id: win3.posted[0].id, chain: THERE, claim: claimOf(THERE), name: new Uint8Array(0) });
        expect(one("connect")).toBeNull();
        expect(words(one("add-sign-in")!.parentElement)).toBe("Sign inSign in to connect a network: you sign for it once.");
    });
    it("a relay app that cannot do this yet: said plainly", async () => {
        const plugin = fresh("alicedemo");
        plugin.refuse.connect = "plugin: relay has no method register_from";
        const win = await lookedUp(plugin);
        await win.say({ bridge: 1, type: "offered", id: win.posted[0].id, chain: THERE, claim: claimOf(THERE), name: new Uint8Array(0) });
        await press(one("connect"));
        expect(words(one("add-said"))).toBe("This network cannot connect another from a browser yet.");
        expect(one("add-done")).toBeNull();
    });
});

describe("the bridge's addresses", () => {
    const at = (path: string) => {
        const [pathname, search = ""] = path.split("?");
        return routeOf({ pathname, search: search ? `?${search}` : "" });
    };
    it("the front page, Send, History, a network, adding one; and every address given out before", () => {
        expect(at("/")).toEqual({ page: "home" });
        expect(at("/send")).toEqual({ page: "send" });
        expect(at("/history")).toEqual({ page: "history" });
        expect(at("/account")).toEqual({ page: "history" });
        expect(at("/receive?from=ab&n=1&body=AA")).toEqual({ page: "history" });
        expect(at("/network/closed-net")).toEqual({ page: "network", name: "closed-net" });
        expect(at("/add?network=closed.example%3A8843")).toEqual({ page: "add", domain: "closed.example:8843" });
        // As they were while `/` was the whole bridge: another app's link, and the wallet bringing the person back.
        expect(at("/?to=bob%40closed.example&token=PSI&amount=2")).toEqual({ page: "send" });
        expect(at("/?back=send")).toEqual({ page: "send" });
        expect(at("/?back=take-12")).toEqual({ page: "history" });
        expect(at("/nosuch")).toEqual({ page: "home" });
        expect(HERE).toHaveLength(64);
    });
    it("BACK FROM ANOTHER APP that had only the bridge's site to return to: the front page goes on to the page the person left, once, and only to one of the bridge's own", () => {
        const kept = new Map<string, string>();
        const storage = { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value), removeItem: (key: string) => void kept.delete(key) };
        expect(leftFor(storage)).toBeNull();
        leaving("/send", storage);
        expect(leftFor(storage)).toBe("/send");
        expect(leftFor(storage)).toBeNull();
        leaving("/history", storage);
        expect(leftFor(storage)).toBe("/history");
        // What is not one of its own two pages is never gone to.
        leaving("https://elsewhere.example/", storage);
        expect(leftFor(storage)).toBeNull();
        leaving("/add", storage);
        expect(leftFor(storage)).toBeNull();
    });
    it("the two messages of “which network are you”, and bytes as a message carries them", () => {
        const id = "0123456789abcdef01234567";
        expect(readMessage({ bridge: 1, type: "network", id })).toEqual({ bridge: 1, type: "network", id });
        expect(readMessage({ bridge: 1, type: "network", id, more: 1 })).toBeNull();
        const offered = { bridge: 1, type: "offered", id, chain: THERE, claim: Uint8Array.from([0, 1, 254]), name: new Uint8Array(0) };
        expect(readMessage(offered)).toEqual(offered);
        expect(readMessage({ ...offered, name: Uint8Array.from([99, 108]) })).toEqual({ ...offered, name: Uint8Array.from([99, 108]) });
        // BYTES, never text: a claim written as hex or base64 is not read; nor one of no bytes.
        expect(readMessage({ ...offered, claim: "0001fe" })).toBeNull();
        expect(readMessage({ ...offered, claim: new Uint8Array(0) })).toBeNull();
        expect(readMessage({ ...offered, name: "636c" })).toBeNull();
        expect(readMessage({ ...offered, chain: "zz" })).toBeNull();
        // THE ONE TEXT STEP is the plugin's door: there and back, the same bytes (the host answers in upper case).
        expect(toPlugin(Uint8Array.from([0, 1, 254, 255]))).toBe("0001feff");
        expect(Array.from(fromPlugin("0001FEFF"))).toEqual([0, 1, 254, 255]);
        expect(Array.from(fromPlugin(""))).toEqual([]);
        vi.restoreAllMocks();
    });
});
