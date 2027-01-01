// @vitest-environment happy-dom
//
// The page itself over the plugin mocked at its API: what each section
// draws from what the plugin answers, the one plugin call each button
// makes, and a refusal shown in red in its own words.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Windows } from "@/lib/other";
import { OWN_BALANCE as OWN, STATE } from "@/lib/plugin";
import { FakePlugin, HERE, PROOF, SAID, THERE, THIRD, deposit, linkOf, progress, waiting } from "@/test/fake-plugin";

import { App } from "./app";

// The account menu is the host's, not this app's.
vi.mock("@shared/components/account-menu", async () => {
    const { createElement } = await import("react");
    // (A mark where the shared menu would be mounted: its hooks are what a framed page must not run.)
    return { AccountMenu: () => createElement("i", { "data-testid": "account-menu" }) };
});
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: () => {} }) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let copied: string[] = [];

const settle = async () => {
    for (let i = 0; i < 30; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
/** Where the library was sent (the hops the page handed to `proceed`: the wallet's pages), in the order it was. */
let left: string[] = [];
/** What a framed page asked the dock to show: (app, path), in order. */
let opened: string[][] = [];
/** The page's own address in these tests: the bridge's host of a network. */
const ORIGIN = "https://bridge.chain-a.example";
/** The provider of the other chain in these tests, and its bridge's site. */
const PROVIDER = "chain-b.example";
const SITE = `https://bridge.${PROVIDER}`;
type Said = { type: string; id: string; [more: string]: unknown };
/** The windows the page opens, played: what it opened, what it posted there, and a way to speak as that window. */
const played = () => {
    let hear: ((from: unknown, origin: string, data: unknown) => void) | null = null;
    const peer = { closed: false, postMessage: (message: unknown, origin: string) => void made.posted.push([message as Said, origin]) };
    const made = {
        opened: [] as string[],
        posted: [] as [Said, string][],
        /** The browser opens no window. */
        blocked: false,
        peer,
        windows: {
            open: (address: string) => {
                if (made.blocked) return null;
                made.opened.push(address);
                peer.closed = false;
                return peer;
            },
            onMessage: (heard) => {
                hear = heard;
                return () => { hear = null; };
            },
        } as Windows,
        last: (type: string) => [...made.posted].reverse().find(([message]) => message.type === type),
        say: async (data: unknown, origin = SITE) => {
            await act(async () => hear?.(peer, origin, data));
            await settle();
        },
    };
    return made;
};
let win = played();
/** The other chain's window answers what it was last asked. */
const answer = async (ok = true, chain = THERE, origin = SITE) => {
    const asked = win.last("ask");
    expect(asked).toBeTruthy();
    await win.say({ bridge: 1, type: "heard", id: asked![0].id }, origin);
    await win.say({ bridge: 1, type: "answer", id: asked![0].id, ok, chain }, origin);
};
/** Send pressed; the other chain's window checked, and it says yes; for a provider not used before, "Send to it". */
const sendThrough = async (chain = THERE) => {
    await submit(section("send"));
    // (A network sent to before is asked by the Send press itself; one not sent to before, on Continue.)
    if (one("check-button")) await press(one("check-button"));
    await answer(true, chain);
    if (one("send-to-it")) await press(one("send-to-it"));
};
/** Draws the page: as the top window, or (`framed`) as a frame of the home page. */
const show = async (plugin: FakePlugin, address = "/", framed = false) => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${ORIGIN}${address}`);
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    // (Where the page hands a need back to the library, the hop is where the library would go.)
    plugin.proceeded = left;
    await act(async () => root!.render(<App plugin={plugin} framed={framed} windows={win.windows} pause={() => Promise.resolve()} openApp={(app, path) => opened.push([app, path])} />));
    await settle();
};
const again = async () => {
    await act(async () => root?.unmount());
    root = null;
    document.body.innerHTML = "";
};
/** What a person reads: the text of each element, a space between two, spaces as one space. */
const words = (el: Element | null = document.body) =>
    (el?.innerHTML ?? "")
        .replace(/<[^>]*>/g, " ")
        .replace(/&quot;/g, '"')
        .replace(/&#x27;|&#39;/g, "'")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&amp;/g, "&")
        .replace(/\s+/g, " ")
        .trim();
const section = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const all = (testid: string, within: Element | null = document.body) => Array.from(within?.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`) ?? []);
const one = (testid: string, within: Element | null = document.body) => within?.querySelector<HTMLElement>(`[data-testid="${testid}"]`) ?? null;
const press = async (el: Element | null | undefined) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settle();
};
const type = async (input: Element | null, value: string) => {
    expect(input).toBeTruthy();
    await act(async () => {
        const set = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")!.set!;
        set.call(input, value);
        input!.dispatchEvent(new Event("input", { bubbles: true }));
    });
};
const submit = async (within: Element | null) => {
    const form = within?.querySelector("form");
    expect(form).toBeTruthy();
    await act(async () => { form!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true })); });
    await settle();
};
/** The sentences said after a press, with whether each is a refusal. */
const notes = (within: Element | null = document.body) =>
    all("note", within).map((note) => [words(note.querySelector("p")), note.dataset.bad === "true"] as const);
const red = (within: Element | null = document.body) => Array.from(within?.querySelectorAll<HTMLElement>('[role="alert"]') ?? [], (el) => words(el));

/** So many deposits, of tokens 1000, 1001, …: more than one answer holds where a test asks for more than 100. */
const deposits = (n: number) => Array.from({ length: n }, (_, i) => deposit(1000 + i, "1.00", `t${i}`));
/** What the page asked a list to go on after: one for each answer asked for that was not the list's first. */
const askedAfter = (plugin: FakePlugin, method: "deposits" | "holdings") =>
    plugin
        .made(method)
        .map((args) => (args.page as { after: string | null }).after)
        .filter((after) => after !== null);

/** Somebody with something in every section. */
const full = (user = "bob") => {
    const plugin = new FakePlugin(user);
    plugin.deposits = [deposit(12, "2.00", "cfe")];
    plugin.waitingRows = [waiting(42, STATE.ready), waiting(40, STATE.expired, { amount: "4.00", token_name: "tea" })];
    plugin.sentRows = [progress(0, STATE.sent), progress(1, STATE.canTakeBack)];
    plugin.held = {
        wrapped: [{ token: 12, token_name: "cfe", home_chain: THERE, home_token: 7 }],
        locked: [{ token: 7, token_name: "cfe", chain: THERE, amount: "1240.00", units: 124000 }],
    };
    plugin.providers[THERE] = "chain-b.example";
    return plugin;
};

beforeEach(() => {
    document.body.innerHTML = "";
    copied = [];
    left = [];
    opened = [];
    win = played();
    window.sessionStorage.clear();
    Object.defineProperty(globalThis.navigator, "clipboard", {
        configurable: true,
        value: { writeText: async (text: string) => { copied.push(text); } },
    });
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
});

describe("the page", () => {
    it("shows the sections in the order a person needs them", async () => {
        await show(full());
        // (A title may carry an (i): what takes explaining is behind it.)
        expect(Array.from(document.querySelectorAll("h2"), (h) => words(h).replace(/ i$/, ""))).toEqual([
            "Send to another network",
            "Arrived for you",
            "Tokens",
            "Sent",
            "Open a transfer by its link",
            "Other networks",
            "Tokens from other networks",
            "Held here for other networks",
        ]);
        expect(words(one("whoami"))).toBe("bob");
    });

    it("draws each section from what the plugin answers", async () => {
        await show(full());
        expect(words(one("deposit"))).toBe("2.00 cfe Take into balance");
        const rows = all("waiting-row");
        expect(rows.map((row) => [row.dataset.seq, row.dataset.state])).toEqual([["42", "ready"], ["40", "expired"]]);
        expect(words(rows[0])).toContain("10.00 cfe for bob");
        expect(words(rows[0])).toContain("number 42, from name not confirmed yet · chain-b.example");
        expect(words(one("waiting-note", rows[0]))).toBe("Ready to receive.");
        expect(words(one("waiting-note", rows[1]))).toBe("Too late: it was not received in time. Cancel it here, and its sender can take it back.");
        const sent = all("sent-row");
        expect(words(sent[0])).toContain("10.00 cfe to bob");
        expect(words(sent[0])).toContain("number 0, to name not confirmed yet · chain-b.example");
        expect(all("chain-row").map((row) => row.dataset.chain)).toEqual([THERE]);
        expect(words(one("wrapped-row"))).toContain("cfe token 7 at home. Home: name not confirmed yet · chain-b.example");
        expect(words(one("locked-row"))).toContain("1240.00 cfe For name not confirmed yet · chain-b.example");
    });

    it("reads everything again when the plugin says something changed", async () => {
        const plugin = full();
        await show(plugin);
        expect(all("deposit")).toHaveLength(1);
        plugin.deposits.push(deposit(8, "7.00", "tea"));
        plugin.changed();
        await settle();
        expect(all("deposit").map((row) => words(row.querySelector("p")))).toEqual(["2.00 cfe", "7.00 tea"]);
    });

    it("shows the first part of a long list, and asks for the next part only when Show more is pressed", async () => {
        const plugin = full();
        // More of each list than one answer holds (100 rows).
        plugin.deposits = deposits(101);
        plugin.held.wrapped = Array.from({ length: 101 }, (_, i) => ({ token: 1000 + i, token_name: `t${i}`, home_chain: THERE, home_token: i + 1 }));
        const further = (method: "deposits" | "holdings") => askedAfter(plugin, method);
        const tokens = (testid: string) => all(testid).map((row) => row.dataset.token);
        await show(plugin);
        // Loaded: the first part of each list, a button under each, and nothing further asked for.
        expect(all("deposit")).toHaveLength(100);
        expect(all("wrapped-row")).toHaveLength(100);
        expect(words(one("more-deposits"))).toBe("Show more");
        expect(words(one("more-wrapped"))).toBe("Show more");
        expect(further("deposits")).toEqual([]);
        expect(further("holdings")).toEqual([]);
        // One press: one call, for what follows the last row shown; its rows go under those shown.
        await press(one("more-deposits"));
        expect(further("deposits")).toEqual(["C99"]);
        expect(tokens("deposit")).toEqual(plugin.deposits.map((row) => String(row.token)));
        // That was the end of that list: nothing more to ask for. The other list was not asked.
        expect(one("more-deposits")).toBeNull();
        expect(further("holdings")).toEqual([]);
        expect(all("wrapped-row")).toHaveLength(100);
        await press(one("more-wrapped"));
        expect(further("holdings")).toEqual(["C99"]);
        expect(tokens("wrapped-row")).toEqual(plugin.held.wrapped.map((row) => String(row.token)));
        expect(one("more-wrapped")).toBeNull();
        // What is held here for other networks came with the first answer, and is still shown.
        expect(all("locked-row")).toHaveLength(1);
        // Something changed: each list is read again from its start, and no further.
        plugin.changed();
        await settle();
        expect(all("deposit")).toHaveLength(100);
        expect(one("more-deposits")).toBeTruthy();
        expect(further("deposits")).toEqual(["C99"]);
    });

    it("while the next part is fetched the button says so and cannot be pressed again", async () => {
        const plugin = full();
        plugin.deposits = deposits(101);
        await show(plugin);
        // The plugin's answer to the press is held back.
        let answer = () => {};
        plugin.waitFor.deposits = new Promise<void>((done) => {
            answer = done;
        });
        await press(one("more-deposits"));
        const button = one("more-deposits") as HTMLButtonElement;
        expect(words(button)).toBe("Loading…");
        expect(button.disabled).toBe(true);
        // A second press asks nothing more; one press, one call.
        await act(async () => { button.click(); });
        await settle();
        expect(askedAfter(plugin, "deposits")).toEqual(["C99"]);
        expect(all("deposit")).toHaveLength(100);
        // The answer comes: its row is under those shown, and the list has ended.
        delete plugin.waitFor.deposits;
        await act(async () => { answer(); });
        await settle();
        expect(all("deposit")).toHaveLength(101);
        expect(one("more-deposits")).toBeNull();
    });

    it("after a read while a press is out the button can be pressed at once, and what the abandoned call answers is dropped", async () => {
        const plugin = full();
        plugin.deposits = deposits(201);
        await show(plugin);
        // A press whose answer is held back; before it comes something changes, and the list is read again.
        let first = () => {};
        plugin.waitFor.deposits = new Promise<void>((done) => {
            first = done;
        });
        await press(one("more-deposits"));
        expect(words(one("more-deposits"))).toBe("Loading…");
        delete plugin.waitFor.deposits;
        plugin.changed();
        await settle();
        // The list from its start, and its button as before any press: the call that is out is abandoned.
        expect(all("deposit")).toHaveLength(100);
        expect(words(one("more-deposits"))).toBe("Show more");
        expect((one("more-deposits") as HTMLButtonElement).disabled).toBe(false);
        // Pressed at once: a call of its own (held back too).
        let second = () => {};
        plugin.waitFor.deposits = new Promise<void>((done) => {
            second = done;
        });
        await press(one("more-deposits"));
        delete plugin.waitFor.deposits;
        expect(askedAfter(plugin, "deposits")).toEqual(["C99", "C99"]);
        expect(words(one("more-deposits"))).toBe("Loading…");
        // THE ABANDONED CALL ANSWERS: none of its rows is shown, and the press that is out is still out.
        await act(async () => { first(); });
        await settle();
        expect(all("deposit")).toHaveLength(100);
        expect(words(one("more-deposits"))).toBe("Loading…");
        expect((one("more-deposits") as HTMLButtonElement).disabled).toBe(true);
        // The answer to the press that is out: its rows once, under those shown; the list still goes on.
        await act(async () => { second(); });
        await settle();
        expect(all("deposit").map((row) => row.dataset.token)).toEqual(plugin.deposits.slice(0, 200).map((row) => String(row.token)));
        expect(words(one("more-deposits"))).toBe("Show more");
        expect((one("more-deposits") as HTMLButtonElement).disabled).toBe(false);
    });

    it("says nothing of an abandoned call that fails, or that never comes back", async () => {
        const plugin = full();
        plugin.deposits = deposits(201);
        await show(plugin);
        // A press whose answer is held back, and a read before it comes.
        let late = () => {};
        plugin.waitFor.deposits = new Promise<void>((done) => {
            late = done;
        });
        await press(one("more-deposits"));
        delete plugin.waitFor.deposits;
        plugin.changed();
        await settle();
        // The call has not come back, and the button is not left at "Loading…".
        expect(words(one("more-deposits"))).toBe("Show more");
        expect((one("more-deposits") as HTMLButtonElement).disabled).toBe(false);
        // It comes back refused: nothing is said of it, and the button stays as it is.
        plugin.refuse.deposits = "host: the bridge cannot be reached right now";
        await act(async () => { late(); });
        await settle();
        delete plugin.refuse.deposits;
        expect(one("more-deposits-failed")).toBeNull();
        expect(one("failure")).toBeNull();
        expect(all("deposit")).toHaveLength(100);
        expect(words(one("more-deposits"))).toBe("Show more");
        expect((one("more-deposits") as HTMLButtonElement).disabled).toBe(false);
    });

    it("says beside the button why a press failed, not at the top of the page, and the next press that works takes it away", async () => {
        const plugin = full();
        plugin.deposits = deposits(201);
        await show(plugin);
        plugin.refuse.deposits = "host: the bridge cannot be reached right now";
        await press(one("more-deposits"));
        // Its sentence, in the section of that list, by the button; the page's own line of failure has nothing.
        expect(words(one("more-deposits-failed", section("received")))).toBe("Could not load more: the bridge cannot be reached right now.");
        expect(one("failure")).toBeNull();
        // Nothing was added, and the button can be pressed again.
        expect(all("deposit")).toHaveLength(100);
        expect(words(one("more-deposits"))).toBe("Show more");
        expect((one("more-deposits") as HTMLButtonElement).disabled).toBe(false);
        // A press that works: its rows, and the sentence is gone (the list still goes on).
        delete plugin.refuse.deposits;
        await press(one("more-deposits"));
        expect(all("deposit")).toHaveLength(200);
        expect(one("more-deposits")).toBeTruthy();
        expect(one("more-deposits-failed")).toBeNull();
    });

    it("says under the list that a press brought nothing yet where more may follow", async () => {
        const plugin = full();
        plugin.deposits = deposits(201);
        // After the first hundred the chain looks at tokens he has nothing of, and stops: an answer with no row that says more follow.
        plugin.emptyAt.deposits = [100];
        await show(plugin);
        expect(one("more-deposits-none")).toBeNull();
        await press(one("more-deposits"));
        // (Rows ARE shown: not "None … so far".)
        expect(words(one("more-deposits-none", section("received")))).toBe("No more among the tokens looked at just now. There may be more than these 100: press Show more again.");
        expect(all("deposit")).toHaveLength(100);
        expect(words(one("more-deposits"))).toBe("Show more");
        // Pressed again: it goes on from where that answer stopped; rows come, and the line is gone (the list still goes on).
        await press(one("more-deposits"));
        expect(askedAfter(plugin, "deposits")).toEqual(["C99", "C99x"]);
        expect(all("deposit")).toHaveLength(200);
        expect(one("more-deposits")).toBeTruthy();
        expect(one("more-deposits-none")).toBeNull();
    });

    it("while a press is out, “Loading…” stands in the place of the sentence above the button", async () => {
        const plugin = full();
        // Twice the chain looks at tokens with nothing and stops, before it comes to the one row of the list:
        // two answers with no row that say more follow.
        plugin.deposits = deposits(1);
        plugin.emptyAt.deposits = [0, 0];
        await show(plugin);
        // No row: the sentence above the button says to press it.
        expect(words(one("more-deposits-none", section("received")))).toBe("None among the tokens looked at so far. There may be more: press Show more.");
        // The plugin's answer to the press is held back.
        let first = () => {};
        plugin.waitFor.deposits = new Promise<void>((done) => {
            first = done;
        });
        await press(one("more-deposits"));
        delete plugin.waitFor.deposits;
        // THE PRESS IS OUT: the button cannot be pressed, and no sentence says to press it.
        expect((one("more-deposits") as HTMLButtonElement).disabled).toBe(true);
        expect(words(one("more-deposits-none", section("received")))).toBe("Loading…");
        expect(words(section("received"))).not.toContain("press Show more");
        // Its answer comes, again with no row: the sentence is there again, and says to press again.
        await act(async () => { first(); });
        await settle();
        expect(askedAfter(plugin, "deposits")).toEqual(["C-1x"]);
        expect(words(one("more-deposits-none", section("received")))).toBe("None among the tokens looked at so far. There may be more: press Show more again.");
        expect((one("more-deposits") as HTMLButtonElement).disabled).toBe(false);
        // The next press is out: "Loading…" in the place of that sentence too.
        let second = () => {};
        plugin.waitFor.deposits = new Promise<void>((done) => {
            second = done;
        });
        await press(one("more-deposits"));
        delete plugin.waitFor.deposits;
        expect(words(one("more-deposits-none", section("received")))).toBe("Loading…");
        expect(words(section("received"))).not.toContain("press Show more");
        // It brings the row: the list has ended, and nothing more is said.
        await act(async () => { second(); });
        await settle();
        expect(all("deposit")).toHaveLength(1);
        expect(one("more-deposits")).toBeNull();
        expect(one("more-deposits-none")).toBeNull();
    });

    it("where the first part of a list has no row and more may follow, says so above the button, and after a press that brought none says to press again", async () => {
        const plugin = full();
        // Twice the chain looks at tokens with nothing and stops, before it comes to the one row of each list:
        // two answers with no row that say more follow.
        plugin.deposits = deposits(1);
        plugin.emptyAt.deposits = [0, 0];
        plugin.emptyAt.wrapped = [0, 0];
        await show(plugin);
        // Read: no row, and the button does not stand alone. Not "Nothing.": more may follow.
        expect(all("deposit")).toHaveLength(0);
        expect(words(one("more-deposits-none", section("received")))).toBe("None among the tokens looked at so far. There may be more: press Show more.");
        expect(words(one("more-deposits"))).toBe("Show more");
        expect(words(section("received"))).not.toContain("Nothing.");
        expect(askedAfter(plugin, "deposits")).toEqual([]);
        // A press that again brought none: the sentence says to press again.
        await press(one("more-deposits"));
        expect(askedAfter(plugin, "deposits")).toEqual(["C-1x"]);
        expect(all("deposit")).toHaveLength(0);
        expect(words(one("more-deposits-none", section("received")))).toBe("None among the tokens looked at so far. There may be more: press Show more again.");
        // The next press brings the row; the list has ended, and nothing more is said.
        await press(one("more-deposits"));
        expect(askedAfter(plugin, "deposits")).toEqual(["C-1x", "C-1xx"]);
        expect(all("deposit")).toHaveLength(1);
        expect(one("more-deposits")).toBeNull();
        expect(one("more-deposits-none")).toBeNull();
        // The tokens of other networks the same: not "None: no token…" while more may follow.
        expect(all("wrapped-row")).toHaveLength(0);
        expect(words(one("more-wrapped-none", section("wrapped")))).toBe("None among the tokens looked at so far. There may be more: press Show more.");
        expect(words(section("wrapped"))).not.toContain("None: no token");
        await press(one("more-wrapped"));
        expect(words(one("more-wrapped-none", section("wrapped")))).toBe("None among the tokens looked at so far. There may be more: press Show more again.");
        await press(one("more-wrapped"));
        expect(askedAfter(plugin, "holdings")).toEqual(["C-1x", "C-1xx"]);
        expect(all("wrapped-row")).toHaveLength(1);
        expect(one("more-wrapped")).toBeNull();
    });

    it("signed out, shows what anybody may see and says to sign in", async () => {
        const plugin = full("");
        await show(plugin);
        expect(words(one("signed-out"))).toBe("Sign in Sign in to send, and to see what arrived for you.");
        expect(one("header-sign-in")).toBeTruthy();
        // The account's own sections are not there; what is here for anybody is.
        expect(section("received")).toBeNull();
        expect(section("send")).toBeNull();
        expect(section("sent")).toBeNull();
        expect(words(one("wrapped-row"))).toContain("cfe");
        expect(one("send-back")).toBeNull();
        expect(words(section("waiting"))).toContain("No transfer is waiting to be opened. Paste a transfer's link to open one.");
        // Nothing of an account's own was asked for.
        expect(plugin.made("sent")).toHaveLength(0);
        expect(plugin.made("deposits")).toHaveLength(0);
    });

    it("says why nothing could be read, in the plugin's words", async () => {
        const plugin = full();
        plugin.refuse.holdings = "host: the bridge cannot be reached right now";
        await show(plugin);
        expect(words(one("failure"))).toBe("the bridge cannot be reached right now");
    });
});

