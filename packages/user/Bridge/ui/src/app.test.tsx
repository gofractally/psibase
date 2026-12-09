// @vitest-environment happy-dom
//
// The page itself over the plugin mocked at its API: what each section
// draws from what the plugin answers, the one plugin call each button
// makes, and a refusal shown in red in its own words.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { STATE } from "@/lib/plugin";
import { FakePlugin, HERE, SAID, THERE, THIRD, deposit, linkOf, progress, waiting } from "@/test/fake-plugin";

import { App } from "./app";

// The account menu is the host's, not this app's.
vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: () => {} }) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | null = null;
let copied: string[] = [];

const settle = async () => {
    for (let i = 0; i < 30; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
/** Where the page left for (the wallet's pages), in the order it did. */
let left: string[] = [];
/** The page's own address in these tests: the bridge's host of a network. */
const ORIGIN = "https://bridge.chain-a.example";
/**
 * Draws the page. `twoSteps`: the wallet confirms on its own pages
 * (`lib/mode.ts`); false, the one-transaction mode, which is what the
 * tests of the sections below are written in.
 */
const show = async (plugin: FakePlugin, address = "/", twoSteps = false) => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${ORIGIN}${address}`);
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(<App plugin={plugin} twoSteps={twoSteps} leave={(to) => left.push(to)} />));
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

/** Somebody with something in every section. */
const full = (user = "bob") => {
    const plugin = new FakePlugin(user);
    plugin.deposits = [deposit(12, "2.00", "wrapped CFE")];
    plugin.waitingRows = [waiting(42, STATE.ready), waiting(40, STATE.expired, { amount: "4.00", token_name: "wrapped TEA" })];
    plugin.sentRows = [progress(0, STATE.sent), progress(1, STATE.canTakeBack)];
    plugin.held = {
        wrapped: [{ token: 12, token_name: "wrapped CFE", home_chain: THERE, home_token: 7 }],
        locked: [{ token: 7, token_name: "CFE", chain: THERE, amount: "1240.00", units: 124000 }],
    };
    plugin.providers[THERE] = "chain-b.example";
    return plugin;
};

beforeEach(() => {
    document.body.innerHTML = "";
    copied = [];
    left = [];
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
        expect(Array.from(document.querySelectorAll("h2"), (h) => words(h))).toEqual([
            "Received, not yet in your balance",
            "Waiting for you",
            "Send to another chain",
            "On its way",
            "Other chains",
            "Your tokens from other chains",
            "Locked here for other chains",
        ]);
        expect(words(one("whoami"))).toBe("bob");
    });

    it("draws each section from what the plugin answers", async () => {
        await show(full());
        expect(words(one("deposit"))).toBe("2.00 wrapped CFE Take into balance");
        const rows = all("waiting-row");
        expect(rows.map((row) => [row.dataset.seq, row.dataset.state])).toEqual([["42", "ready"], ["40", "expired"]]);
        expect(words(rows[0])).toContain("10.00 wrapped CFE for bob");
        expect(words(rows[0])).toContain("number 42, from name not proven yet · chain-b.example");
        expect(words(one("waiting-note", rows[0]))).toBe("Ready.");
        expect(words(one("waiting-note", rows[1]))).toBe("Expired, not received. Void it; its sender then takes it back.");
        const sent = all("sent-row");
        expect(words(sent[0])).toContain("10.00 CFE to bob");
        expect(words(sent[0])).toContain("number 0, to name not proven yet · chain-b.example");
        expect(all("chain-row").map((row) => row.dataset.chain)).toEqual([THERE]);
        expect(words(one("wrapped-row"))).toContain("wrapped CFE token 7 at home. Home: name not proven yet · chain-b.example");
        expect(words(one("locked-row"))).toContain("1240.00 CFE For name not proven yet · chain-b.example");
    });

    it("reads everything again when the plugin says something changed", async () => {
        const plugin = full();
        await show(plugin);
        expect(all("deposit")).toHaveLength(1);
        plugin.deposits.push(deposit(8, "7.00", "wrapped TEA"));
        plugin.changed();
        await settle();
        expect(all("deposit").map((row) => words(row.querySelector("p")))).toEqual(["2.00 wrapped CFE", "7.00 wrapped TEA"]);
    });

    it("signed out, shows what anybody may see and says to sign in", async () => {
        const plugin = full("");
        await show(plugin);
        expect(words(one("signed-out"))).toBe("Sign in Sign in to send, and to receive what waits for you.");
        expect(one("header-sign-in")).toBeTruthy();
        // The account's own sections are not there; what is here for anybody is.
        expect(section("received")).toBeNull();
        expect(section("send")).toBeNull();
        expect(section("sent")).toBeNull();
        expect(words(one("wrapped-row"))).toContain("wrapped CFE");
        expect(one("send-back")).toBeNull();
        expect(words(section("waiting"))).toContain("No transfer you were given is waiting. Open one by its link.");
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
        expect(notes(section("received"))).toEqual([["2.00 wrapped CFE is in your balance.", false]]);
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
        expect(notes(section("waiting"))).toEqual([["Received: 10.00 wrapped CFE is in your balance.", false]]);
    });
    it("voids an expired one, and says what happens next", async () => {
        const plugin = full();
        await show(plugin);
        const row = all("waiting-row")[1];
        expect(one("receive", row)).toBeNull();
        await press(one("void", row));
        expect(plugin.acts()).toEqual([{ method: "void", args: { from_chain: THERE, seq: 40 } }]);
        const after = all("waiting-row")[1];
        expect(notes(after)).toEqual([["Voided. The chain it came from is sent word of it, and the sender takes the transfer back there once that word is received.", false]]);
        expect(words(one("waiting-note", after))).toBe("Voided: it was not received in time. Its sender takes it back.");
    });
    it("forgets one", async () => {
        const plugin = full();
        await show(plugin);
        await press(one("forget", all("waiting-row")[0]));
        expect(plugin.acts()).toEqual([{ method: "forget_link", args: { from_chain: THERE, seq: 42 } }]);
        expect(notes(section("waiting"))).toEqual([["Transfer number 42 is no longer shown here. It can still be received by its link.", false]]);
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
        expect(words(rows[2])).toContain("Not a transfer: that chain's word that a transfer sent from here was not received in time.");
        expect(words(one("waiting-note", rows[3]))).toBe("Not received here yet. Enter where that chain is reached under “Other chains”, to see more and to receive it.");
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
        expect(words(all("waiting-row")[0])).toContain("10.00 wrapped CFE for bob");
        expect(notes(section("waiting"))).toEqual([["Sign in to keep it in this list, and to receive it.", false]]);
        await press(one("forget"));
        expect(plugin.acts()).toHaveLength(1);
        expect(all("waiting-row")).toHaveLength(0);
    });
    it("that opens the page, signed in, is kept, and the address is the page's own again", async () => {
        const plugin = new FakePlugin("bob");
        await show(plugin, `/receive?from=${THERE}&n=9&body=${SAID}`);
        expect(plugin.acts()).toEqual([{ method: "add_link", args: { from_chain: THERE, seq: 9, body: SAID } }]);
        expect(all("waiting-row").map((row) => row.dataset.seq)).toEqual(["9"]);
        expect(window.location.pathname + window.location.search).toBe("/");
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

describe("send to another chain", () => {
    const fill = async (chain: string | null) => {
        await type(one("send-token"), "cfe");
        await type(one("send-amount"), "10");
        if (chain !== null) await type(one("send-chain"), chain);
        await type(one("send-receiver"), "bob");
    };
    it("sends with one call, then shows the plugin's words and the link to copy", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        expect(words(one("take-back-after"))).toBe("If it is not received in 7 days you can take it back.");
        await fill(THERE);
        await type(one("send-days"), "3");
        expect(words(one("take-back-after"))).toBe("If it is not received in 3 days you can take it back.");
        await submit(section("send"));
        expect(plugin.acts()).toEqual([{ method: "send", args: { token: "cfe", amount: "10", to_chain: THERE, receiver: "bob", days: 3 } }]);
        const said = notes(section("send"));
        expect(said).toHaveLength(1);
        expect(said[0][1]).toBe(false);
        expect(said[0][0]).toContain("10 CFE is locked here. bob receives 10 wrapped CFE");
        // THE LINK, whole, and "Copy link".
        const receipt = one("send-receipt");
        expect(words(one("link", receipt))).toBe(linkOf(HERE, 0));
        await press(one("copy-link", receipt));
        expect(copied).toEqual([linkOf(HERE, 0)]);
        expect(notes(receipt)).toEqual([["Copied.", false]]);
        expect(words(one("open-it-there", receipt))).toBe("Open this on the other chain's bridge page.");
        // It is on its way, below.
        expect(all("sent-row").map((row) => row.dataset.seq)).toEqual(["0"]);
    });
    it("gives seven days where the field is left empty, and does not send what is no number", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await fill(THERE);
        await type(one("send-days"), "");
        await submit(section("send"));
        expect(plugin.made("send")).toEqual([{ token: "cfe", amount: "10", to_chain: THERE, receiver: "bob", days: 7 }]);
        await type(one("send-days"), "a week");
        await submit(section("send"));
        expect(plugin.made("send")).toHaveLength(1);
        expect(notes(section("send"))).toEqual([["a transfer is given 1 to 22 days to be received", true]]);
        // A number the plugin refuses is the plugin's to refuse.
        plugin.refuse.send = "a transfer is given 1 to 22 days to be received";
        await type(one("send-days"), "23");
        await submit(section("send"));
        expect(plugin.made("send")[1]).toMatchObject({ days: 23 });
        expect(notes(section("send"))).toEqual([["a transfer is given 1 to 22 days to be received", true]]);
    });
    it("shows a refusal in red, in the service's words, and keeps what was typed", async () => {
        const plugin = new FakePlugin("alice");
        plugin.refuse.send = "chain: insufficient balance";
        await show(plugin);
        await fill(THERE);
        await submit(section("send"));
        expect(notes(section("send"))).toEqual([["insufficient balance", true]]);
        expect(one("send-receipt")).toBeNull();
        expect((one("send-amount") as HTMLInputElement).value).toBe("10");
    });
    it("offers the chains the person already has to do with, each by its name and its provider, and another chain", async () => {
        const plugin = full("alice");
        plugin.sentRows.push(progress(2, STATE.sent, { to_chain: THIRD }));
        await show(plugin);
        const choices = all("chain-choice", section("send"));
        expect(choices.map((choice) => choice.dataset.chain)).toEqual([THERE, THIRD, "other"]);
        expect(words(choices[0])).toBe("name not proven yet · chain-b.example details");
        expect(words(choices[1])).toBe("name not proven yet · no provider entered details");
        expect(words(choices[2])).toBe("another chain");
        // One of them chosen: its id is what is sent, and no id is typed.
        await press(choices[0].querySelector("input"));
        expect(one("send-chain")).toBeNull();
        await fill(null);
        await submit(section("send"));
        expect(plugin.made("send")).toEqual([{ token: "cfe", amount: "10", to_chain: THERE, receiver: "bob", days: 7 }]);
    });
    it("is filled in by “Send back” with the wrapped token and its home chain", async () => {
        const plugin = full("alice");
        await show(plugin);
        await press(one("send-back"));
        expect((one("send-token") as HTMLInputElement).value).toBe("12");
        expect((all("chain-choice", section("send"))[0].querySelector("input") as HTMLInputElement).checked).toBe(true);
        expect(plugin.acts()).toEqual([]);
        await type(one("send-amount"), "1");
        await type(one("send-receiver"), "carol");
        await submit(section("send"));
        expect(plugin.made("send")).toEqual([{ token: "12", amount: "1", to_chain: THERE, receiver: "carol", days: 7 }]);
    });
});

describe("the token to send", () => {
    const TOKENS = [
        { token: 7, token_name: "CFE", balance: "120.00", can_send: true, why: "", home_chain: "" },
        { token: 9, token_name: "#9", balance: "5.00", can_send: false, why: "only a token its issuer can no longer take back (unrecallable) can be sent to another chain", home_chain: "" },
        { token: 12, token_name: "wrapped TEA", balance: "3.00", can_send: true, why: "", home_chain: THIRD },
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
        expect(choices.map((choice) => words(choice.querySelector("label")))).toEqual(["CFE you have 120.00", "#9 you have 5.00", "wrapped TEA you have 3.00"]);
        // No text field for the token where there is a list.
        expect(one("send-token")).toBeNull();
        expect(one("balances-not-seen")).toBeNull();
        // Chosen, its NUMBER is what the plugin is given.
        await press(choices[0].querySelector("input"));
        await type(one("send-amount"), "10");
        await type(one("send-chain"), THERE);
        await type(one("send-receiver"), "bob");
        await submit(section("send"));
        expect(plugin.made("send")).toEqual([{ token: "7", amount: "10", to_chain: THERE, receiver: "bob", days: 7 }]);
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
    it("of another chain goes only home: choosing it chooses the chain, and no other is offered", async () => {
        const plugin = withTokens();
        plugin.providers[THIRD] = "chain-c.example";
        await show(plugin);
        // Before: the chains the person has to do with, and another.
        expect(all("chain-choice", section("send")).map((choice) => choice.dataset.chain)).toContain("other");
        await press(all("token-choice", section("send"))[2].querySelector("input"));
        const chains = all("chain-choice", section("send"));
        expect(chains.map((choice) => choice.dataset.chain)).toEqual([THIRD]);
        expect((chains[0].querySelector("input") as HTMLInputElement).checked).toBe(true);
        expect(words(chains[0])).toBe("name not proven yet · chain-c.example details");
        expect(one("send-chain")).toBeNull();
        await type(one("send-amount"), "1");
        await type(one("send-receiver"), "carol");
        await submit(section("send"));
        expect(plugin.made("send")).toEqual([{ token: "12", amount: "1", to_chain: THIRD, receiver: "carol", days: 7 }]);
        // A token of this chain chosen again: the chains are offered again.
        await press(all("token-choice", section("send"))[0].querySelector("input"));
        expect(all("chain-choice", section("send")).map((choice) => choice.dataset.chain)).toContain("other");
    });
    it("is chosen by “Send back”, with its home chain", async () => {
        const plugin = withTokens();
        plugin.held.wrapped = [{ token: 12, token_name: "wrapped TEA", home_chain: THIRD, home_token: 1 }];
        await show(plugin);
        await press(one("send-back"));
        const choices = all("token-choice", section("send"));
        expect(choices.map((choice) => (choice.querySelector("input") as HTMLInputElement).checked)).toEqual([false, false, true]);
        expect(all("chain-choice", section("send")).map((choice) => choice.dataset.chain)).toEqual([THIRD]);
    });
    it("cannot be listed until the wallet lets the bridge see the balances: said, with the button that asks", async () => {
        const plugin = full("alice");
        plugin.tokens = TOKENS;
        plugin.granted = false;
        await show(plugin);
        expect(words(one("balances-not-seen"))).toBe("The bridge cannot see your balances yet. Let the bridge see your balances");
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
        expect(notes(section("send"))).toEqual([["You did not let the bridge see your balances: name the token by its symbol or its number.", false]]);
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
    it("sends the person to the wallet's own page where the wallet asks them, and says to press again", async () => {
        const plugin = full("alice");
        plugin.tokens = TOKENS;
        plugin.granted = false;
        // The wallet has put its question on record and answers that the person must decide.
        plugin.refuse.ask_balances = "needs-user: tokens r41: bridge asks to read your balances";
        const opened: unknown[][] = [];
        const open = window.open;
        window.open = ((...args: unknown[]) => (opened.push(args), null)) as typeof window.open;
        window.history.replaceState(null, "", "/");
        try {
            await show(plugin);
            await press(one("ask-balances"));
            // THE WALLET'S APPROVAL PAGE, on the wallet's own host of this network, in another tab.
            const host = window.location.host.split(".").slice(1).join(".");
            expect(opened).toEqual([[`${window.location.protocol}//tokens.${host}/approve.html?request=r41&user=alice`, "_blank", "noopener"]]);
            expect(notes(section("send"))).toEqual([["Decide in your wallet (opened in another tab), then press the button again.", false]]);
            // Decided there (granted): the same button, pressed again, has the list.
            delete plugin.refuse.ask_balances;
            await press(one("ask-balances"));
            expect(opened).toHaveLength(1);
            expect(all("token-choice", section("send"))).toHaveLength(3);
        } finally {
            window.open = open;
        }
    });
    it("says so where the person holds nothing, and still takes a name", async () => {
        const plugin = full("alice");
        plugin.tokens = [];
        await show(plugin);
        expect(words(section("send"))).toContain("You hold no token here. Name one by its symbol or its number if that is wrong.");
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
            progress(6, STATE.sent, { locked: false, token_name: "wrapped CFE" }),
        ];
        plugin.providers[THERE] = "chain-b.example";
        return plugin;
    };
    it("says of each transfer what this chain knows, and offers what can be done", async () => {
        await show(states());
        const rows = all("sent-row");
        expect(rows.map((row) => words(one("sent-note", row)))).toEqual([
            "Sent. It arrives when somebody receives it there with the link below. This chain is not told when it has: ask the receiver.",
            "It was not received in time and was voided there.",
            "It was not received in time and was voided there. To take it back this device needs the transfer's link, which it does not have: the device it was sent from has it.",
            "It was not received in time, and you took it back.",
            "This chain does not show this transfer as sent yet.",
            "Whether it was sent could not be read: no such app: relay",
            "Sent. It arrives when somebody receives it there with the link below. This chain is not told when it has: ask the receiver.",
        ]);
        expect(all("step", rows[0]).map((step) => words(step))).toEqual(["(1) Locked here done", "(2) Received on that chain this chain is not told"]);
        expect(all("step", rows[1]).map((step) => words(step))).toEqual(["(1) Locked here done", "(2) Received on that chain not received in time"]);
        expect(all("step", rows[6]).map((step) => words(step))[0]).toBe("(1) Wrapped token on its way home from here done");
        // The link and "Copy link" only while it can still be received with it.
        expect(rows.map((row) => !!one("link", row))).toEqual([true, false, false, false, false, false, true]);
        expect(rows.map((row) => !!one("copy-link", row))).toEqual([true, false, false, false, false, false, true]);
        expect(words(one("link", rows[0]))).toBe(linkOf(HERE, 0));
        expect(words(rows[0])).toContain("Anyone can receive it on that chain with this link, until it expires. Without the link it can be neither received nor taken back: keep it.");
        // "Take back" only where it was voided there AND this device has the link.
        expect(rows.map((row) => !!one("take-back", row))).toEqual([false, true, false, false, false, false, false]);
    });
    it("says plainly how a transfer that was not received comes back", async () => {
        await show(states());
        expect(words(section("sent"))).toContain(
            "A transfer that is not received in time is first voided on the other chain: anybody can do that, from that chain's bridge page or with the carrier program. This chain is then told, and only then can you take it back here.",
        );
    });
    it("takes one back with one call", async () => {
        const plugin = states();
        await show(plugin);
        await press(one("take-back"));
        expect(plugin.acts()).toEqual([{ method: "take_back", args: { to_chain: THERE, seq: 1 } }]);
        const row = all("sent-row")[1];
        expect(notes(row)).toEqual([["Taken back: 10.00 CFE is in your balance again.", false]]);
        expect(words(one("sent-note", row))).toBe("It was not received in time, and you took it back.");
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
        expect(words(one("open-it-there", row))).toBe("Open this on the other chain's bridge page.");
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
            "It could be received until 2026-12-11. If it was not, it is first voided on the other chain; this chain is then told, and you take it back here.",
            null,
            null,
        ]);
        // EXPIRED IS NOT YET TAKEN BACK: no button until this chain was told it was voided there.
        expect(rows.map((row) => !!one("take-back", row))).toEqual([false, false, false, true]);
    });
    it("says so where nothing was sent", async () => {
        await show(new FakePlugin("alice"));
        expect(words(section("sent"))).toContain("Nothing you sent from this device is on its way.");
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
        expect(notes(one("chain-row"))).toEqual([["Kept: that chain is reached through chain-b.example:8443.", false]]);
        // And every place that shows the chain shows the new host.
        expect(all("chain-provider").every((el) => words(el) === "chain-b.example:8443")).toBe(true);
        // Emptied: none is kept.
        await type(one("provider-field", one("chain-row")), "");
        await submit(one("chain-row"));
        expect(plugin.made("set_provider")[1]).toEqual({ chain: THERE, root: "" });
        expect(notes(one("chain-row"))).toEqual([["No provider is kept for that chain now.", false]]);
        expect(all("chain-provider").every((el) => words(el) === "no provider entered")).toBe(true);
    });
    it("says why a provider is needed, and that none is listed before a chain is known", async () => {
        await show(new FakePlugin("bob"));
        expect(words(section("chains"))).toContain("two of its hosts (relay. and merkle. before that address) must be on your list of outside hosts for the bridge.");
        expect(words(section("chains"))).toContain("None yet: a chain is listed here once you send to it or open a link from it.");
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
            "clpsi outside allow bridge relay.chain-b.example --via relay",
            "clpsi outside allow bridge merkle.chain-b.example --via relay",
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
            "clpsi outside allow bridge relay.other.example --via relay",
            "clpsi outside allow bridge merkle.other.example --via relay",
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
        one("chain-name", all("chain-choice", section("send"))[0]),
        one("chain-name", one("chain-row")),
        one("chain-name", one("wrapped-row")),
        one("chain-name", one("locked-row")),
    ];
    it("is shown by two things side by side: the name it has proven and the provider entered", async () => {
        const plugin = full();
        await show(plugin);
        for (const place of places()) {
            expect(place).toBeTruthy();
            expect(words(one("chain-attested", place))).toBe("name not proven yet");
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
        for (const place of places()) expect(words(one("chain-provider", place))).toBe("no provider entered");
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
            expect(words(one("chain-same-name", place))).toBe("Another chain here uses the same name.");
            // The provider and the short id first, the name after them.
            expect(words(place)).toBe("chain-b.example · id bbbbbbbb… · calls itself ChainB, as of 2026-12-11 details Another chain here uses the same name.");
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
        plugin.held.wrapped.push({ token: 8, token_name: "wrapped TEA", home_chain: THIRD, home_token: 1 });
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
            wrapped: [{ token: 12, token_name: "wrapped CFE", home_chain: THERE, home_token: 7 }],
            locked: [{ token: 7, token_name: "CFE", chain: THERE, amount: "1240.00", units: 124000 }],
        };
        plugin.sentRows.push(progress(7, STATE.sent, { expires: 1_797_000_000 }), progress(8, STATE.sent, { expires: 1_797_000_000, expired: true }));
        plugin.tokens = [
            { token: 7, token_name: "CFE", balance: "120.00", can_send: true, why: "", home_chain: "" },
            { token: 9, token_name: "#9", balance: "5.00", can_send: false, why: "only a token its issuer can no longer cancel (uncancellable) can be sent to another chain", home_chain: "" },
            { token: 12, token_name: "wrapped CFE", balance: "3.00", can_send: true, why: "", home_chain: THERE },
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
        await press(all("chain-choice", section("send"))[0].querySelector("input"));
        await submit(section("send"));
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
    it("loses no button: nothing is hidden by width, cut off, or kept from wrapping", async () => {
        const plugin = full("alice");
        plugin.refuse.receive = "not-allowed: relay.chain-b.example is not on your list of outside hosts for bridge";
        await show(plugin);
        await press(one("receive"));
        const buttons = Array.from(document.querySelectorAll("main button"));
        // Take, Receive, Forget x2, Void, Open, Send, Copy link, Take back, Keep, Send back, and "details" for each chain shown.
        for (const label of ["Take into balance", "Receive", "Void", "Forget", "Open", "Send", "Copy link", "Take back", "Keep", "Send back", "details"])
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
            const row = button.closest("li, form, [data-testid='chain-name'], [data-testid='signed-out'], [data-testid='send-receipt']");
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

// ---- TWO STEPS: the wallet confirms what leaves and enters the balance on its own pages ----

describe("in two steps (the browser host cannot ask the person to confirm the wallet's part)", () => {
    const WALLET = "https://tokens.chain-a.example";
    /** The parts of a wallet page's address, read back. */
    const parts = (address: string): Record<string, string> => {
        const url = new URL(address);
        return { page: `${url.origin}${url.pathname}`, ...Object.fromEntries(url.searchParams) };
    };
    const fillSend = async () => {
        await type(one("send-token"), "cfe");
        await type(one("send-amount"), "10");
        await type(one("send-chain"), THERE);
        await type(one("send-receiver"), "bob");
        await type(one("send-days"), "3");
    };
    /** No call that holds the wallet's action was ever made. */
    const neverTheWallets = (plugin: FakePlugin) => {
        for (const method of ["send", "take", "take_back"] as const) expect(plugin.made(method), method).toHaveLength(0);
    };

    it("is what the page does today: the switch is on", async () => {
        const { WALLET_CONFIRMS_ON_ITS_OWN_PAGES } = await import("@/lib/mode");
        expect(WALLET_CONFIRMS_ON_ITS_OWN_PAGES).toBe(true);
    });

    it("says once, plainly, why sending is two steps, and offers both", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin, "/", true);
        expect(words(one("why-two-steps"))).toBe(
            "Your wallet confirms what leaves and enters your balance, so sending is two steps here: put the amount in at your wallet, then send it. What you put in and do not send can be taken out again.",
        );
        expect(all("why-two-steps")).toHaveLength(1);
        expect(words(one("put-in"))).toBe("1. Put it in at your wallet");
        expect(words(one("send-button"))).toBe("2. Send");
        await type(one("send-token"), "cfe");
        await type(one("send-amount"), "10");
        expect(words(one("put-in"))).toBe("1. Put 10 cfe in at your wallet");
    });

    it("STEP 1 opens the token at the bridge and goes to the wallet's deposit page, with the way back and the form's values in it", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin, "/", true);
        await fillSend();
        await press(one("put-in"));
        // The bridge's own call first: the token must be open before the wallet can put anything in.
        expect(plugin.acts()).toEqual([{ method: "open_deposits", args: { token: "cfe" } }]);
        // THE WALLET'S DEPOSIT PAGE: the bridge as the holder, its deposits (kind 16), the token's NUMBER, the amount.
        expect(left).toHaveLength(1);
        const to = parts(left[0]);
        expect(to).toMatchObject({ page: `${WALLET}/deposit`, custodian: "bridge", kind: "16", token: "7", amount: "10" });
        // THE WAY BACK is this page, https and on its own host (the wallet follows no other), and keeps the form.
        const back = new URL(to.return);
        expect(`${back.origin}${back.pathname}`).toBe(`${ORIGIN}/`);
        expect(Object.fromEntries(back.searchParams)).toEqual({ back: "send", token: "cfe", amount: "10", chain: THERE, receiver: "bob", days: "3" });
        expect(left[0]).toBe(
            `${WALLET}/deposit?custodian=bridge&kind=16&token=7&amount=10&return=${encodeURIComponent(`${ORIGIN}/?back=send&token=cfe&amount=10&chain=${THERE}&receiver=bob&days=3`)}`,
        );
        neverTheWallets(plugin);
    });

    it("STEP 1 refused by the bridge (a token that cannot be sent) is said in red, and the page stays", async () => {
        const plugin = new FakePlugin("alice");
        plugin.refuse.open_deposits = "only a token its issuer can no longer take back (unrecallable) can be sent to another chain";
        await show(plugin, "/", true);
        await fillSend();
        await press(one("put-in"));
        expect(left).toEqual([]);
        expect(notes(section("send"))).toEqual([["only a token its issuer can no longer take back (unrecallable) can be sent to another chain", true]]);
    });

    it("back from the wallet the form is as it was left, and STEP 2 sends out of what was put in", async () => {
        const plugin = new FakePlugin("alice");
        plugin.deposits = [deposit(7, "10.00", "CFE")];
        await show(plugin, `/?back=send&token=cfe&amount=10&chain=${THERE}&receiver=bob&days=3&status=deposited`, true);
        // The form, restored; and what the wallet said was done.
        expect((one("send-token") as HTMLInputElement).value).toBe("cfe");
        expect((one("send-amount") as HTMLInputElement).value).toBe("10");
        expect((one("send-chain") as HTMLInputElement).value).toBe(THERE);
        expect((one("send-receiver") as HTMLInputElement).value).toBe("bob");
        expect((one("send-days") as HTMLInputElement).value).toBe("3");
        expect(notes(section("send"))).toEqual([["The bridge holds it for you now. Send it.", false]]);
        // The address is the page's own again: a reload does not say it twice.
        expect(window.location.pathname + window.location.search).toBe("/");
        // What was put in is where the person sees it.
        expect(words(one("deposit"))).toContain("10.00 CFE");
        // STEP 2: the bridge's own actions alone.
        await submit(section("send"));
        expect(plugin.acts()).toEqual([{ method: "send_from_deposit", args: { token: "cfe", amount: "10", to_chain: THERE, receiver: "bob", days: 3 } }]);
        expect(words(one("link", one("send-receipt")))).toBe(linkOf(HERE, 0));
        neverTheWallets(plugin);
    });

    it("back from the wallet with nothing put in says so and keeps the form", async () => {
        await show(new FakePlugin("alice"), `/?back=send&token=cfe&amount=10&chain=${THERE}&receiver=bob&days=3&status=cancelled`, true);
        expect(notes(section("send"))).toEqual([["Nothing was put in.", false]]);
        expect((one("send-amount") as HTMLInputElement).value).toBe("10");
        // A chain the person already has to do with is chosen, not typed again.
        await again();
        const known = full("alice");
        await show(known, `/?back=send&token=cfe&amount=10&chain=${THERE}&receiver=bob&days=3`, true);
        expect((all("chain-choice", section("send"))[0].querySelector("input") as HTMLInputElement).checked).toBe(true);
        expect(notes(section("send"))).toEqual([]);
    });

    it("STEP 2 with too little put in is refused in the plugin's words", async () => {
        const plugin = new FakePlugin("alice");
        plugin.refuse.send_from_deposit = "Only 2.50 of it is held by the bridge for you: put the amount in first, at your wallet.";
        await show(plugin, "/", true);
        await fillSend();
        await submit(section("send"));
        expect(plugin.made("send_from_deposit")).toHaveLength(1);
        expect(notes(section("send"))).toEqual([["Only 2.50 of it is held by the bridge for you: put the amount in first, at your wallet.", true]]);
    });

    it("shows an amount at the bridge as its own row with BOTH ways out: send it, or take it into the balance at the wallet", async () => {
        const plugin = full("alice");
        await show(plugin, "/", true);
        const row = one("deposit");
        expect(words(row)).toBe("2.00 wrapped CFE Send it Take it into your balance");
        expect(words(section("received"))).toContain("What you put in at your wallet and have not sent is here too.");
        // SEND IT fills the form with the token and the amount; nothing is asked.
        await press(one("send-it", row));
        expect((one("send-token") as HTMLInputElement).value).toBe("12");
        expect((one("send-amount") as HTMLInputElement).value).toBe("2.00");
        expect(plugin.acts()).toEqual([]);
        expect(left).toEqual([]);
        // TAKE IT INTO YOUR BALANCE: the wallet's withdraw page, and back to this page.
        await press(one("take", row));
        expect(plugin.acts()).toEqual([]);
        expect(left).toEqual([`${WALLET}/withdraw?custodian=bridge&kind=16&token=12&amount=2.00&return=${encodeURIComponent(`${ORIGIN}/?back=received`)}`]);
        neverTheWallets(plugin);
    });

    it("back from the wallet's withdraw page says what was done", async () => {
        await show(new FakePlugin("alice"), "/?back=received&status=withdrawn", true);
        expect(notes(section("received"))).toEqual([["It is in your balance.", false]]);
        expect(window.location.pathname + window.location.search).toBe("/");
        await again();
        await show(full("alice"), "/?back=received&status=cancelled", true);
        expect(notes(section("received"))).toEqual([["Nothing was taken out: it is still here.", false]]);
        expect(all("deposit")).toHaveLength(1);
    });

    it("after a receive says to take it at the wallet, and it is in the row above with its button", async () => {
        const plugin = full("bob");
        plugin.deposits = [];
        // What the plugin answers where the host refused the wallet's part.
        plugin.receives = "Received, not yet in your balance. Taking it into your balance was refused: this needs your confirmation, which this client cannot ask for yet. It shows under “Received, not yet in your balance”.";
        await show(plugin, "/", true);
        await press(one("receive", all("waiting-row")[0]));
        expect(plugin.acts()).toEqual([{ method: "receive", args: { from_chain: THERE, seq: 42, body: "" } }]);
        // Its row is gone: said under the list, in the page's words for this mode.
        expect(notes(section("waiting"))).toEqual([["Received. Take it into your balance at your wallet.", false]]);
        expect(words(section("waiting"))).not.toContain("this client cannot ask");
        const row = one("deposit");
        expect(words(row)).toBe("10.00 wrapped CFE Send it Take it into your balance");
        await press(one("take", row));
        expect(parts(left[0])).toMatchObject({ page: `${WALLET}/withdraw`, custodian: "bridge", kind: "16", token: "12", amount: "10.00" });
    });

    it("says what the plugin says of any other receive, unchanged", async () => {
        const plugin = full("carol");
        plugin.receives = "Received: 10.00 wrapped CFE is waiting for bob, who takes it into their balance.";
        await show(plugin, "/", true);
        await press(one("receive", all("waiting-row")[0]));
        expect(plugin.made("receive")).toHaveLength(1);
        expect(notes(section("waiting"))).toEqual([["Received: 10.00 wrapped CFE is waiting for bob, who takes it into their balance.", false]]);
        expect(all("deposit").map((row) => words(row.querySelector("p")))).toEqual(["2.00 wrapped CFE"]);
    });

    it("takes a voided transfer back with the bridge's refund, and it is then a row to take out or send again", async () => {
        const plugin = new FakePlugin("alice");
        plugin.sentRows = [progress(0, STATE.sent), progress(1, STATE.canTakeBack)];
        await show(plugin, "/", true);
        await press(one("take-back"));
        expect(plugin.acts()).toEqual([{ method: "refund", args: { to_chain: THERE, seq: 1 } }]);
        expect(notes(all("sent-row")[1])).toEqual([["Given back: 10.00 CFE is held by the bridge for you. Take it into your balance.", false]]);
        expect(words(one("deposit"))).toBe("10.00 CFE Send it Take it into your balance");
        neverTheWallets(plugin);
    });

    it("never says a forbidden word, and loses no button, in this mode either", async () => {
        const plugin = full("alice");
        plugin.sentRows.push(progress(2, STATE.sent, { expires: 1_797_000_000 }));
        plugin.tokens = [{ token: 7, token_name: "CFE", balance: "120.00", can_send: true, why: "", home_chain: "" }];
        plugin.refuse.send_from_deposit = "Only 2.50 of it is held by the bridge for you: put the amount in first, at your wallet.";
        await show(plugin, `/?back=send&token=7&amount=10&chain=${THERE}&receiver=bob&days=3&status=deposited`, true);
        await submit(section("send"));
        await press(one("take-back"));
        const copy = document.body.cloneNode(true) as HTMLElement;
        copy.querySelectorAll('[data-testid="link"]').forEach((link) => link.remove());
        expect(words(copy)).not.toMatch(/\b(body|bodies|record|records|proof|proofs|claim|claims|channel|channels)\b/i);
        const buttons = Array.from(document.querySelectorAll("main button"), (button) => words(button));
        for (const label of ["Send it", "Take it into your balance", "1. Put 10 CFE in at your wallet", "2. Send", "Receive", "Void", "Forget", "Copy link", "Keep", "Send back"]) expect(buttons, label).toContain(label);
        for (const button of Array.from(document.querySelectorAll("main button"))) {
            const parent = button.parentElement?.getAttribute("class") ?? "";
            expect(parent.includes("flex-wrap") || button.getAttribute("type") === "submit", words(button)).toBe(true);
        }
    });
});

describe("in one transaction each (when the host can ask)", () => {
    it("has no first step, no wallet page and none of the two-step words", async () => {
        const plugin = full("alice");
        await show(plugin, "/", false);
        expect(one("why-two-steps")).toBeNull();
        expect(one("put-in")).toBeNull();
        expect(one("send-it")).toBeNull();
        expect(words(one("send-button"))).toBe("Send");
        expect(words(one("deposit"))).toBe("2.00 wrapped CFE Take into balance");
        expect(words(section("received"))).not.toContain("What you put in at your wallet");
        await press(one("take"));
        await press(one("take-back"));
        expect(plugin.acts().map((call) => call.method)).toEqual(["take", "take_back"]);
        expect(left).toEqual([]);
        // An address that looks like a return from the wallet is still read: the form's values harm nothing.
    });
});

describe("a chain's name", () => {
    it("is proven on the press of “Prove its name”, offered only where none is proven", async () => {
        const plugin = full("bob");
        await show(plugin);
        expect(words(one("prove-name", one("chain-row")))).toBe("Prove its name");
        await press(one("prove-name"));
        expect(plugin.acts()).toEqual([{ method: "prove_name", args: { chain: THERE } }]);
        expect(notes(one("chain-row"))).toEqual([["Its name is proven here now.", false]]);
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
            "clpsi outside allow bridge relay.chain-b.example --via relay",
            "clpsi outside allow bridge merkle.chain-b.example --via relay",
        ]);
        plugin.refuse.prove_name = "not-ready: that chain has proven no name yet";
        await press(one("prove-name"));
        expect(notes(one("chain-row"))).toEqual([["not-ready: that chain has proven no name yet", true]]);
        expect(one("allow-help")).toBeNull();
    });
});