describe("received, not yet in your balance", () => {
    it("takes a token into the balance with one call", async () => {
        const plugin = full();
        await show(plugin);
        await press(one("take"));
        expect(plugin.acts()).toEqual([{ method: "take", args: { token: 12 } }]);
        expect(notes(section("received"))).toEqual([["2.00 cfe is in your balance.", false]]);
        expect(words(section("received"))).toContain("Nothing.");
    });
    it("shows a refusal in red, in its own words", async () => {
        const plugin = full();
        plugin.refuse.take = "chain: the receiver rejects this token";
        await show(plugin);
        await press(one("take"));
        expect(notes(section("received"))).toEqual([["the receiver rejects this token", true]]);
        expect(red(section("received"))).toEqual(["the receiver rejects this token"]);
        expect(all("deposit")).toHaveLength(1);
    });
});

describe("waiting for you", () => {
    it("receives a ready transfer by its chain and number, with the link the plugin kept", async () => {
        const plugin = full();
        await show(plugin);
        const row = all("waiting-row")[0];
        expect(one("void", row)).toBeNull();
        await press(one("receive", row));
        expect(plugin.acts()).toEqual([{ method: "receive", args: { from_chain: THERE, seq: 42, body: "" } }]);
        expect(all("waiting-row").map((r) => r.dataset.seq)).toEqual(["40"]);
        // Its row is gone: what became of it is said under the list.
        expect(notes(section("waiting"))).toEqual([["Received: 10.00 cfe is in your balance.", false]]);
    });
    it("voids an expired one, and says what happens next", async () => {
        const plugin = full();
        await show(plugin);
        const row = all("waiting-row")[1];
        expect(one("receive", row)).toBeNull();
        await press(one("void", row));
        expect(plugin.acts()).toEqual([{ method: "void", args: { from_chain: THERE, seq: 40 } }]);
        const after = all("waiting-row")[1];
        expect(notes(after)).toEqual([["Cancelled. The network it came from is told, and its sender can then take it back there.", false]]);
        expect(words(one("waiting-note", after))).toBe("Cancelled: it was not received in time. Its sender takes it back.");
    });
    it("forgets one", async () => {
        const plugin = full();
        await show(plugin);
        await press(one("forget", all("waiting-row")[0]));
        expect(plugin.acts()).toEqual([{ method: "forget_link", args: { from_chain: THERE, seq: 42 } }]);
        expect(notes(section("waiting"))).toEqual([["That transfer is no longer listed here. It can still be received with its link.", false]]);
        expect(all("waiting-row")).toHaveLength(1);
    });
    it("shows a refused receive in red under its row, in its own words, and the row stays", async () => {
        const plugin = full();
        await show(plugin);
        for (const [refusal, shown] of [
            ["This link is not that transfer's: it may be the link of another transfer.", "This link is not that transfer's: it may be the link of another transfer."],
            ["The bridge would refuse it: the token's issuer has frozen it.", "The bridge would refuse it: the token's issuer has frozen it."],
            ["declined: you did not approve the transaction", "you did not approve the transaction"],
            ["no-provider: no provider of chain bbbbbbbb is entered: enter the host of a network that runs it", "no-provider: no provider of chain bbbbbbbb is entered: enter the host of a network that runs it"],
        ]) {
            plugin.refuse.receive = refusal;
            await press(one("receive", all("waiting-row")[0]));
            expect(notes(all("waiting-row")[0])).toEqual([[shown, true]]);
            expect(one("allow-help")).toBeNull();
        }
        expect(all("waiting-row")).toHaveLength(2);
    });
    it("says what a link says, what it does not, and what the bridge would refuse", async () => {
        const plugin = new FakePlugin("bob");
        plugin.waitingRows = [
            waiting(1, STATE.ready, { refused: "its receiver is not an account here" }),
            waiting(2, STATE.ready, { has_body: false, receiver: "", amount: "", token_name: "" }),
            waiting(3, STATE.ready, { receiver: "" }),
            waiting(4, STATE.notReceived),
            waiting(5, STATE.unknown, { problem: "no-provider: none is entered" }),
            waiting(6, STATE.received),
            waiting(7, STATE.lost),
        ];
        await show(plugin);
        const rows = all("waiting-row");
        expect(words(one("waiting-note", rows[0]))).toBe("The bridge would refuse it: its receiver is not an account here.");
        expect(words(rows[1])).toContain("This link is incomplete: it does not say what the transfer is, so it cannot be received from here.");
        expect(words(rows[2])).toContain("Not a transfer: that network's word that a transfer sent from here did not arrive in time.");
        expect(words(one("waiting-note", rows[3]))).toBe("Not received here yet.");
        expect(words(one("waiting-note", rows[4]))).toBe("Not known: no-provider: none is entered");
        // What can no longer be received offers no Receive; every row can be forgotten.
        expect(rows.map((row) => !!one("receive", row))).toEqual([true, true, true, true, true, false, false]);
        expect(rows.every((row) => !!one("forget", row))).toBe(true);
    });
});

describe("a link", () => {
    const link = `https://bridge.chain-a.example/receive?from=${THERE}&n=9&body=${SAID}`;
    it("pasted and opened is kept with what it says, by one call", async () => {
        const plugin = new FakePlugin("bob");
        await show(plugin);
        await type(one("link-field"), link);
        await submit(section("waiting"));
        expect(plugin.acts()).toEqual([{ method: "add_link", args: { from_chain: THERE, seq: 9, body: SAID } }]);
        expect(all("waiting-row").map((row) => row.dataset.seq)).toEqual(["9"]);
        expect((one("link-field") as HTMLInputElement).value).toBe("");
        expect(notes(section("waiting"))).toEqual([]);
    });
    it("that is no link is said in red, and the plugin is not asked", async () => {
        const plugin = new FakePlugin("bob");
        await show(plugin);
        await type(one("link-field"), "the link bob sent me");
        await submit(section("waiting"));
        expect(plugin.acts()).toEqual([]);
        expect(notes(section("waiting"))).toEqual([["That is not a transfer's link. Paste the whole link the sender gave you.", true]]);
        expect((one("link-field") as HTMLInputElement).value).toBe("the link bob sent me");
    });
    it("that the plugin refuses is said in the plugin's words", async () => {
        const plugin = new FakePlugin("bob");
        plugin.refuse.add_link = "a chain is named by its id: 64 hex digits";
        await show(plugin);
        await type(one("link-field"), "/receive?from=bbbb&n=1");
        await submit(section("waiting"));
        expect(plugin.acts()).toEqual([{ method: "add_link", args: { from_chain: "bbbb", seq: 1, body: "" } }]);
        expect(notes(section("waiting"))).toEqual([["a chain is named by its id: 64 hex digits", true]]);
    });
    it("opened with nobody signed in is shown, not kept; forgetting it asks nothing", async () => {
        const plugin = new FakePlugin("");
        await show(plugin);
        await type(one("link-field"), link);
        await submit(section("waiting"));
        expect(plugin.acts()).toEqual([{ method: "transfer", args: { from_chain: THERE, seq: 9, body: SAID } }]);
        expect(all("waiting-row").map((row) => row.dataset.seq)).toEqual(["9"]);
        expect(words(all("waiting-row")[0])).toContain("10.00 cfe for bob");
        expect(notes(section("waiting"))).toEqual([["Sign in to keep it in this list, and to receive it.", false]]);
        await press(one("forget"));
        expect(plugin.acts()).toHaveLength(1);
        expect(all("waiting-row")).toHaveLength(0);
    });
    // THE FAULT: a link that opened the page, signed in, was kept (`add_link`) on load, with no press.
    it("that opens the page, signed in, is SHOWN and not kept: nothing is kept until “Keep this transfer” is pressed, and then the address is the page's own again", async () => {
        const plugin = new FakePlugin("bob");
        await show(plugin, `/receive?from=${THERE}&n=9&body=${SAID}`);
        expect(plugin.made("add_link")).toEqual([]);
        expect(plugin.acts()).toEqual([{ method: "transfer", args: { from_chain: THERE, seq: 9, body: SAID } }]);
        expect(all("waiting-row").map((row) => row.dataset.seq)).toEqual(["9"]);
        expect(words(all("waiting-row")[0])).toContain("10.00 cfe for bob");
        expect(notes(section("waiting"))).toEqual([["A link brought you this transfer. It is not in your list yet.", false]]);
        // Shown, not kept: it cannot be received yet, and the address is still the link's.
        expect(one("receive", all("waiting-row")[0])).toBeNull();
        expect(window.location.pathname).toBe("/receive");
        expect(words(one("keep-link"))).toBe("Keep this transfer");
        await press(one("keep-link"));
        expect(plugin.made("add_link")).toEqual([{ from_chain: THERE, seq: 9, body: SAID }]);
        expect(one("keep-link")).toBeNull();
        expect(all("waiting-row").map((row) => row.dataset.seq)).toEqual(["9"]);
        expect(notes(section("waiting"))).toEqual([]);
        expect(window.location.pathname + window.location.search).toBe("/send");
    });
    it("that opens the page, signed in, and is forgotten instead: nothing was ever kept", async () => {
        const plugin = new FakePlugin("bob");
        await show(plugin, `/receive?from=${THERE}&n=9&body=${SAID}`);
        await press(one("forget", all("waiting-row")[0]));
        expect(plugin.acts().map((call) => call.method)).toEqual(["transfer"]);
        expect(all("waiting-row")).toHaveLength(0);
        expect(one("keep-link")).toBeNull();
    });
    it("that opens the page, signed out, is shown and not kept", async () => {
        const plugin = new FakePlugin("");
        await show(plugin, `/receive?from=${THERE}&n=9&body=${SAID}`);
        expect(plugin.acts()).toEqual([{ method: "transfer", args: { from_chain: THERE, seq: 9, body: SAID } }]);
        expect(all("waiting-row")).toHaveLength(1);
        expect(notes(section("waiting"))).toEqual([["Sign in to keep it in this list, and to receive it.", false]]);
        expect(window.location.pathname).toBe("/receive");
    });
    it("is not looked for in any other address", async () => {
        const plugin = new FakePlugin("bob");
        await show(plugin, `/?from=${THERE}&n=9`);
        expect(plugin.acts()).toEqual([]);
    });
});

describe("after a no to seeing the balances", () => {
    const refusedOnce = async (framed: boolean) => {
        const plugin = new FakePlugin("alice");
        plugin.granted = false;
        plugin.answer = "refused";
        await show(plugin, "/", framed);
        await press(one("ask-balances"));
        return plugin;
    };
    it("says how to change it, by the wallet's own screen, with a link there; the button now reads “Ask again”", async () => {
        await refusedOnce(false);
        expect(words(one("said-no"))).toBe(
            "You said no to this. To allow it, open Wallet, Settings, and under “Apps that can read your balances” press Forget next to bridge. Then ask again here. Open Wallet's Settings",
        );
        // ON ITS OWN HOST a plain link to the wallet's Settings on this network.
        const link = one("wallet-settings") as HTMLAnchorElement;
        expect(link.getAttribute("href")).toBe("https://tokens.chain-a.example/settings");
        expect(words(one("ask-balances"))).toBe("Ask again");
        expect(opened).toEqual([]);
    });
    it("IN THE DOCK the link asks the dock for the wallet's Settings and nothing navigates; allowed after that, the line is gone", async () => {
        const plugin = await refusedOnce(true);
        await press(one("wallet-settings"));
        expect(opened).toEqual([["tokens", "/settings"]]);
        // The person had the wallet forget it and asks again: granted.
        plugin.answer = "granted";
        await press(one("ask-balances"));
        expect(one("said-no")).toBeNull();
        expect(one("balances-not-seen")).toBeNull();
    });
    it("before any answer there is no such line", async () => {
        const plugin = new FakePlugin("alice");
        plugin.granted = false;
        await show(plugin);
        expect(one("said-no")).toBeNull();
        expect(words(one("ask-balances"))).toBe("Choose from my tokens");
    });
});

describe("another app's link names the token by its name", () => {
    it("with the balances seen, the token handed over by its name is the one chosen in the list", async () => {
        const plugin = new FakePlugin("alice");
        plugin.tokens = [
            { token: 7, token_name: "cfe", balance: "100.00", can_send: true, why: "", home_chain: "" },
            { token: 8, token_name: "tea", balance: "3.00", can_send: true, why: "", home_chain: "" },
        ];
        await show(plugin, "/?to=bob%40chain-b.example&token=cfe&amount=2");
        const chosenOnes = all("token-choice", section("send")).filter((row) => (row.querySelector("input") as HTMLInputElement).checked);
        expect(chosenOnes.map((row) => row.dataset.token)).toEqual(["7"]);
        expect((one("send-amount") as HTMLInputElement).value).toBe("2");
    });
});

describe("the Token Bridge's front page", () => {
    const fill = async () => {
        await type(one("send-token"), "cfe");
        await type(one("send-amount"), "10");
        await type(one("send-to"), `bob@${PROVIDER}`);
    };
    const withNetworks = () => {
        const plugin = new FakePlugin("alice");
        const token = { token: 7, token_name: "cfe", received_here: false, home_name: "", home_issuer: "", standing: "60.00", sent: "3", sent_amount: "155.00", received: "1", received_amount: "40.00", returned: "0", returned_amount: "0.00", sent_today: "0", sent_amount_today: "0.00", received_today: "0", received_amount_today: "0.00" };
        plugin.networkRows = [
            { chain: THERE, name: "closed-net", name_time: 1, same_name: false, provider: PROVIDER, status: "connected", logo: "ab".repeat(20), display_name: "", changes: 0, last_update: 0, tokens: [token, { ...token, token: 12, token_name: "bridge.closed-tea", received_here: true, standing: "2.50", sent: "0", received: "2", received_amount: "2.50" }], sent: "3", received: "3" },
            { chain: THIRD, name: "", name_time: 0, same_name: false, provider: "", status: "proposed", logo: "", display_name: "", changes: 0, last_update: 0, tokens: [], sent: "0", received: "0" },
        ];
        return plugin;
    };
    it("is called Token Bridge; the person's address is a chip with Copy; the networks are ONE line, read from the relay app, with the way to manage them there", async () => {
        const copied: string[] = [];
        Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: (text: string) => (copied.push(text), Promise.resolve()) } });
        await show(withNetworks());
        expect(words(one("to-front"))).toBe("Token Bridge");
        expect(words(one("address"))).toBe("alice@chain-a.example");
        await press(one("copy-address"));
        expect(copied).toEqual(["alice@chain-a.example"]);
        // Only a network that can be used is offered; nothing is said of one that cannot yet.
        expect(all("send-to-network").map(words)).toEqual(["C closed-net"]);
        expect(words(one("send-to-line"))).toBe("You can send to C closed-net Manage networks ›");
        const manage = one("manage-networks") as HTMLAnchorElement;
        expect(manage.getAttribute("href")).toBe("https://relay.chain-a.example/");
        // No card of a network, no word of how a network is secured: that is the relay app's page.
        expect(one("network-card")).toBeNull();
        expect(words(document.body)).not.toMatch(/block producers|Proposed|secured/i);
    });
    it("the tokens it bridges are tiles: the token, where it is from or goes to, and three figures", async () => {
        await show(withNetworks());
        const tiles = all("token-tile");
        expect(tiles.map((tile) => [words(one("tile-name", tile)), words(one("tile-where", tile))])).toEqual([["cfe", "to closed-net"], ["bridge.closed-tea", "from closed-net"]]);
        expect(Array.from(tiles[0].querySelectorAll("dl > div"), words)).toEqual(["60.00 Held here", "4 Transfers", "155.00 Moved"]);
        expect(Array.from(tiles[1].querySelectorAll("dl > div"), words)).toEqual(["2.50 Issued here", "2 Transfers", "2.50 Moved"]);
        // Nothing crossed yet: one inviting line.
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        await show(new FakePlugin("alice"));
        expect(words(section("tokens"))).toBe("Tokens No token has crossed yet. Yours can be the first.");
    });
    it("A NETWORK'S PICTURE in the line is what the plugin answers for it (the relay app fetched and checked it); a refusal or no bytes: its letter, without a word; nobody signed in: nothing is asked", async () => {
        const plugin = withNetworks();
        await show(plugin);
        expect(plugin.made("logo")).toEqual([{ chain: THERE }]);
        expect(one("send-to-picture")).toBeNull();
        expect(all("send-to-network").map(words)).toEqual(["C closed-net"]);
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const allowed = withNetworks();
        allowed.logos[THERE] = { image: "89504E470102", content_type: "image/png" };
        await show(allowed);
        expect(one("send-to-picture")!.getAttribute("src")).toBe(`data:image/png;base64,${btoa("\x89PNG\x01\x02")}`);
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const out = withNetworks();
        out.user = "";
        await show(out);
        expect(out.made("logo")).toEqual([]);
        // KEPT ON THIS NETWORK (its profile's name is read here): its picture is read here too, for anybody.
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        const kept = withNetworks();
        kept.user = "";
        kept.networkRows[0].display_name = "Closed Network";
        kept.logos[THERE] = { image: "89504E470102", content_type: "image/png" };
        await show(kept);
        expect(kept.made("logo")).toEqual([{ chain: THERE }]);
        expect(one("send-to-picture")).not.toBeNull();
    });
    it("a network whose profile this network holds is called by its profile's name, as text", async () => {
        const plugin = withNetworks();
        plugin.networkRows[0].display_name = "Closed <b>Network</b>";
        await show(plugin);
        expect(all("send-to-network").map(words)).toEqual(["C Closed <b>Network</b>"]);
        expect(one("send-to-line")!.querySelector("b")).toBeNull();
    });
    it("NO RELAY to the network typed: asked whether to create one; Create goes to the relay app's own page with the address and the way back to this form; nothing is sent", async () => {
        const plugin = new FakePlugin("alice");
        plugin.networkRows = [];
        await show(plugin);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        const asked = win.last("ask")!;
        await win.say({ bridge: 1, type: "answer", id: asked[0].id, ok: true, chain: THERE });
        expect(words(one("no-relay"))).toBe("No relay exists to this network. Would you like to create one? Create");
        const create = one("create-relay") as HTMLAnchorElement;
        const href = new URL(create.getAttribute("href")!);
        expect(`${href.origin}${href.pathname}`).toBe("https://relay.chain-a.example/add");
        expect(href.searchParams.get("address")).toBe(PROVIDER);
        expect(plugin.made("send")).toEqual([]);
        expect(plugin.made("use_provider")).toEqual([]);
        expect(opened).toEqual([]);
        // A new try clears the question.
        await submit(section("send"));
        expect(one("no-relay")).toBeNull();
    });
    it("NO RELAY, AS THE RELAY APP SAYS IT once the address's own window said which network it is (relay's `needs-user`): the question, and Create hands the need to the library, which goes to relay's own page and brings the person back to this form; nothing is sent", async () => {
        const plugin = new FakePlugin("alice");
        plugin.refuse.relay_to = "needs-user: relay r1: There is no connection to chain-b.example yet. Relay can make one: it will ask you.";
        await show(plugin);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        // (Even where that network's bridge says it cannot take it: without a relay it cannot, and that is what is said.)
        await win.say({ bridge: 1, type: "answer", id: win.last("ask")![0].id, ok: false, chain: THERE });
        // Asked with the network the window named and the way back: this form as it was typed, a path of the bridge's own site.
        const [asked] = plugin.made("relay_to") as { address: string; chain: string; back: string }[];
        expect([asked.address, asked.chain, asked.back.startsWith("/?")]).toEqual([PROVIDER, THERE, true]);
        expect(new URLSearchParams(asked.back.slice(2)).get("to")).toBe(`bob@${PROVIDER}`);
        expect(words(one("no-relay"))).toBe("No relay exists to this network. Would you like to create one? Create");
        await press(one("create-relay"));
        expect(left).toHaveLength(1);
        expect(plugin.made("send")).toEqual([]);
        // BACK, the relay made: the same presses go on as for any network.
        delete plugin.refuse.relay_to;
        plugin.relayTo[PROVIDER] = { chain: THERE, name: "closed-net", usable: true };
        await submit(section("send"));
        expect(one("no-relay")).toBeNull();
        await press(one("check-button"));
        await win.say({ bridge: 1, type: "answer", id: win.last("ask")![0].id, ok: true, chain: THERE });
        expect(one("no-relay")).toBeNull();
        expect(one("where")!.dataset.stage).toBe("named");
    });
    it("a relay that is there but that the relay app says cannot be used yet: one plain line, no Create", async () => {
        const plugin = new FakePlugin("alice");
        plugin.relayTo[PROVIDER] = { chain: THERE, name: "", usable: false };
        await show(plugin);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        await win.say({ bridge: 1, type: "answer", id: win.last("ask")![0].id, ok: true, chain: THERE });
        expect(words(one("no-relay"))).toBe("The relay to this network is not in use.");
        expect(one("create-relay")).toBeNull();
    });
    it("IN THE DOCK, Create and “Manage networks” ask the dock for the relay app, and nothing navigates; a relay that is there but cannot be used yet is said so, with no Create", async () => {
        const plugin = withNetworks();
        plugin.networkRows = [plugin.networkRows[1]];
        await show(plugin, "/", true);
        await press(one("manage-networks"));
        expect(opened).toEqual([["relay", "/"]]);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        await win.say({ bridge: 1, type: "answer", id: win.last("ask")![0].id, ok: true, chain: THIRD });
        expect(words(one("no-relay"))).toBe("The relay to this network is not in use.");
        expect(one("create-relay")).toBeNull();
        // Unknown to relay: Create asks the dock.
        await submit(section("send"));
        await press(one("check-button"));
        await win.say({ bridge: 1, type: "answer", id: win.last("ask")![0].id, ok: true, chain: THERE });
        await press(one("create-relay"));
        expect(opened).toEqual([["relay", "/"], ["relay", `/add?address=${encodeURIComponent(PROVIDER)}`]]);
    });
});

describe("History has no form", () => {
    it("“Send back” there goes to Send's own page with the token and where it goes filled in; nothing is sent", async () => {
        const plugin = new FakePlugin("alice");
        plugin.held = { wrapped: [{ token: 12, token_name: "bridge.chainb-tea", home_chain: THERE, home_token: 3 }], locked: [] };
        plugin.providers[THERE] = "chain-b.example";
        const went: string[] = [];
        const host = document.createElement("div");
        document.body.append(host);
        root = createRoot(host);
        await act(async () => root!.render(<App plugin={plugin} view="history" framed={false} windows={win.windows} pause={() => Promise.resolve()} leave={(path) => went.push(path)} />));
        for (let i = 0; i < 10; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
        expect(section("send")).toBeNull();
        expect(section("received")).toBeTruthy();
        await press(one("send-back"));
        expect(went).toEqual(["/send?token=12&to=%40chain-b.example"]);
        expect(plugin.made("send")).toEqual([]);
    });
});

describe("in the dock the page does not mount the account menu", () => {
    it("ON ITS OWN HOST the shared account menu is there; FRAMED it is not mounted at all (its watch of this host's session would send the frame to the sign-in page)", async () => {
        await show(new FakePlugin("alice"));
        expect(one("account-menu")).toBeTruthy();
        expect(words(one("whoami"))).toBe("alice");
        await act(async () => root?.unmount());
        document.body.innerHTML = "";
        await show(new FakePlugin("alice"), "/", true);
        expect(one("account-menu")).toBeNull();
        // (Who is signed in is still known to the page; the dock hides the name it shows itself.)
        expect(words(one("whoami"))).toBe("alice");
    });
});

describe("send to another chain", () => {
    const fill = async (to = `bob@${PROVIDER}`) => {
        await type(one("send-token"), "cfe");
        await type(one("send-amount"), "10");
        await type(one("send-to"), to);
    };
    it("sends with one call once the other chain's window said yes, then shows the plugin's words and the link to copy", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        expect(words(one("take-back-after"))).toBe("If it does not arrive in 7 days you can take it back.");
        await fill();
        await type(one("send-days"), "3");
        expect(words(one("take-back-after"))).toBe("If it does not arrive in 3 days you can take it back.");
        await sendThrough();
        expect(plugin.acts()).toEqual([
            { method: "preview", args: { token: "cfe", amount: "10", receiver: "bob" } },
            { method: "use_provider", args: { provider: PROVIDER, chain: THERE } },
            { method: "send", args: { token: "7", amount: "10", to_chain: THERE, receiver: "bob", days: 3, from: OWN } },
        ]);
        const said = notes(section("send"));
        expect(said).toHaveLength(2);
        expect(said[0][1]).toBe(false);
        // Said plainly; the plugin's own account of it is under "Details", with the link.
        expect(said[0][0]).toBe("Sent 10 cfe to bob@chain-b.example.");
        expect(words(one("send-receipt"))).toContain("10 cfe is locked here. bob receives 10 cfe");
        // The window that checked is still open: it is handed the transfer, its proof to follow.
        expect(said[1]).toEqual(["It arrives in a few seconds.", false]);
        // THE LINK, whole, and "Copy link".
        const receipt = one("send-receipt");
        expect(words(one("link", receipt))).toBe(linkOf(HERE, 0));
        await press(one("copy-link", receipt));
        expect(copied).toEqual([linkOf(HERE, 0)]);
        expect(notes(receipt)).toEqual([["Copied.", false]]);
        // It is on its way, below.
        expect(all("sent-row").map((row) => row.dataset.seq)).toEqual(["0"]);
    });
    it("gives seven days where the field is left empty, and does not send what is no number", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill();
        await type(one("send-days"), "");
        await sendThrough();
        expect(plugin.made("send")).toEqual([{ token: "7", amount: "10", to_chain: THERE, receiver: "bob", days: 7, from: OWN }]);
        await type(one("send-days"), "a week");
        await submit(section("send"));
        expect(one("where")).toBeNull();
        expect(plugin.made("send")).toHaveLength(1);
        expect(notes(section("send"))).toEqual([["a transfer is given 1 to 22 days to be received", true]]);
        // A number the plugin refuses is the plugin's to refuse.
        plugin.refuse.send = "a transfer is given 1 to 22 days to be received";
        await type(one("send-days"), "23");
        await sendThrough();
        expect(plugin.made("send")[1]).toMatchObject({ days: 23 });
        expect(notes(section("send"))).toEqual([["a transfer is given 1 to 22 days to be received", true]]);
    });
    it("shows a refusal in red, in the service's words, and keeps what was typed", async () => {
        const plugin = new FakePlugin("alice");
        plugin.refuse.send = "chain: insufficient balance";
        await show(plugin);
        await fill();
        await sendThrough();
        expect(notes(section("send"))).toEqual([["insufficient balance", true]]);
        expect(one("send-receipt")).toBeNull();
        expect((one("send-amount") as HTMLInputElement).value).toBe("10");
    });
    it("is not sent to what is not an account at a provider", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        for (const to of ["bob", "bob@", "@chain-b.example", "bob@https://chain-b.example/x"]) {
            await fill(to);
            await submit(section("send"));
            expect(notes(section("send"))).toEqual([["Write who receives it as name@network, as in bob@closed.localhost.", true]]);
            expect(one("where")).toBeNull();
        }
        expect(plugin.acts()).toEqual([]);
        expect(win.opened).toEqual([]);
    });
    it("is filled in by “Send back” with the wrapped token and the provider of its home chain", async () => {
        const plugin = full("alice");
        await show(plugin);
        await press(one("send-back"));
        expect((one("send-token") as HTMLInputElement).value).toBe("12");
        expect((one("send-to") as HTMLInputElement).value).toBe(`@${PROVIDER}`);
        expect(plugin.acts()).toEqual([]);
        await type(one("send-amount"), "1");
        await type(one("send-to"), `carol@${PROVIDER}`);
        await sendThrough();
        expect(plugin.made("send")).toEqual([{ token: "12", amount: "1", to_chain: THERE, receiver: "carol", days: 7, from: OWN }]);
    });
});

describe("which token a typed text names is the plugin's to say", () => {
    // The plugin reads one word as the bridge's own token of that name: `open-gold` is `bridge.open-gold` (token 14),
    // also where the person holds the token `open-gold` of an account `open-gold` (token 15).
    const reading = () => {
        const plugin = new FakePlugin("alice");
        plugin.reads = { "open-gold": { token: 14, token_name: "bridge.open-gold" }, "open-gold.open-gold": { token: 15, token_name: "open-gold" } };
        return plugin;
    };
    it("WHAT IS SHOWN TO CONFIRM is the token's own label, never the text typed; and what is sent is that token, by its number", async () => {
        const plugin = reading();
        await show(plugin);
        await type(one("send-token"), " Open-Gold ");
        await type(one("send-amount"), "10");
        await type(one("send-to"), `bob@${PROVIDER}`);
        await submit(section("send"));
        expect(plugin.acts()).toEqual([{ method: "preview", args: { token: " Open-Gold ", amount: "10", receiver: "bob" } }]);
        expect(words(one("where-what"))).toBe("You are sending 10 bridge.open-gold to bob.");
        await press(one("check-button"));
        await answer(true, THERE);
        await press(one("send-to-it"));
        expect(plugin.made("send")).toEqual([{ token: "14", amount: "10", to_chain: THERE, receiver: "bob", days: 7, from: OWN }]);
        expect(notes(section("send"))[0][0]).toBe("Sent 10 bridge.open-gold to bob@chain-b.example.");
    });
    it("a NUMBER typed is shown by the label of the token of that number", async () => {
        const plugin = reading();
        plugin.reads["15"] = { token: 15, token_name: "open-gold" };
        await show(plugin);
        await type(one("send-token"), "15");
        await type(one("send-amount"), "1");
        await type(one("send-to"), `bob@${PROVIDER}`);
        await submit(section("send"));
        expect(words(one("where-what"))).toBe("You are sending 1 open-gold to bob.");
    });
    it("in the list of the person's tokens, a name handed over by a link chooses THE TOKEN THE PLUGIN READS IT AS, not the one whose label is that text", async () => {
        const plugin = reading();
        plugin.tokens = [
            { token: 15, token_name: "open-gold", balance: "100.00", can_send: true, why: "", home_chain: "" },
            { token: 14, token_name: "bridge.open-gold", balance: "3.00", can_send: true, why: "", home_chain: THERE },
        ];
        await show(plugin, "/?to=bob%40chain-b.example&token=open-gold&amount=2");
        const chosenOnes = () => all("token-choice", section("send")).filter((row) => (row.querySelector("input") as HTMLInputElement).checked).map((row) => row.dataset.token);
        expect(plugin.made("about")).toEqual([{ token: "open-gold" }]);
        expect(chosenOnes()).toEqual(["14"]);
        await submit(section("send"));
        expect(words(one("where-what"))).toBe("You are sending 2 bridge.open-gold to bob.");
        // (Of another chain: it goes only home, as the list says of the token that was read.)
        expect(one("where")!.dataset.stage).toBe("confirm");
    });
});

describe("a link from another app", () => {
    it("fills the form with who receives it, the token and the amount, sends nothing, and leaves the page's own address", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin, `/?to=bob%40${PROVIDER}&token=cfe&amount=2.5`);
        expect(`${window.location.pathname}${window.location.search}`).toBe("/send");
        expect(["send-token", "send-amount", "send-to"].map((id) => (one(id) as HTMLInputElement).value)).toEqual(["cfe", "2.5", `bob@${PROVIDER}`]);
        expect(plugin.acts()).toEqual([]);
        expect(notes(section("send"))).toEqual([]);
        expect(one("where")).toBeNull();
        // THE FAULT: a form filled by an address looked like one the person had typed.
        expect(words(one("filled-by-link", section("send")))).toBe("The link you opened filled in this form. Check who receives it and how much before you send.");
    });
    // THE FAULT THIS HOLDS OFF: "To" read by a password manager as a sign-in's field (its placeholder said "name@network").
    it("“To” is nobody's sign-in to a browser: an example as its placeholder, no name, the managers' opt-outs; its label points at it", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        const to = one("send-to") as HTMLInputElement;
        expect([to.id, to.placeholder, to.hasAttribute("name"), to.getAttribute("autocomplete"), to.getAttribute("autocapitalize"), to.getAttribute("spellcheck"), to.getAttribute("data-1p-ignore"), to.getAttribute("data-form-type")]).toEqual(["send-to", "alice@network", false, "off", "none", "false", "true", "other"]);
        for (const what of ["id", "placeholder", "aria-label"]) expect(to.getAttribute(what) ?? "", what).not.toMatch(/user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i);
        expect(document.querySelector('label[for="send-to"]')?.textContent).toBe("To");
    });
    it("a form the person filled themselves says nothing of a link", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await type(one("send-to"), `bob@${PROVIDER}`);
        expect(one("filled-by-link")).toBeNull();
    });
    it("is not read where the wallet returned the person, and fills nothing where it carries nothing", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin, "/?other=1");
        expect((one("send-to") as HTMLInputElement).value).toBe("");
    });
});

describe("where a transfer goes: the other chain's window", () => {
    const fill = async (to = `bob@${PROVIDER}`) => {
        await type(one("send-token"), "cfe");
        await type(one("send-amount"), "10");
        await type(one("send-to"), to);
    };
    const ASK = { bridge: 1, type: "ask", fromChain: HERE, body: SAID };
    it("SEND opens nothing and sends nothing: it shows the provider large, and that this device has not sent there before", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill();
        await submit(section("send"));
        expect(win.opened).toEqual([]);
        expect(plugin.acts()).toEqual([{ method: "preview", args: { token: "cfe", amount: "10", receiver: "bob" } }]);
        const where = one("where")!;
        expect(where.dataset.stage).toBe("confirm");
        expect(words(one("where-provider", where))).toBe("chain-b.example");
        expect(one("where-provider", where)!.className).toContain("text-2xl");
        expect(words(one("where-first", where))).toBe("You have not sent to chain-b.example before. Check the name: anyone can run a network with a name close to one you know.");
        expect(one("where-chain", where)).toBeNull();
        // THE SECOND STEP: an account there is needed to post the receipt; without one the tokens can still be sent, and what then.
        expect(words(one("need-account", where))).toBe("To finish the transfer there you need an account on chain-b.example.");
        expect(words(where)).toContain("A window of chain-b.example opens and checks that bob can receive this. Nothing is sent until it answers.");
        expect(words(one("check-button"))).toBe("Continue");
        expect(words(one("no-account", where))).toBe(
            "No account on chain-b.example? You can still send: its window answers without one. It then arrives when someone with an account there opens it.",
        );
    });
    it("THE PRESS opens the provider's bridge's check window and asks it what would be sent, at that site and no other", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        expect(win.opened).toEqual([`${SITE}/check.html`]);
        expect(win.posted).toHaveLength(1);
        expect(win.posted[0][0]).toMatchObject(ASK);
        expect(win.posted[0][1]).toBe(SITE);
        expect(notes(section("send"))).toEqual([["Waiting for chain-b.example.", false]]);
        expect(one("where")!.dataset.stage).toBe("asking");
        expect(one("check-button")).toBeNull();
        expect((section("send")!.querySelector('button[type="submit"]') as HTMLButtonElement).disabled).toBe(true);
        // An answer from another site is nobody's.
        await answer(true, THERE, "https://bridge.chain-b.example.evil.example");
        expect(one("where")!.dataset.stage).toBe("asking");
        expect(plugin.made("send")).toEqual([]);
    });
    it("YES FROM A PROVIDER NOT USED BEFORE sends nothing yet: the chain it names is shown, and sending is one more press", async () => {
        const plugin = new FakePlugin("alice");
        plugin.names[THERE] = { name: "ChainB", name_time: 1_797_000_000 };
        await show(plugin);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        await answer();
        expect(plugin.made("send")).toEqual([]);
        expect(plugin.made("use_provider")).toEqual([]);
        const where = one("where")!;
        expect(where.dataset.stage).toBe("named");
        expect(words(one("where-provider", where))).toBe("chain-b.example");
        expect(words(one("where-chain", where))).toContain("chain-b.example can take it. This is the network you are sending to:");
        expect(words(one("chain-attested", where))).toBe("calls itself ChainB, as of 2026-12-11");
        // (Beside it, the provider it is being sent through: not "address not known".)
        expect(words(one("chain-provider", where))).toBe("chain-b.example");
        expect(words(where)).not.toContain(THERE.slice(0, 8));
        expect(notes(section("send"))).toEqual([]);
        await press(one("send-to-it"));
        expect(plugin.acts()).toEqual([{ method: "preview", args: { token: "cfe", amount: "10", receiver: "bob" } }, { method: "use_provider", args: { provider: PROVIDER, chain: THERE } }, { method: "send", args: { token: "7", amount: "10", to_chain: THERE, receiver: "bob", days: 7, from: OWN } }]);
        expect(one("where")).toBeNull();
    });
    it("YES FROM A PROVIDER USED BEFORE, naming the chain it was used for, sends with no further press", async () => {
        const plugin = new FakePlugin("alice");
        plugin.used = [{ provider: PROVIDER, chain: THERE }];
        plugin.providers[THERE] = PROVIDER;
        await show(plugin);
        await type(one("send-token"), "cfe");
        await type(one("send-amount"), "10");
        // Offered in place of typing it.
        await type(one("send-to"), "bob");
        expect(all("used-provider").map((button) => words(button))).toEqual(["chain-b.example"]);
        await press(one("used-provider"));
        expect((one("send-to") as HTMLInputElement).value).toBe("bob@chain-b.example");
        await submit(section("send"));
        const where = one("where")!;
        expect(one("where-first", where)).toBeNull();
        expect(words(one("chain-attested", where))).toBe("name not confirmed yet");
        expect(words(one("chain-provider", where))).toBe("chain-b.example");
        // THE SEND PRESS ITSELF opened its window and asked: no Continue for a network sent to before.
        expect(one("check-button")).toBeNull();
        expect(win.opened).toEqual([`${SITE}/check.html`]);
        expect(where.dataset.stage).toBe("asking");
        await answer();
        expect(one("send-to-it")).toBeNull();
        expect(plugin.made("send")).toEqual([{ token: "7", amount: "10", to_chain: THERE, receiver: "bob", days: 7, from: OWN }]);
    });
    it("a provider used before that now names ANOTHER chain is refused, and nothing is sent", async () => {
        const plugin = new FakePlugin("alice");
        plugin.used = [{ provider: PROVIDER, chain: THERE }];
        await show(plugin);
        await fill();
        await submit(section("send"));
        await answer(true, THIRD);
        expect(notes(section("send"))).toEqual([["chain-b.example is not the network this device sent to under that name before. Nothing was sent.", true]]);
        expect(one("where")).toBeNull();
        expect(plugin.acts()).toEqual([{ method: "preview", args: { token: "cfe", amount: "10", receiver: "bob" } }]);
    });
    it("a NEW window, where this tab had opened one of that network before: the person is told the earlier one may still be open", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill();
        // The first window of this network from this tab says it is new: nothing to say.
        await submit(section("send"));
        await press(one("check-button"));
        await win.say({ bridge: 1, type: "fresh", id: "0123456789abcdef01234567" });
        expect(notes(section("send")).map((note) => note[0])).toEqual(["Waiting for chain-b.example."]);
        // The page is loaded again in the same tab (it was elsewhere meanwhile); the browser opens a new window, which says so.
        await again();
        win = played();
        await show(new FakePlugin("alice"));
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        await win.say({ bridge: 1, type: "fresh", id: "0123456789abcdef01234567" });
        expect(notes(section("send"))).toContainEqual(["An earlier window of chain-b.example may still be open: you can close it.", false]);
    });
    it("NO: said, with where the reason is, and nothing is sent", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        await answer(false);
        expect(notes(section("send"))).toEqual([["chain-b.example cannot take this. Its window says why. Nothing was sent.", true]]);
        expect(one("where")).toBeNull();
        expect(plugin.acts()).toEqual([{ method: "preview", args: { token: "cfe", amount: "10", receiver: "bob" } }]);
        expect((one("send-amount") as HTMLInputElement).value).toBe("10");
    });
    it("does not ask the window what the window would not read, and says so", async () => {
        const plugin = new FakePlugin("alice");
        plugin.chainId = HERE.toUpperCase();
        await show(plugin);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        expect(win.posted).toEqual([]);
        expect(notes(section("send"))).toEqual([["This page could not write what it has to tell the other network's window. Nothing was sent.", true]]);
        expect(one("where")!.dataset.stage).toBe("confirm");
    });
    it("says so where the browser opens no window", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill();
        await submit(section("send"));
        win.blocked = true;
        await press(one("check-button"));
        expect(notes(section("send"))).toEqual([["Your browser blocked the window. Allow pop-ups for this page, then press again.", true]]);
        expect(one("check-button")).toBeTruthy();
        expect(win.posted).toEqual([]);
    });
    it("SENT, the window still open is handed the transfer; told where that chain is, this page exports the proof and hands it over; what the window says of the receipt is shown", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill();
        await sendThrough();
        const post = win.last("post")!;
        expect(post[1]).toBe(SITE);
        expect(post[0]).toMatchObject({ bridge: 1, type: "post", fromChain: HERE, seq: "0", body: SAID, proof: null });
        expect(notes(section("send"))[1]).toEqual(["It arrives in a few seconds.", false]);
        expect(plugin.made("export")).toEqual([]);
        await win.say({ bridge: 1, type: "heard", id: post[0].id });
        // THE WINDOW SAYS WHERE ITS CHAIN IS: the proof is exported from there, and posted with the same id.
        await win.say({ bridge: 1, type: "want", id: post[0].id, changes: 3 });
        expect(plugin.made("export")).toEqual([{ to_chain: THERE, seq: 0, changes: 3 }]);
        const again = win.last("post")!;
        expect(again[1]).toBe(SITE);
        expect(again[0]).toEqual({ ...post[0], proof: PROOF });
        expect(notes(section("send"))[1]).toEqual(["Waiting for chain-b.example.", false]);
        // (Asked again while it is being handed over: exported once.)
        await win.say({ bridge: 1, type: "want", id: post[0].id, changes: 3 });
        expect(plugin.made("export")).toHaveLength(1);
        await win.say({ bridge: 1, type: "heard", id: post[0].id });
        await win.say({ bridge: 1, type: "posted", id: post[0].id, ok: true, by: "" });
        expect(notes(section("send"))[1]).toEqual(["Arrived on chain-b.example.", false]);
        // ITS WORD IS KEPT on this device: the row says so, says whose word it is under Details, and has no button left.
        expect(plugin.made("arrived")).toEqual([{ to_chain: THERE, seq: 0, by: "" }]);
        const row = all("sent-row")[0];
        expect(words(one("sent-note", row))).toBe("Arrived on chain-b.example.");
        expect(words(one("as-reported", row))).toBe("As chain-b.example's page reported.");
        expect(one("post-receipt", row)).toBeNull();
        // THIS CHAIN'S OWN PROOF is the relay app's to read here: no address of this chain is entered for it.
        expect(plugin.made("set_provider")).toEqual([]);
        expect(plugin.made("provider").filter((asked) => asked.chain === HERE)).toEqual([]);
    });
    it("DELIVERED BY ANOTHER ACCOUNT THERE: sent as dantheman here, delivered by other111 (who is signed in on the other network): the line and the row's Details name that account", async () => {
        const plugin = new FakePlugin("dantheman");
        await show(plugin);
        await fill();
        await sendThrough();
        const post = win.last("post")!;
        await win.say({ bridge: 1, type: "want", id: post[0].id, changes: 3 });
        await win.say({ bridge: 1, type: "posted", id: post[0].id, ok: true, by: "other111" });
        expect(notes(section("send"))[1]).toEqual(["Delivered on chain-b.example by other111.", false]);
        expect(plugin.made("arrived")).toEqual([{ to_chain: THERE, seq: 0, by: "other111" }]);
        const row = all("sent-row")[0];
        expect(words(one("sent-note", row))).toBe("Delivered on chain-b.example by other111.");
        expect(words(one("as-reported", row))).toBe("Delivered on chain-b.example by other111, as chain-b.example's page reported.");
        // (A name that is not an account's is not read at all: the line stays as it was.)
        await win.say({ bridge: 1, type: "posted", id: post[0].id, ok: true, by: "<b>other</b>" });
        expect(notes(section("send"))[1]).toEqual(["Delivered on chain-b.example by other111.", false]);
    });
    it("a proof this chain cannot give yet is asked for again until it can; after a minute it says so and what to press", async () => {
        const plugin = new FakePlugin("alice");
        plugin.notReady = 2;
        await show(plugin);
        await fill();
        await sendThrough();
        const post = win.last("post")!;
        await win.say({ bridge: 1, type: "want", id: post[0].id, changes: 0 });
        expect(plugin.made("export")).toHaveLength(3);
        expect(win.last("post")![0].proof).toEqual(PROOF);
        expect(notes(section("send"))[1]).toEqual(["Waiting for chain-b.example.", false]);
        // It never can: said, with what to press; nothing more is posted.
        plugin.notReady = 1000;
        await press(one("post-receipt", all("sent-row")[0]));
        const later = win.last("post")!;
        expect(later[0].proof).toBeNull();
        await win.say({ bridge: 1, type: "want", id: later[0].id, changes: 0 });
        expect(notes(all("sent-row")[0])).toEqual([["It was sent, but has not arrived after a minute. Press “Finish on chain-b.example” on the transfer below.", true]]);
        expect(win.last("post")![0].proof).toBeNull();
        // Another refusal of the plugin is said as it is.
        plugin.notReady = 0;
        plugin.refuse.export = "that message has not been sent";
        await press(one("post-receipt", all("sent-row")[0]));
        await win.say({ bridge: 1, type: "want", id: win.last("post")![0].id, changes: 0 });
        expect(notes(all("sent-row")[0])).toEqual([["that message has not been sent", true]]);
    });
    it("SENT AND THE WINDOW CLOSED: nothing is opened without a press; “Post receipt” on the row opens it again and hands it over", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill();
        await submit(section("send"));
        await press(one("check-button"));
        await answer();
        win.peer.closed = true;
        await press(one("send-to-it"));
        expect(plugin.made("send")).toHaveLength(1);
        expect(win.opened).toHaveLength(1);
        expect(win.last("post")).toBeUndefined();
        // Said: what was sent, and what to press since the window is gone.
        expect(notes(section("send"))).toEqual([
            ["Sent 10 cfe to bob@chain-b.example.", false],
            ["To finish, press “Finish on chain-b.example” on the transfer below: the window of chain-b.example is closed.", false],
        ]);
        const row = all("sent-row")[0];
        expect(words(one("post-receipt", row))).toBe("Finish on chain-b.example");
        await press(one("post-receipt", row));
        expect(win.opened).toEqual([`${SITE}/check.html`, `${SITE}/check.html`]);
        expect(win.last("post")![0]).toMatchObject({ fromChain: HERE, seq: "0", body: SAID, proof: null });
        expect(notes(row)).toEqual([["It arrives in a few seconds.", false]]);
        const post = win.last("post")!;
        await win.say({ bridge: 1, type: "posted", id: post[0].id, ok: false, by: "" });
        expect(notes(all("sent-row")[0])).toEqual([["It has not arrived on chain-b.example yet. Its window says why.", true]]);
    });
    it("“Post receipt” is offered for what was sent and can still be received, and says so where the chain's provider is not known", async () => {
        const plugin = full("alice");
        plugin.sentRows = [progress(0, STATE.sent), progress(1, STATE.canTakeBack), progress(2, STATE.sent, { expired: true }), progress(3, STATE.sent, { to_chain: THIRD })];
        await show(plugin);
        expect(all("sent-row").map((row) => !!one("post-receipt", row))).toEqual([true, false, false, true]);
        await press(one("post-receipt", all("sent-row")[3]));
        expect(win.opened).toEqual([]);
        expect(notes(all("sent-row")[3])).toEqual([["This device does not know where that network is. Send to it once by its address.", true]]);
    });
});

describe("the token to send", () => {
    const TOKENS = [
        { token: 7, token_name: "cfe", balance: "120.00", can_send: true, why: "", home_chain: "" },
        { token: 9, token_name: "#9", balance: "5.00", can_send: false, why: "only a token its issuer can no longer take back (unrecallable) can be sent to another chain", home_chain: "" },
        { token: 12, token_name: "tea", balance: "3.00", can_send: true, why: "", home_chain: THIRD },
    ];
    const withTokens = () => {
        const plugin = full("alice");
        plugin.tokens = TOKENS;
        return plugin;
    };
    it("is a choice among the person's tokens, each with what they have of it", async () => {
        const plugin = withTokens();
        await show(plugin);
        const choices = all("token-choice", section("send"));
        expect(choices.map((choice) => words(choice.querySelector("label")))).toEqual(["cfe you have 120.00", "#9 you have 5.00", "tea you have 3.00"]);
        // No text field for the token where there is a list.
        expect(one("send-token")).toBeNull();
        expect(one("balances-not-seen")).toBeNull();
        // Chosen, its NUMBER is what the plugin is given.
        await press(choices[0].querySelector("input"));
        await type(one("send-amount"), "10");
        await type(one("send-to"), `bob@${PROVIDER}`);
        await sendThrough();
        expect(plugin.made("send")).toEqual([{ token: "7", amount: "10", to_chain: THERE, receiver: "bob", days: 7, from: OWN }]);
    });
    it("lists one that cannot be sent greyed, not to be chosen, with why under it", async () => {
        await show(withTokens());
        const choice = all("token-choice", section("send"))[1];
        expect(choice.dataset.canSend).toBe("false");
        expect((choice.querySelector("input") as HTMLInputElement).disabled).toBe(true);
        expect(choice.querySelector("label")!.getAttribute("class")).toContain("text-muted-foreground");
        expect(words(one("token-why", choice))).toBe("only a token its issuer can no longer take back (unrecallable) can be sent to another chain");
        // The others say no why.
        expect(all("token-why", section("send"))).toHaveLength(1);
    });
    it("of another chain goes only home: a provider that names another chain is refused, its home's is sent to", async () => {
        const plugin = withTokens();
        await show(plugin);
        await press(all("token-choice", section("send"))[2].querySelector("input"));
        await type(one("send-amount"), "1");
        await type(one("send-to"), `carol@${PROVIDER}`);
        await submit(section("send"));
        await press(one("check-button"));
        await answer(true, THERE);
        expect(notes(section("send"))).toEqual([["This token came from another network and can only go back there. chain-b.example is not that network. Nothing was sent.", true]]);
        expect(plugin.made("send")).toEqual([]);
        await sendThrough(THIRD);
        expect(plugin.made("send")).toEqual([{ token: "12", amount: "1", to_chain: THIRD, receiver: "carol", days: 7, from: OWN }]);
    });
    it("is chosen by “Send back”, with its home chain", async () => {
        const plugin = withTokens();
        plugin.held.wrapped = [{ token: 12, token_name: "tea", home_chain: THIRD, home_token: 1 }];
        await show(plugin);
        await press(one("send-back"));
        const choices = all("token-choice", section("send"));
        expect(choices.map((choice) => (choice.querySelector("input") as HTMLInputElement).checked)).toEqual([false, false, true]);
        // (No provider of its home chain is known here: who receives it is left to type.)
        expect((one("send-to") as HTMLInputElement).value).toBe("");
    });
    it("is paid from the balance unless the person chooses another place the wallet lists: asked only where there is more than the balance", async () => {
        // (A tag above 2^53 crosses as its decimal digits, and is handed back as it came.)
        const rent = { trustee: "alice", kind: 16, tag: "8243122538396811264" };
        const plugin = withTokens();
        plugin.tokens = [
            {
                ...TOKENS[0],
                sources: [
                    { what: "balance", from: OWN, name: "", amount: "120.00", whole_only: false },
                    { what: "sub-account", from: rent, name: "rent", amount: "40.00", whole_only: false },
                    { what: "holding", from: { trustee: "shop", kind: 20, tag: 0 }, name: "", amount: "2.50", whole_only: true },
                    { what: "bridge", from: { trustee: "bridge", kind: 16, tag: 0 }, name: "", amount: "3.00", whole_only: false },
                ],
            },
            TOKENS[2],
        ];
        await show(plugin);
        // Nothing chosen, or a token with only its balance: no question.
        expect(one("send-from")).toBeNull();
        await press(all("token-choice", section("send"))[1].querySelector("input"));
        expect(one("send-from")).toBeNull();
        await press(all("token-choice", section("send"))[0].querySelector("input"));
        expect(all("from-choice").map((choice) => words(choice))).toEqual([
            "Your balance · 120.00",
            "Your sub-account rent · 40.00",
            "Held for you by shop · 2.50 (taken out whole or not at all)",
            "Held for you by the bridge already, to send · 3.00",
        ]);
        expect(all("from-choice").map((choice) => (choice.querySelector("input") as HTMLInputElement).checked)).toEqual([true, false, false, false]);
        await press(all("from-choice")[1].querySelector("input"));
        await type(one("send-amount"), "10");
        await type(one("send-to"), `bob@${PROVIDER}`);
        await sendThrough();
        expect(plugin.made("send")).toEqual([{ token: "7", amount: "10", to_chain: THERE, receiver: "bob", days: 7, from: rent }]);
        // Another token chosen: back to its balance.
        await press(all("token-choice", section("send"))[1].querySelector("input"));
        await press(all("token-choice", section("send"))[0].querySelector("input"));
        expect((all("from-choice")[0].querySelector("input") as HTMLInputElement).checked).toBe(true);
    });
    it("cannot be listed until the wallet lets the bridge see the balances: said, with the button that asks", async () => {
        const plugin = full("alice");
        plugin.tokens = TOKENS;
        plugin.granted = false;
        await show(plugin);
        // (No sentence about it: the Token field's own button.)
        expect(words(one("balances-not-seen"))).toBe("Choose from my tokens");
        expect(one("balances-not-seen")!.closest("div.space-y-1")!.querySelector("#send-token")).not.toBeNull();
        // Until then the token is named as text.
        expect(one("send-token")).toBeTruthy();
        expect(all("token-choice")).toHaveLength(0);
        // The press asks, in the wallet; granted, the list is read again and shown.
        await press(one("ask-balances"));
        expect(plugin.acts()).toEqual([{ method: "ask_balances", args: {} }]);
        expect(one("balances-not-seen")).toBeNull();
        expect(all("token-choice", section("send"))).toHaveLength(3);
        expect(one("send-token")).toBeNull();
        expect(notes(section("send"))).toEqual([]);
    });
    it("stays a text field where the person says no, or the wallet cannot be asked", async () => {
        const plugin = full("alice");
        plugin.tokens = TOKENS;
        plugin.granted = false;
        plugin.answer = "refused";
        await show(plugin);
        await press(one("ask-balances"));
        expect(notes(section("send"))).toEqual([["You did not let the bridge see your balances: name the token by its name or its number.", false]]);
        expect(one("send-token")).toBeTruthy();
        expect(one("balances-not-seen")).toBeTruthy();
        // Anything else that stands in the way: its sentence, in red.
        plugin.refuse.ask_balances = "no such app: tokens";
        await press(one("ask-balances"));
        expect(notes(section("send"))).toEqual([["no such app: tokens", true]]);
        // Any other failure of the list: the text field, and no line about balances.
        const other = full("alice");
        await act(async () => root?.unmount());
        root = null;
        document.body.innerHTML = "";
        await show(other);
        expect(one("send-token")).toBeTruthy();
        expect(one("balances-not-seen")).toBeNull();
    });
    it("where the wallet asks the person: its sentence, and the one button to the wallet's own page, in this tab", async () => {
        const plugin = full("alice");
        plugin.tokens = TOKENS;
        plugin.granted = false;
        // The wallet has put its question on record and answers that the person must decide.
        plugin.refuse.ask_balances = "needs-user: tokens r41: bridge asks to read, on this device: your balances; which tokens you have accepted or rejected: that is yours to decide, in tokens";
        const opened: unknown[][] = [];
        const open = window.open;
        window.open = ((...args: unknown[]) => (opened.push(args), null)) as typeof window.open;
        try {
            await show(plugin);
            await press(one("ask-balances"));
            // THE WALLET'S OWN SENTENCE, without the kind and the id; not a refusal.
            expect(notes(section("send"))).toEqual([["bridge asks to read, on this device: your balances; which tokens you have accepted or rejected: that is yours to decide, in tokens", false]]);
            // Nothing happens by itself: the person presses.
            expect(left).toEqual([]);
            const buttons = all("decide-in-wallet", section("send"));
            expect(buttons.map((button) => words(button))).toEqual(["Decide in your wallet"]);
            await press(buttons[0]);
            // THE SAME MECHANISM AS A SEND'S: the wallet's approval page, in this tab. No other tab.
            expect(left).toEqual(["https://tokens.chain-a.example/approve.html?request=r41&user=alice"]);
            expect(opened).toEqual([]);
            // Decided there (granted), and back: the button has the list.
            delete plugin.refuse.ask_balances;
            await press(one("ask-balances"));
            expect(all("token-choice", section("send"))).toHaveLength(3);
            expect(one("decide-in-wallet")).toBeNull();
        } finally {
            window.open = open;
        }
    });
    it("says so where the person holds nothing, and still takes a name", async () => {
        const plugin = full("alice");
        plugin.tokens = [];
        await show(plugin);
        expect(words(section("send"))).toContain("You hold no token here. Name one by its name or its number if that is wrong.");
        expect(one("send-token")).toBeTruthy();
    });
});

describe("on its way", () => {
    const states = () => {
        const plugin = new FakePlugin("alice");
        plugin.sentRows = [
            progress(0, STATE.sent),
            progress(1, STATE.canTakeBack),
            progress(2, STATE.canTakeBack, { has_body: false }),
            progress(3, STATE.takenBack),
            progress(4, STATE.notSent),
            progress(5, STATE.unknown, { problem: "no such app: relay" }),
            progress(6, STATE.sent, { locked: false, token_name: "cfe" }),
        ];
        plugin.providers[THERE] = "chain-b.example";
        return plugin;
    };
    it("says of each transfer what this chain knows, and offers what can be done", async () => {
        await show(states());
        const rows = all("sent-row");
        expect(rows.map((row) => words(one("sent-note", row)))).toEqual([
            "On its way. It arrives when it is opened on the other network.",
            "It did not arrive in time and was cancelled there. You can take it back.",
            "It did not arrive in time and was cancelled there. To take it back you need the device it was sent from.",
            "It did not arrive in time, and you took it back.",
            "Not shown as sent yet.",
            "Could not be read: no such app: relay",
            "On its way. It arrives when it is opened on the other network.",
        ]);
        expect(all("step", rows[0]).map((step) => words(step))).toEqual(["(1) Held here done", "(2) Arrived on the other network not known here"]);
        expect(all("step", rows[1]).map((step) => words(step))).toEqual(["(1) Held here done", "(2) Arrived on the other network not in time"]);
        expect(all("step", rows[6]).map((step) => words(step))[0]).toBe("(1) On its way home from here done");
        // The link and "Copy link" only while it can still be received with it.
        expect(rows.map((row) => !!one("link", row))).toEqual([true, false, false, false, false, false, true]);
        expect(rows.map((row) => !!one("copy-link", row))).toEqual([true, false, false, false, false, false, true]);
        expect(words(one("link", rows[0]))).toBe(linkOf(HERE, 0));
        expect(words(rows[0])).toContain("Anyone can receive it on the other network with this link, until then. Keep the link: without it the transfer can be neither received nor taken back.");
        // "Take back" only where it was voided there AND this device has the link.
        expect(rows.map((row) => !!one("take-back", row))).toEqual([false, true, false, false, false, false, false]);
    });
    it("says plainly how a transfer that was not received comes back", async () => {
        await show(states());
        // BEHIND THE (i) beside the title: not a paragraph everybody reads every time.
        expect(words(section("sent"))).not.toContain("A transfer that does not arrive in time");
        await press(one("section-help", section("sent")));
        expect(words(one("section-help-text", section("sent")))).toBe(
            "A transfer that does not arrive in time is cancelled on the other network, and you can then take it back here.",
        );
    });
    it("takes one back with one call", async () => {
        const plugin = states();
        await show(plugin);
        await press(one("take-back"));
        expect(plugin.acts()).toEqual([{ method: "take_back", args: { to_chain: THERE, seq: 1 } }]);
        const row = all("sent-row")[1];
        expect(notes(row)).toEqual([["Taken back: 10.00 cfe is in your balance again.", false]]);
        expect(words(one("sent-note", row))).toBe("It did not arrive in time, and you took it back.");
        expect(one("take-back")).toBeNull();
    });
    it("shows a refused take-back in red, in its own words", async () => {
        const plugin = states();
        plugin.refuse.take_back = "chain: the token's issuer has frozen it";
        await show(plugin);
        await press(one("take-back"));
        expect(notes(all("sent-row")[1])).toEqual([["the token's issuer has frozen it", true]]);
        expect(one("take-back")).toBeTruthy();
    });
    it("copies the link as the plugin gives it: no host is ever put before the path", async () => {
        const plugin = states();
        await show(plugin);
        // A provider IS entered for that chain: it is not made into an address.
        expect(plugin.providers[THERE]).toBe("chain-b.example");
        const row = all("sent-row")[0];
        await press(one("copy-link", row));
        expect(copied).toEqual([linkOf(HERE, 0)]);
        expect(copied[0].startsWith("/receive?from=")).toBe(true);
        expect(notes(row)).toEqual([["Copied.", false]]);
        // What is shown is the same text; and beside it, where to open it.
        expect(words(one("link", row))).toBe(linkOf(HERE, 0));
        expect(words(one("open-it-there", row))).toBe("Open this on the other network's bridge page.");
        // Nowhere on the page is a host put before a link's path.
        expect(document.body.innerHTML).not.toMatch(/[a-z0-9]\/receive\?from=/);
        expect(document.body.innerHTML).not.toContain("https://bridge.");
    });
    it("says until when a transfer can be received, and what follows when that has passed", async () => {
        const plugin = new FakePlugin("alice");
        plugin.sentRows = [
            progress(0, STATE.sent, { expires: 1_797_000_000 }),
            progress(1, STATE.sent, { expires: 1_797_000_000, expired: true }),
            progress(2, STATE.sent),
            progress(3, STATE.canTakeBack, { expires: 1_797_000_000, expired: true }),
        ];
        await show(plugin);
        const rows = all("sent-row");
        expect(rows.map((row) => (one("until-when", row) ? words(one("until-when", row)) : null))).toEqual([
            "It can be received until 2026-12-11 14:40 UTC.",
            "It could be received until 2026-12-11. If it was not, it is cancelled on the other network first; then you can take it back here.",
            null,
            null,
        ]);
        // EXPIRED IS NOT YET TAKEN BACK: no button until this chain was told it was voided there.
        expect(rows.map((row) => !!one("take-back", row))).toEqual([false, false, false, true]);
    });
    it("says so where nothing was sent", async () => {
        await show(new FakePlugin("alice"));
        expect(words(section("sent"))).toContain("Nothing you sent is on its way.");
    });
});

describe("other chains", () => {
    it("shows where each is reached and keeps what is entered, by one call", async () => {
        const plugin = full();
        await show(plugin);
        const row = one("chain-row");
        expect((one("provider-field", row) as HTMLInputElement).value).toBe("chain-b.example");
        await type(one("provider-field", row), "chain-b.example:8443");
        await submit(row);
        expect(plugin.acts()).toEqual([{ method: "set_provider", args: { chain: THERE, root: "chain-b.example:8443" } }]);
        expect(notes(one("chain-row"))).toEqual([["Kept: that network is at chain-b.example:8443.", false]]);
        // And every place that shows the chain shows the new host.
        expect(all("chain-provider").every((el) => words(el) === "chain-b.example:8443")).toBe(true);
        // Emptied: none is kept.
        await type(one("provider-field", one("chain-row")), "");
        await submit(one("chain-row"));
        expect(plugin.made("set_provider")[1]).toEqual({ chain: THERE, root: "" });
        expect(notes(one("chain-row"))).toEqual([["No address is kept for that network now.", false]]);
        expect(all("chain-provider").every((el) => words(el) === "address not known")).toBe(true);
    });
    it("says why a provider is needed, and that none is listed before a chain is known", async () => {
        await show(new FakePlugin("bob"));
        expect(words(section("chains"))).toContain("Where each other network is found. It is filled in when you send to one by its address.");
        expect(words(section("chains"))).toContain("None yet: a network is listed here once you send to it.");
    });
    it("shows a refused provider in red, in its own words", async () => {
        const plugin = full();
        plugin.refuse.set_provider = "that is not a host: give the root host of a network that runs that chain";
        await show(plugin);
        await type(one("provider-field"), "not a host");
        await submit(one("chain-row"));
        expect(notes(one("chain-row"))).toEqual([["that is not a host: give the root host of a network that runs that chain", true]]);
        expect((one("provider-field") as HTMLInputElement).value).toBe("not a host");
    });
});

describe("a host that is not allowed", () => {
    const refusal = "not-allowed: relay.chain-b.example is not on your list of outside hosts for bridge through relay";
    it("is said as it is, with the two hosts to allow and how, under a receive", async () => {
        const plugin = full();
        plugin.refuse.receive = refusal;
        await show(plugin);
        await press(one("receive", all("waiting-row")[0]));
        const row = all("waiting-row")[0];
        expect(notes(row)).toEqual([["relay.chain-b.example is not on your list of outside hosts for bridge through relay", true]]);
        const help = one("allow-help", row);
        expect(words(help)).toContain("A page cannot ask you to allow a host yet. Until it can, allow these two in the terminal client, then try again:");
        expect(all("allow-command", help).map((command) => words(command))).toEqual([
            "psicl outside allow bridge relay.chain-b.example --via relay",
            "psicl outside allow bridge merkle.chain-b.example --via relay",
        ]);
    });
    it("is said the same under a void, and where a provider is entered", async () => {
        const plugin = full();
        plugin.refuse.void = refusal;
        plugin.refuse.set_provider = refusal;
        await show(plugin);
        await press(one("void", all("waiting-row")[1]));
        expect(all("allow-command", all("waiting-row")[1])).toHaveLength(2);
        await type(one("provider-field"), "other.example");
        await submit(one("chain-row"));
        // The hosts are those of what was just typed.
        expect(all("allow-command", one("chain-row")).map((command) => words(command))).toEqual([
            "psicl outside allow bridge relay.other.example --via relay",
            "psicl outside allow bridge merkle.other.example --via relay",
        ]);
    });
    it("is not shown for any other refusal", async () => {
        const plugin = full();
        plugin.refuse.receive = "no-provider: no provider of chain bbbbbbbb is entered";
        await show(plugin);
        await press(one("receive", all("waiting-row")[0]));
        expect(one("allow-help")).toBeNull();
    });
});

describe("a chain, wherever it is shown", () => {
    const places = () => [
        one("chain-name", all("waiting-row")[0]),
        one("chain-name", all("sent-row")[0]),
        one("chain-name", one("chain-row")),
        one("chain-name", one("wrapped-row")),
        one("chain-name", one("locked-row")),
    ];
    it("is shown by two things side by side: the name it has proven and the provider entered", async () => {
        const plugin = full();
        await show(plugin);
        for (const place of places()) {
            expect(place).toBeTruthy();
            expect(words(one("chain-attested", place))).toBe("name not confirmed yet");
            expect(words(one("chain-provider", place))).toBe("chain-b.example");
        }
        // With a name proven, and the day it was.
        plugin.names[THERE] = { name: "ChainB", name_time: 1_797_000_000 };
        plugin.changed();
        await settle();
        for (const place of places()) {
            expect(words(one("chain-attested", place))).toBe("calls itself ChainB, as of 2026-12-11");
            expect(words(one("chain-provider", place))).toBe("chain-b.example");
            expect(one("chain-short-id", place)).toBeNull();
        }
        // With no provider.
        delete plugin.providers[THERE];
        plugin.changed();
        await settle();
        for (const place of places()) expect(words(one("chain-provider", place))).toBe("address not known");
    });
    it("never shows its id until details are opened", async () => {
        await show(full());
        expect(document.body.innerHTML).not.toContain(`>${THERE}<`);
        expect(words()).not.toContain(THERE);
        expect(words()).not.toContain(THERE.slice(0, 8));
        expect(all("chain-id")).toHaveLength(0);
        const place = places()[0]!;
        await press(one("chain-details", place));
        expect(words(one("chain-id", place))).toBe(`chain id ${THERE}`);
        // Only where it was asked for.
        expect(all("chain-id")).toHaveLength(1);
        await press(one("chain-details", place));
        expect(all("chain-id")).toHaveLength(0);
    });
    it("never shows a name alone where another chain here uses the same name", async () => {
        const plugin = full();
        plugin.names[THERE] = { name: "ChainB", name_time: 1_797_000_000, same_name: true };
        await show(plugin);
        for (const place of places()) {
            expect(words(one("chain-attested", place))).toBe("calls itself ChainB, as of 2026-12-11");
            expect(words(one("chain-provider", place))).toBe("chain-b.example");
            expect(words(one("chain-short-id", place))).toBe("id bbbbbbbb…");
            expect(words(one("chain-same-name", place))).toBe("Another network here uses the same name.");
            // The provider and the short id first, the name after them.
            expect(words(place)).toBe("chain-b.example · id bbbbbbbb… · calls itself ChainB, as of 2026-12-11 details Another network here uses the same name.");
        }
    });
    it("shows small beside it what the relay app could not say", async () => {
        const plugin = full();
        plugin.problems[THERE] = "the relay app has no word of that chain yet";
        await show(plugin);
        for (const place of places()) expect(words(one("chain-problem", place))).toBe("the relay app has no word of that chain yet");
    });
    it("is asked of the plugin's list, and one by one only for a chain the list does not have", async () => {
        const plugin = full();
        plugin.held.wrapped.push({ token: 8, token_name: "tea", home_chain: THIRD, home_token: 1 });
        await show(plugin);
        expect(plugin.made("chains").length).toBeGreaterThan(0);
        // THERE is in the list (sent to, and a link from); THIRD is only a token's home.
        expect(plugin.made("chain").every((args) => args.chain === THIRD)).toBe(true);
        expect(plugin.made("chain").length).toBeGreaterThan(0);
        expect(plugin.made("provider")).toHaveLength(0);
    });
});

describe("the words on the page", () => {
    /** Every state the page can draw, with refusals that are a person's words. */
    const everything = () => {
        const plugin = new FakePlugin("bob");
        plugin.deposits = [deposit()];
        plugin.waitingRows = [
            waiting(1, STATE.ready),
            waiting(2, STATE.waiting),
            waiting(3, STATE.expired),
            waiting(4, STATE.voided),
            waiting(5, STATE.lost),
            waiting(6, STATE.notSent),
            waiting(7, STATE.notReceived),
            waiting(8, STATE.received),
            waiting(9, STATE.unknown, { problem: "no-provider: none is entered" }),
            waiting(10, STATE.ready, { refused: "its receiver is not an account here" }),
            waiting(11, STATE.ready, { has_body: false, receiver: "" }),
            waiting(12, STATE.ready, { receiver: "" }),
        ];
        plugin.sentRows = [
            progress(0, STATE.sent),
            progress(1, STATE.canTakeBack),
            progress(2, STATE.canTakeBack, { has_body: false }),
            progress(3, STATE.takenBack),
            progress(4, STATE.notSent),
            progress(5, STATE.unknown, { problem: "no such app: relay" }),
            progress(6, STATE.sent, { locked: false, to_chain: THIRD }),
        ];
        plugin.held = {
            wrapped: [{ token: 12, token_name: "cfe", home_chain: THERE, home_token: 7 }],
            locked: [{ token: 7, token_name: "cfe", chain: THERE, amount: "1240.00", units: 124000 }],
        };
        plugin.sentRows.push(progress(7, STATE.sent, { expires: 1_797_000_000 }), progress(8, STATE.sent, { expires: 1_797_000_000, expired: true }));
        plugin.tokens = [
            { token: 7, token_name: "cfe", balance: "120.00", can_send: true, why: "", home_chain: "" },
            { token: 9, token_name: "#9", balance: "5.00", can_send: false, why: "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain", home_chain: "" },
            { token: 12, token_name: "cfe", balance: "3.00", can_send: true, why: "", home_chain: THERE },
        ];
        plugin.providers[THERE] = "chain-b.example";
        plugin.names[THIRD] = { name: "ChainC", name_time: 1_797_000_000, same_name: true };
        plugin.problems[THIRD] = "the relay app has no word of that chain yet";
        return plugin;
    };
    /** What a person reads, without what a link itself spells (its query names its parts). */
    const read = () => {
        const copy = document.body.cloneNode(true) as HTMLElement;
        copy.querySelectorAll('[data-testid="link"]').forEach((link) => link.remove());
        const placeholders = Array.from(copy.querySelectorAll("input"), (input) => input.getAttribute("placeholder") ?? "");
        const labels = Array.from(copy.querySelectorAll("[aria-label]"), (el) => el.getAttribute("aria-label") ?? "");
        return [words(copy), ...placeholders, ...labels].join(" ");
    };
    const NEVER = /\b(body|bodies|record|records|proof|proofs|claim|claims|channel|channels)\b/i;

    it("never say body, record, proof, claim or channel, in any state", async () => {
        const plugin = everything();
        plugin.refuse.take = "chain: the receiver rejects this token";
        plugin.refuse.receive = "not-allowed: relay.chain-b.example is not on your list of outside hosts for bridge";
        plugin.refuse.void = "declined: you did not approve the transaction";
        plugin.refuse.take_back = "chain: the token's issuer has frozen it";
        plugin.refuse.set_provider = "that is not a host";
        plugin.refuse.send = "chain: insufficient balance";
        await show(plugin);
        expect(read()).not.toMatch(NEVER);
        // Every refusal on the screen at once, the help for a host that is not allowed, a link that is none.
        await press(one("take"));
        await press(one("receive"));
        await press(one("void"));
        await press(one("take-back"));
        await submit(one("chain-row"));
        await press(one("token-choice")!.querySelector("input"));
        await submit(section("send"));
        await type(one("link-field"), "not a link");
        await submit(section("waiting"));
        for (const details of all("chain-details")) await press(details);
        expect(all("note").length).toBeGreaterThanOrEqual(6);
        expect(one("allow-help")).toBeTruthy();
        expect(read()).not.toMatch(NEVER);
        expect(words()).toContain("That is not a transfer's link. Paste the whole link the sender gave you.");
    });
    it("never say them after each thing went well either, nor signed out", async () => {
        const plugin = everything();
        await show(plugin);
        await press(one("take"));
        await press(one("void"));
        await press(one("take-back"));
        await submit(one("chain-row"));
        await press(one("token-choice")!.querySelector("input"));
        await type(one("send-to"), `bob@${PROVIDER}`);
        await sendThrough();
        await press(one("copy-link", one("send-receipt")));
        await press(one("forget"));
        expect(read()).not.toMatch(NEVER);
        await act(async () => root?.unmount());
        root = null;
        document.body.innerHTML = "";
        const out = everything();
        out.user = "";
        await show(out, `/receive?from=${THERE}&n=9&body=${SAID}`);
        expect(all("waiting-row")).toHaveLength(1);
        expect(read()).not.toMatch(NEVER);
    });
});

describe("a narrow screen", () => {
    it("breaks a sentence that holds a word as long as a chain's id, under whatever was pressed", async () => {
        // (Seen on a phone's width: the relay app's refusal names a chain by its 64 digits, and the page grew 162 px wider.)
        const plugin = full("alice");
        plugin.refuse.receive = `no-provider: no provider of chain ${THERE} is entered: enter the host of a network that runs it`;
        await show(plugin);
        await press(one("receive"));
        const said = one("note", section("waiting"))?.querySelector("p");
        expect(words(said ?? null)).toContain(THERE);
        expect(said?.getAttribute("class")).toContain("[overflow-wrap:anywhere]");
    });
    it("breaks such a word wherever it is said: the whole page does, not one kind of sentence", async () => {
        // (Seen on a phone's width in a waiting row's own line: “Not known: … the provider entered for chain <64 digits>; …”, 166 px too wide.)
        const plugin = full("alice");
        plugin.waitingRows = [waiting(42, STATE.unknown, { problem: `relay.chain-b.example is not on your list of outside hosts for bridge through relay. It is a host of the provider entered for chain ${THERE}; relay asks two hosts` })];
        await show(plugin);
        expect(words(one("waiting-note"))).toContain(THERE);
        expect(one("bridge")?.getAttribute("class")).toContain("[overflow-wrap:anywhere]");
        // Nothing inside turns it off again.
        expect(document.querySelector('main [class*="overflow-wrap:normal"], main [class*="break-normal"]')).toBeNull();
    });
    it("loses no button: nothing is hidden by width, cut off, or kept from wrapping", async () => {
        const plugin = full("alice");
        plugin.refuse.receive = "not-allowed: relay.chain-b.example is not on your list of outside hosts for bridge";
        await show(plugin);
        await press(one("receive"));
        const buttons = Array.from(document.querySelectorAll("main button"));
        // Take, Receive, Forget x2, Void, Open, Send, Copy link, Take back, Keep, Send back, and "details" for each chain shown.
        for (const label of ["Take into balance", "Receive", "Cancel transfer", "Forget", "Open", "Send", "Copy link", "Take back", "Keep", "Send back", "details"])
            expect(buttons.some((button) => words(button) === label), label).toBe(true);
        for (const button of buttons) {
            // (A button's own label is one line: that is the kit's.)
            expect(button.getAttribute("class") ?? "", words(button)).not.toMatch(/(^|\s)(hidden|sr-only)(\s|$)/);
            for (let el: Element | null = button.parentElement; el && el.tagName !== "MAIN"; el = el.parentElement) {
                const classes = el.getAttribute("class") ?? "";
                // Nothing that shows only from some width on, clips its content, scrolls sideways or refuses to wrap.
                expect(classes, words(button)).not.toMatch(/(^|\s)(hidden|sr-only|truncate|overflow-hidden|overflow-x-\S+|whitespace-nowrap|flex-nowrap)(\s|$)/);
                expect(classes, words(button)).not.toMatch(/(sm|md|lg|xl):(flex|block|inline|grid|table)\b(?!-)/);
                expect(classes, words(button)).not.toMatch(/\bmin-w-\[|\bw-\[\d/);
            }
            // Its row lets it go below what it belongs to.
            const row = button.closest("li, form, h2, [data-testid='chain-name'], [data-testid='signed-out'], [data-testid='send-receipt'], [data-testid='your-address']");
            expect(row, words(button)).toBeTruthy();
            const wraps = (button.parentElement?.getAttribute("class") ?? "").includes("flex-wrap") || button.getAttribute("type") === "submit" && !!button.closest("form");
            expect(wraps, words(button)).toBe(true);
        }
        // What is long breaks instead of widening the page: a link, a command, a chain's id.
        await press(one("chain-details"));
        for (const long of [...all("link"), ...all("allow-command"), ...all("chain-id")])
            expect(long.getAttribute("class")).toContain("break-all");
        expect(all("link").length).toBeGreaterThan(0);
        expect(all("allow-command")).toHaveLength(2);
    });
});

// ---- ASKING THE WALLET (the project's "Asking another app for something") ----

describe("a send the wallet has to ask the person about", () => {
    const NEEDS = "needs-user: tokens Zq3_k-81AbCdEfGh: bridge asks to move 10.00 cfe: that is yours to decide, in tokens";
    const WALLETS = "bridge asks to move 10.00 cfe: that is yours to decide, in tokens";
    const APPROVAL = "https://tokens.chain-a.example/approve.html?request=Zq3_k-81AbCdEfGh&user=alice";
    const HOSTS = "declined: this needs your confirmation, which this client cannot ask for yet";
    const SEND = { method: "send", args: { token: "7", amount: "10", to_chain: THERE, receiver: "bob", days: 3, from: OWN } };
    const DRAFT = "bridge:send-draft:alice";
    const fillSend = async () => {
        await type(one("send-token"), "cfe");
        await type(one("send-amount"), "10");
        await type(one("send-to"), `bob@${PROVIDER}`);
        await type(one("send-days"), "3");
    };
    /** What the page asks of its plugin before the send itself. */
    const FIRST = [{ method: "preview", args: { token: "cfe", amount: "10", receiver: "bob" } }, { method: "use_provider", args: { provider: PROVIDER, chain: THERE } }];
    const form = () => ["send-token", "send-amount", "send-to", "send-days"].map((id) => (one(id) as HTMLInputElement | null)?.value);
    /** The person pressed Send and the wallet asks: the page as it then stands. */
    const asked = async (framed = false) => {
        const plugin = new FakePlugin("alice");
        plugin.refuse.send = NEEDS;
        await show(plugin, "/", framed);
        await fillSend();
        await sendThrough();
        return plugin;
    };

    it("is ONE button on the form, and one call of the plugin for the send itself", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        expect(Array.from(section("send")!.querySelectorAll('button[type="submit"]'), (button) => words(button))).toEqual(["Send"]);
        await fillSend();
        await sendThrough();
        expect(plugin.acts()).toEqual([...FIRST, SEND]);
        expect(left).toEqual([]);
        expect(window.sessionStorage.getItem(DRAFT)).toBeNull();
    });

    it("shows the wallet's own sentence, says what happens next, and keeps what was entered", async () => {
        const plugin = await asked();
        expect(plugin.acts()).toEqual([...FIRST, SEND]);
        // The wallet's sentence, without the kind and the id; it is not a refusal.
        expect(notes(section("send"))).toEqual([[WALLETS, false]]);
        expect(words(one("needs-you"))).toBe("You are taken to your wallet to decide, and brought back here. What you entered is kept. Decide in your wallet");
        expect(one("needs-you")!.dataset).toMatchObject({ app: "tokens" });
        // Nothing left by itself, the form is as typed, and it is kept for this account.
        expect(left).toEqual([]);
        expect(form()).toEqual(["cfe", "10", `bob@${PROVIDER}`, "3"]);
        // (With when it was kept: one kept long ago is not sent by itself.)
        expect(JSON.parse(window.sessionStorage.getItem(DRAFT)!)).toEqual({ token: "cfe", id: 7, amount: "10", chain: THERE, provider: PROVIDER, receiver: "bob", days: "3", from: OWN, label: "cfe", again: false, at: expect.any(Number) });
        expect(one("send-receipt")).toBeNull();
    });

    it("AS THE TOP WINDOW the button goes to the wallet's approval page: the request and the account, nothing else", async () => {
        await asked();
        await press(one("decide-in-wallet"));
        expect(left).toEqual([APPROVAL]);
    });


    it("BACK FROM THE WALLET the form is as it was left, the address is the page's own, and the send is asked again ONCE by itself", async () => {
        const first = await asked();
        expect(first.made("send")).toHaveLength(1);
        await again();
        // The wallet returned the person to the path it had on record (it may add a hint, which is not read).
        const plugin = new FakePlugin("alice");
        await show(plugin, "/?back=send&status=approved");
        expect(`${window.location.pathname}${window.location.search}`).toBe("/send");
        expect(form()).toEqual(["cfe", "10", `bob@${PROVIDER}`, "3"]);
        // ASKED AGAIN, THE SAME, with no press; and it went through.
        expect(plugin.acts()).toEqual([SEND]);
        // Sent; and since this page did not open the other network's window itself (it came back from the
        // wallet), it waits for that window to say it is there: none does here, so what to press is said.
        expect(notes(section("send"))).toEqual([
            ["Sent 10 cfe to bob@chain-b.example.", false],
            ["To finish, press “Finish on chain-b.example” on the transfer below: the window of chain-b.example is closed.", false],
        ]);
        expect(words(one("link", one("send-receipt")))).toBe(linkOf(HERE, 0));
        expect(window.sessionStorage.getItem(DRAFT)).toBeNull();
        // A reload sends nothing again.
        await again();
        const reloaded = new FakePlugin("alice");
        await show(reloaded, "/");
        expect(reloaded.acts()).toEqual([]);
    });

    it("back, and DECLINED in the wallet: the plugin's sentence, and nothing more is asked", async () => {
        await asked();
        await again();
        const plugin = new FakePlugin("alice");
        plugin.refuse.send = "declined: You declined it in your wallet. Nothing was sent.";
        await show(plugin, "/?back=send");
        expect(plugin.made("send")).toHaveLength(1);
        expect(notes(section("send"))).toEqual([["You declined it in your wallet. Nothing was sent.", true]]);
        expect(one("decide-in-wallet")).toBeNull();
        expect(left).toEqual([]);
        expect(form()).toEqual(["cfe", "10", `bob@${PROVIDER}`, "3"]);
        expect(window.sessionStorage.getItem(DRAFT)).toBeNull();
    });

    it("back, and the wallet STILL asks: the same button, and no second try by itself", async () => {
        await asked();
        await again();
        const plugin = new FakePlugin("alice");
        plugin.refuse.send = NEEDS;
        await show(plugin, "/?back=send");
        // Tried once by itself; the wallet asks again; the button is there again.
        expect(plugin.made("send")).toHaveLength(1);
        expect(notes(section("send"))).toEqual([[WALLETS, false]]);
        await press(one("decide-in-wallet"));
        expect(left).toEqual([APPROVAL]);
        await again();
        // BACK A SECOND TIME: the form is restored and NOTHING is sent by itself; the person presses.
        const second = new FakePlugin("alice");
        await show(second, "/?back=send");
        expect(second.made("send")).toHaveLength(0);
        expect(form()).toEqual(["cfe", "10", `bob@${PROVIDER}`, "3"]);
        expect(notes(section("send"))).toEqual([["Your wallet still asks. After you have decided there, press Send.", false]]);
        // (Pressed, it is checked with the other chain again before it is sent.)
        await sendThrough();
        expect(second.acts()).toEqual([...FIRST, SEND]);
    });

    it("back, the wallet APPROVED, and the browser host cannot sign for two apps yet: said plainly", async () => {
        await asked();
        await again();
        const plugin = new FakePlugin("alice");
        plugin.refuse.send = HOSTS;
        await show(plugin, "/?back=send");
        expect(plugin.made("send")).toHaveLength(1);
        expect(notes(section("send"))).toEqual([["Your wallet approved it, but this browser cannot sign it yet: a transaction that two apps add to. It works in the terminal client today.", true]]);
        expect(one("decide-in-wallet")).toBeNull();
        expect(form()).toEqual(["cfe", "10", `bob@${PROVIDER}`, "3"]);
    });

    // THE FAULT: a send kept long ago was sent by itself whenever the return address was opened.
    it("back MORE THAN TEN MINUTES after the press: the form is filled as it was left, nothing is sent, and the person is told to press Send", async () => {
        await asked();
        await again();
        const now = Date.now();
        const later = vi.spyOn(Date, "now").mockReturnValue(now + 10 * 60 * 1000 + 5000);
        try {
            const plugin = new FakePlugin("alice");
            await show(plugin, "/?back=send");
            expect(plugin.acts()).toEqual([]);
            expect(form()).toEqual(["cfe", "10", `bob@${PROVIDER}`, "3"]);
            expect(notes(section("send"))).toEqual([["That was more than ten minutes ago. Check the form and press Send.", false]]);
            expect(window.sessionStorage.getItem(DRAFT)).toBeNull();
        } finally {
            later.mockRestore();
        }
    });

    it("the return address with nothing kept (another tab, another account) sends nothing", async () => {
        window.sessionStorage.setItem("bridge:send-draft:bob", JSON.stringify({ token: "cfe", amount: "10", chain: THERE, receiver: "carol", days: "3" }));
        const plugin = new FakePlugin("alice");
        await show(plugin, "/?back=send");
        expect(plugin.acts()).toEqual([]);
        expect(`${window.location.pathname}${window.location.search}`).toBe("/send");
        expect(notes(section("send"))).toEqual([]);
        // Another account's draft is not read, and not removed.
        expect(window.sessionStorage.getItem("bridge:send-draft:bob")).toBeTruthy();
    });

    it("any other refusal is a refusal as before: red, its own words, no button, nothing kept", async () => {
        const plugin = new FakePlugin("alice");
        plugin.refuse.send = "chain: the token's issuer has frozen it";
        await show(plugin);
        await fillSend();
        await sendThrough();
        expect(notes(section("send"))).toEqual([["the token's issuer has frozen it", true]]);
        expect(one("decide-in-wallet")).toBeNull();
        expect(window.sessionStorage.getItem(DRAFT)).toBeNull();
    });
});

describe("out of what the bridge holds into the balance: the wallet is asked", () => {
    const NEEDS = "needs-user: tokens Acc3pt_0123456789: bridge asks to have you hold #12: that is yours to decide, in tokens";
    const WALLETS = "bridge asks to have you hold #12: that is yours to decide, in tokens";
    it("take, take back and receive are one call each, and nothing leaves for the wallet's pages", async () => {
        const plugin = full("alice");
        await show(plugin);
        expect(words(one("deposit"))).toBe("2.00 cfe Take into balance");
        await press(one("take"));
        await press(one("take-back"));
        await press(one("receive"));
        expect(plugin.acts().map((call) => call.method)).toEqual(["take", "take_back", "receive"]);
        expect(left).toEqual([]);
    });
    it("TAKE that the wallet has to ask about: the wallet's own sentence and one button to the wallet's approval page, nothing by itself", async () => {
        const plugin = full("alice");
        plugin.refuse.take = NEEDS;
        await show(plugin);
        await press(one("take"));
        expect(plugin.made("take")).toEqual([{ token: 12 }]);
        // Not a refusal: the wallet's sentence, without the kind and the id.
        expect(notes(section("received"))).toEqual([[WALLETS, false]]);
        expect(one("needs-you", section("received"))!.dataset).toMatchObject({ app: "tokens" });
        // (Nothing was typed for a take: nothing is said to be kept.)
        expect(words(one("needs-you", section("received")))).toBe("You are taken to your wallet to decide, and brought back here. Decide in your wallet");
        expect(left).toEqual([]);
        await press(one("decide-in-wallet", section("received")));
        expect(left).toEqual(["https://tokens.chain-a.example/approve.html?request=Acc3pt_0123456789&user=alice"]);
        // What is held stays listed.
        expect(words(one("deposit"))).toBe("2.00 cfe Take into balance");
    });
    const TAKE = "bridge:take:alice";
    /** The person pressed Take and the wallet asks: what the page then keeps. */
    const pressedTake = async () => {
        const first = full("alice");
        first.refuse.take = NEEDS;
        await show(first);
        await press(one("take"));
        expect(first.made("take")).toEqual([{ token: 12 }]);
        await again();
    };
    // THE FAULT: `/?back=take-<token>` called the plugin's `take` for the token the ADDRESS named, on load, with no press.
    it("THE RETURN ADDRESS WITH NOTHING KEPT takes nothing: no take was pressed here, and the address is only cleaned", async () => {
        const plugin = full("alice");
        await show(plugin, "/?back=take-12&status=approved");
        expect(plugin.made("take")).toEqual([]);
        expect(plugin.acts()).toEqual([]);
        expect(`${window.location.pathname}${window.location.search}`).toBe("/send");
        expect(notes(section("received"))).toEqual([]);
        expect(words(one("deposit"))).toBe("2.00 cfe Take into balance");
    });
    it("BACK FROM THE WALLET after the person's own press: the take THEY pressed is asked again ONCE by itself, whatever token the address names; the address is the page's own, and a second return takes nothing", async () => {
        await pressedTake();
        expect(window.sessionStorage.getItem(TAKE)).toBeTruthy();
        const plugin = full("alice");
        // (The address names another token: it is not read.)
        await show(plugin, "/?back=take-999&status=approved");
        expect(`${window.location.pathname}${window.location.search}`).toBe("/send");
        expect(plugin.acts()).toEqual([{ method: "take", args: { token: 12 } }]);
        expect(notes(section("received"))).toEqual([["2.00 cfe is in your balance.", false]]);
        expect(window.sessionStorage.getItem(TAKE)).toBeNull();
        await again();
        const second = full("alice");
        await show(second, "/?back=take-12");
        expect(second.acts()).toEqual([]);
        await again();
        const reloaded = full("alice");
        await show(reloaded, "/");
        expect(reloaded.acts()).toEqual([]);
    });
    it("a take kept for ANOTHER account is not started, and not removed", async () => {
        await pressedTake();
        const plugin = full("bob");
        await show(plugin, "/?back=take-12");
        expect(plugin.acts()).toEqual([]);
        expect(window.sessionStorage.getItem(TAKE)).toBeTruthy();
    });
    it("back MORE THAN TEN MINUTES after the press: nothing is taken, the address is cleaned, and what is kept is gone", async () => {
        await pressedTake();
        const now = Date.now();
        const later = vi.spyOn(Date, "now").mockReturnValue(now + 10 * 60 * 1000 + 5000);
        try {
            const plugin = full("alice");
            await show(plugin, "/?back=take-12");
            expect(plugin.acts()).toEqual([]);
            expect(`${window.location.pathname}${window.location.search}`).toBe("/send");
            expect(window.sessionStorage.getItem(TAKE)).toBeNull();
            expect(words(one("deposit"))).toBe("2.00 cfe Take into balance");
        } finally {
            later.mockRestore();
        }
    });
    it("back, and the wallet asks the second thing (to bring it home, after holding it): its sentence and the button again, and the take is kept again for that return", async () => {
        await pressedTake();
        const plugin = full("alice");
        plugin.refuse.take = "needs-user: tokens H0me_0123456789ab: bridge asks to move 2.00 #12: that is yours to decide, in tokens";
        await show(plugin, "/?back=take-12");
        expect(plugin.made("take")).toHaveLength(1);
        expect(notes(section("received"))).toEqual([["bridge asks to move 2.00 #12: that is yours to decide, in tokens", false]]);
        expect(one("needs-you", section("received"))!.dataset).toMatchObject({ app: "tokens" });
        expect(window.sessionStorage.getItem(TAKE)).toBeTruthy();
    });
    it("a take that went through, or was refused, keeps nothing", async () => {
        const plugin = full("alice");
        await show(plugin);
        await press(one("take"));
        expect(window.sessionStorage.getItem(TAKE)).toBeNull();
    });
    it("declined in the wallet, or refused: red, in its own words, and it stays listed", async () => {
        const plugin = full("alice");
        plugin.refuse.take = "declined: You declined it in your wallet. It stays held for you by the bridge.";
        await show(plugin);
        await press(one("take"));
        expect(notes(section("received"))).toEqual([["You declined it in your wallet. It stays held for you by the bridge.", true]]);
        expect(one("decide-in-wallet", section("received"))).toBeNull();
        expect(words(one("deposit"))).toBe("2.00 cfe Take into balance");
    });
    it("has no link to the wallet's deposit or withdraw pages, no step buttons and none of their words", async () => {
        const plugin = full("alice");
        await show(plugin);
        expect(document.body.innerHTML).not.toMatch(/\/deposit|\/withdraw|custodian=/);
        for (const id of ["why-two-steps", "put-in", "send-it"]) expect(one(id), id).toBeNull();
        expect(words()).not.toMatch(/two steps|put in at your wallet|Take it into your balance at your wallet/i);
    });
});

describe("a chain's name", () => {
    it("is proven on the press of “Confirm its name”, offered only where none is proven", async () => {
        const plugin = full("bob");
        await show(plugin);
        expect(words(one("prove-name", one("chain-row")))).toBe("Confirm its name");
        await press(one("prove-name"));
        expect(plugin.acts()).toEqual([{ method: "prove_name", args: { chain: THERE } }]);
        expect(notes(one("chain-row"))).toEqual([["Its name is confirmed here now.", false]]);
        expect(words(one("chain-attested", one("chain-row")))).toBe("calls itself network, as of 2026-12-11");
        expect(one("prove-name")).toBeNull();
    });
    it("that cannot be proven from a page says why, with the hosts to allow where that is why", async () => {
        const plugin = full("bob");
        plugin.refuse.prove_name = "not-allowed: relay.chain-b.example is not on your list of outside hosts for bridge through relay";
        await show(plugin);
        await press(one("prove-name"));
        expect(notes(one("chain-row"))).toEqual([["relay.chain-b.example is not on your list of outside hosts for bridge through relay", true]]);
        expect(all("allow-command", one("chain-row")).map((command) => words(command))).toEqual([
            "psicl outside allow bridge relay.chain-b.example --via relay",
            "psicl outside allow bridge merkle.chain-b.example --via relay",
        ]);
        plugin.refuse.prove_name = "not-ready: that chain has proven no name yet";
        await press(one("prove-name"));
        expect(notes(one("chain-row"))).toEqual([["not-ready: that chain has proven no name yet", true]]);
        expect(one("allow-help")).toBeNull();
    });
});
