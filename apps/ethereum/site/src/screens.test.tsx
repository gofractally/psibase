// @vitest-environment happy-dom
//
// EACH SCREEN, DRAWN FROM WHAT THE PLUGIN SAYS: the page's own routes and
// screens over a plugin that is played. A live query the page opens is
// known by its bytes (the request the plugin's own tests made for the same
// text, src/fixtures/*.request.bin), and is answered with bytes the plugin
// wrote in those tests (src/fixtures/*.answer.bin, kept by
// ../client-plugin/tests/page_queries.rs). So the words and figures below
// are held to the plugin's own answers; no fixture is written here. What a
// press becomes is kept as the call the plugin was made, with its account
// and its arguments.
import fs from "node:fs";
import path from "node:path";
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { RouterProvider, createMemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { SessionContext } from "@/hooks/use-session";
import type { EthCall, EthPlugin, LiveItem, Methods } from "@/lib/plugin";

import { routes } from "./routes";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

type Query = "public" | "mine" | "batch" | "relay";
const REQUESTS: Record<Query, string> = { public: hex(fixture("public.request")), mine: hex(fixture("mine.request")), batch: hex(fixture("batch.request")), relay: hex(fixture("relay.request")) };

type Call = { account: string | null; method: keyof Methods; args: object };

/** The app's plugin, played: the live queries the page has open, and every call it was made. */
class Played implements EthPlugin {
    opened: { query: string; onItem: (item: LiveItem) => void; onEnd?: (error?: string) => void; closed: boolean }[] = [];
    calls: Call[] = [];
    /** What a call is answered: a value, or an Error to be refused with. Unset: it is not answered yet. */
    answers: Partial<Record<keyof Methods, unknown>> = {};
    private waiting: { method: keyof Methods; settle: (said: unknown) => void }[] = [];

    live(query: Uint8Array, onItem: (item: LiveItem) => void, onEnd?: (error?: string) => void) {
        const one = { query: hex(query), onItem, onEnd, closed: false };
        this.opened.push(one);
        return () => void (one.closed = true);
    }
    onSession() {
        return () => undefined;
    }
    callAs<K extends keyof Methods>(account: string | null, method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]> {
        this.calls.push({ account, method, args });
        return new Promise((resolve, reject) => {
            const settle = (said: unknown) => (said instanceof Error ? reject(said) : resolve(said as Methods[K]["result"]));
            if (method in this.answers) settle(this.answers[method]);
            else this.waiting.push({ method, settle });
        });
    }
    /** The plugin answers the calls of `method` that wait. */
    answer(method: keyof Methods, said: unknown) {
        this.waiting.filter((one) => one.method === method).forEach((one) => one.settle(said));
        this.waiting = this.waiting.filter((one) => one.method !== method);
    }
    /** The queries of this kind that are open now. */
    open(query: Query) {
        return this.opened.filter((one) => !one.closed && one.query === REQUESTS[query]);
    }
    /** How many times a query of this kind was opened. */
    opens(query: Query) {
        return this.opened.filter((one) => one.query === REQUESTS[query]).length;
    }
}

let host: HTMLElement;
let root: Root;
let plugin: Played;
let signedIn: number;

const UTC = new Intl.DateTimeFormat("en-GB", { dateStyle: "medium", timeStyle: "medium", timeZone: "UTC" });
const SIGN_IN = "https://supervisor.psibase.example/sign-in.html?app=eth";

const settle = async () => {
    for (let turn = 0; turn < 5; turn++) await act(async () => void (await Promise.resolve()));
};
/** The page, opened at `at` as `account` (null: nobody is signed in). */
const draw = async (at = "/", account: string | null = "alicesmith") => {
    const router = createMemoryRouter(routes, { initialEntries: [at] });
    await act(async () => {
        root.render(
            <SessionContext.Provider value={{ plugin, account, signIn: { href: SIGN_IN, go: () => void signedIn++ }, times: UTC }}>
                <RouterProvider router={router} future={{ v7_startTransition: true }} />
            </SessionContext.Provider>,
        );
    });
    await settle();
    return router;
};
/** The plugin's next answer to the page's open query of this kind: a fixture's bytes. */
const say = async (query: Query, name: string, followed = true) => {
    const open = plugin.open(query);
    expect(open.length, `the page has one ${query} query open`).toBe(1);
    await act(async () => open[0].onItem({ block: 40, pending: false, followed, answer: fixture(name) }));
    await settle();
};

const $ = (selector: string, within: ParentNode = host) => within.querySelector<HTMLElement>(selector);
const $$ = (selector: string, within: ParentNode = host) => [...within.querySelectorAll<HTMLElement>(selector)];
const id = (name: string, within: ParentNode = host) => $(`[data-testid="${name}"]`, within);
const ids = (name: string, within: ParentNode = host) => $$(`[data-testid="${name}"]`, within);
/** What is written there, with its spaces as one. */
const text = (element: Element | null | undefined) => (element?.textContent ?? "").replace(/\s+/g, " ").trim();
const button = (words: string, within: ParentNode = host) => $$("button, a.b", within).find((one) => text(one) === words);
const press = async (element: Element | null | undefined) => {
    expect(element, "what is pressed is on the page").toBeTruthy();
    await act(async () => void (element as HTMLElement).click());
    await settle();
};
/** Typing into a field of React's: the value is set as a browser sets it, and React is told. */
const type = async (element: Element | null, typed: string) => {
    expect(element, "the field is on the page").toBeTruthy();
    await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(element, typed);
        element!.dispatchEvent(new Event("input", { bubbles: true }));
    });
};

beforeEach(() => {
    host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    plugin = new Played();
    signedIn = 0;
});
afterEach(() => {
    act(() => root.unmount());
    host.remove();
});

// The session's own addresses, in the form the page shows them (lib/words.test.ts holds the form to EIP-55).
const TO = "0xFFcf8FDEE72ac11b5c542428B35EEF5769C409f0";
const VAULT = "0x00000000000000000000000000000000000000AA";

describe("the page's places", () => {
    it("are Bridge, Relay and About, in its first line, and nothing else", async () => {
        await draw();
        expect($$("a", id("places")!).map((a) => [text(a), a.getAttribute("href")])).toEqual([
            ["Bridge", "/"],
            ["Relay", "/relay"],
            ["About", "/about"],
        ]);
        expect($("header")).toBeNull();
        expect(id("tab-bridge")?.classList.contains("active")).toBe(true);
        // A press moves within the page: the Relay screen, and its own query.
        await press(id("tab-relay"));
        expect(id("tab-relay")?.classList.contains("active")).toBe(true);
        expect([plugin.open("relay").length, plugin.open("public").length]).toEqual([1, 0]);
    });
});

describe("the Bridge screen", () => {
    it("says a bridge that is not set up, and nothing else", async () => {
        await draw("/", null);
        await say("public", "public.not-set-up.answer", false);
        expect(text(id("not-set-up"))).toBe("The bridge is not set up on this network.");
        expect($("main")?.children.length).toBe(1);
        expect([id("held"), id("totals"), id("sign-in"), button("Move in"), button("Move out")]).toEqual([null, null, null, undefined, undefined]);
    });

    it("waits in words until the plugin has answered", async () => {
        await draw();
        expect(text($("main"))).toBe("Reading the bridge…");
    });

    it("set up and empty: nothing held, nothing under way, nothing in the vault", async () => {
        await draw();
        await say("public", "public.empty.answer");
        await say("mine", "mine.empty.answer");
        expect(text($("h2"))).toContain("On this network, held for you by @eth");
        expect(text(id("held"))).toBe("ethtokenEther, held by the eth bridge0");
        expect(text(id("under-way"))).toBe("Nothing under way.");
        expect([text(id("reserve")), text(id("locked")), text(id("open-batch"))]).toEqual(["0", "0", "none"]);
        expect([!!button("Move in"), !!button("Move out")]).toEqual([true, true]);
        // (Every change is said: no mark, and nothing to press to read.)
        expect([id("not-live"), id("stopped"), id("failed")]).toEqual([null, null, null]);
    });

    it("a credited deposit: what is held, the deposit as credited, and what is in the vault", async () => {
        await draw();
        await say("public", "public.answer");
        await say("mine", "mine.credited.answer");
        expect(text(id("held-amount"))).toBe("0.00999");
        expect(ids("withdrawal")).toEqual([]);
        const deposits = ids("deposit");
        expect(deposits.map(text)).toEqual(["Move in 0.01 ethcredited0.00999 after the fee"]);
        expect(text(id("state", deposits[0]))).toBe("credited");
        expect([text(id("reserve")), text(id("locked")), text(id("open-batch"))]).toEqual(["0.01", "0", "none"]);
    });

    // THE FAULT THIS CATCHES: what the person asked for not shown until the chain says it; a pending row drawn as
    // one the chain said (and offered to be cancelled).
    it("a move out asked here: its row at once, marked as not yet said by the chain, and not to be cancelled", async () => {
        await draw();
        await say("public", "public.answer");
        await say("mine", "mine.pending.answer");
        const rows = ids("withdrawal");
        expect(rows.length).toBe(1);
        expect(text($(".t b", rows[0]))).toBe("Move out 0.008 eth");
        expect(text(id("state", rows[0]))).toBe("waiting for a batch");
        expect(text(id("pending", rows[0]))).toBe("Pending");
        expect(id("pending", rows[0])?.getAttribute("title")).toBe("Asked here: the chain has not said it yet.");
        expect(text($("small", rows[0]))).toBe(`to ${TO} · fee 0.00001`);
        expect(id("cancel", rows[0])).toBeNull();
        // (The deposit is still there, under it.)
        expect(ids("deposit").length).toBe(1);
    });

    it("waiting for a batch: no mark, what is held and locked, and Cancel, which asks the plugin to cancel that request", async () => {
        await draw();
        await say("public", "public.waiting.answer");
        await say("mine", "mine.waiting.answer");
        const row = ids("withdrawal")[0];
        expect(text(id("state", row))).toBe("waiting for a batch");
        expect(id("pending", row)).toBeNull();
        expect(id("state", row)?.tagName).toBe("SPAN");
        // (The request's number, as the plugin says it: what a walk holds the chain's own to.)
        expect(row.getAttribute("data-request")).toBe("1");
        expect(text(id("held-amount"))).toBe("0.00198");
        expect(text(id("locked"))).toBe("0.00801");
        await press(id("cancel", row));
        expect(plugin.calls).toEqual([{ account: "alicesmith", method: "cancel", args: { request: 1 } }]);
        // Refused: in the plugin's words.
        await act(async () => plugin.answer("cancel", new Error("chain: Committed ETH withdrawal cannot be cancelled")));
        await settle();
        expect(text(id("not-cancelled"))).toBe("Not cancelled: chain: Committed ETH withdrawal cannot be cancelled");
    });

    it("in a batch: its number and how many have signed, as the batch gathers them", async () => {
        await draw();
        await say("public", "public.batch.answer");
        await say("mine", "mine.in-batch.answer");
        const row = () => ids("withdrawal")[0];
        expect(text(id("state", row()))).toBe("in batch 0, signed 0 of 3");
        expect(id("cancel", row())).toBeNull();
        expect(text(id("open-batch"))).toBe("0");
        await say("public", "public.signed.answer");
        expect(text(id("state", row()))).toBe("in batch 0, signed 2 of 3");
    });

    // THE FAULTS THIS CATCHES: the call asked for before the batch has one (refused), or never asked for again when
    // it has; another batch's payments shown; a signature that is published shown as gathered.
    it("a batch's row opens the batch: what it pays, who signed, and its call once two have", async () => {
        await draw();
        await say("public", "public.batch.answer");
        await say("mine", "mine.in-batch.answer");
        expect(plugin.opens("batch")).toBe(0);
        await press(id("state", ids("withdrawal")[0]));
        expect(plugin.open("batch").length).toBe(1);
        const sheet = () => id("batch")!;
        expect(text(sheet())).toContain("Reading the batch…");
        await say("batch", "batch.unsigned.answer");
        expect(text($("h3", sheet()))).toBe("Batch 0");
        expect(text(id("batch-signed", sheet()))).toBe("signed 0 of 3");
        expect($$("li", id("batch-payments", sheet())!).map(text)).toEqual([`0.008 ethto ${TO}`]);
        expect($$("li", id("batch-signers", sheet())!).map(text)).toEqual(["@sigonenot yet", "@sigtwonot yet", "@sigtrinot yet"]);
        expect(id("call", sheet())).toBeNull();
        expect(plugin.calls).toEqual([]);

        // Two signatures are gathered, with nothing pressed: the batch says a call, and the plugin is asked for it.
        const call: EthCall = { chain_id: "1337", to: VAULT.slice(2).toLowerCase(), value_wei: "0", data: "8A2E1F6D00FF10", text: "Execute batch 0: 0.00800000 ETH to 1 recipient(s)" };
        plugin.answers.batch_call = call;
        await say("public", "public.signed.answer");
        await say("batch", "batch.signed.answer");
        expect(plugin.calls).toEqual([{ account: "alicesmith", method: "batch_call", args: { nonce: 0 } }]);
        expect(text(id("batch-signed", sheet()))).toBe("signed 2 of 3");
        expect($$("li", id("batch-signers", sheet())!).map(text)).toEqual(["@sigonegathered", "@sigtwogathered", "@sigtrinot yet"]);
        expect(text(id("call-text", sheet()))).toBe("Execute batch 0: 0.00800000 ETH to 1 recipient(s)");
        expect([text(id("call-network", sheet())), text(id("call-to", sheet())), text(id("call-value", sheet())), text(id("call-data", sheet()))]).toEqual([
            "Ethereum chain 1337",
            VAULT,
            "0",
            "0x8a2e1f6d00ff10",
        ]);
        // Each value has its own Copy, named for it.
        expect($$("button", id("call", sheet())!).map(text)).toEqual(["Copy to", "Copy ETH to send", "Copy data"]);
        // The data is copied whole.
        const copied: string[] = [];
        Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async (said: string) => void copied.push(said) } });
        await press(button("Copy data", sheet()));
        expect(copied).toEqual(["0x8a2e1f6d00ff10"]);
        expect(text(button("Copied", sheet()))).toBe("Copied");

        // Closed: the batch's query is let go of.
        await press(button("Close", sheet()));
        expect([id("batch"), plugin.open("batch").length]).toEqual([null, 0]);
    });

    it("a signature that is published and not gathered is said as that", async () => {
        await draw();
        await say("public", "public.batch.answer");
        await say("mine", "mine.in-batch.answer");
        await press(id("state", ids("withdrawal")[0]));
        // (The batch's own answer is of two published; the bridge has gathered none yet.)
        await say("batch", "batch.signed.answer");
        expect($$("li", id("batch-signers")!).map(text)).toEqual(["@sigonepublished", "@sigtwopublished", "@sigtrinot yet"]);
    });

    it("paid: said so, and its batch is settled, with no call left to send", async () => {
        await draw();
        await say("public", "public.paid.answer");
        await say("mine", "mine.paid.answer");
        const row = ids("withdrawal")[0];
        expect(text(id("state", row))).toBe("paid");
        expect([text(id("reserve")), text(id("locked")), text(id("open-batch"))]).toEqual(["0.002", "0", "none"]);
        await press(id("state", row));
        await say("batch", "batch.signed.answer");
        expect(text(id("batch-signed"))).toBe("settled");
        expect(text(id("batch-settled"))).toBe(`Its execution is proven in the Ethereum block 0x${"e7".repeat(32)}`);
        expect(id("call")).toBeNull();
        expect(plugin.calls).toEqual([]);
    });

    it("cancelled: at once and marked, then by the chain's word, and what was locked is held again", async () => {
        await draw();
        await say("public", "public.paid.answer");
        await say("mine", "mine.cancelling.answer");
        const rows = () => ids("withdrawal");
        expect(rows().length).toBe(2);
        expect(text($(".t b", rows()[0]))).toBe("Move out 0.0005 eth");
        expect([text(id("state", rows()[0])), text(id("pending", rows()[0])), id("cancel", rows()[0])]).toEqual(["cancelled", "Pending", null]);
        expect(text(id("held-amount"))).toBe("0.00147");
        await say("mine", "mine.cancelled.answer");
        expect([text(id("state", rows()[0])), id("pending", rows()[0]), id("cancel", rows()[0])]).toEqual(["cancelled", null, null]);
        expect(text(id("state", rows()[1]))).toBe("paid");
        expect(text(id("held-amount"))).toBe("0.00198");
    });

    it("stopped: said so, and neither Move in nor Move out is offered", async () => {
        await draw();
        await say("public", "public.stopped.answer");
        await say("mine", "mine.cancelled.answer");
        expect(text(id("stopped"))).toBe("The bridge is stopped: nothing can be moved in or out.");
        expect([button("Move in"), button("Move out"), id("move-in"), id("move-out")]).toEqual([undefined, undefined, null, null]);
        // (What is held and what is under way are still shown.)
        expect([text(id("held-amount")), ids("withdrawal").length]).toEqual(["0.00198", 2]);
    });

    // THE FAULT THIS CATCHES: a visitor shown somebody's figures, or asked the plugin for what is one account's.
    it("nobody signed in: the public figures, the words to sign in, and the quiet mark, whose press reads again", async () => {
        await draw("/", null);
        await say("public", "public.answer", false);
        expect(plugin.opens("mine")).toBe(0);
        expect(text(id("sign-in"))).toBe("Sign in to see what the bridge holds for you, and to move ETH in or out.Sign in");
        expect(button("Sign in")?.getAttribute("href")).toBe(SIGN_IN);
        await press(button("Sign in"));
        expect(signedIn).toBe(1);
        expect([id("held"), id("under-way"), button("Move in"), button("Move out")]).toEqual([null, null, undefined, undefined]);
        expect([text(id("reserve")), text(id("locked")), text(id("open-batch"))]).toEqual(["0.01", "0", "none"]);
        // Nobody says a change to a visitor: the answer is as it was read.
        expect(text(id("not-live"))).toBe("not liveRead again");
        expect(plugin.opens("public")).toBe(1);
        await press(button("Read again"));
        expect(plugin.opens("public")).toBe(2);
        await say("public", "public.waiting.answer", false);
        expect(text(id("locked"))).toBe("0.00801");
    });

    it("another account's answer is shown to nobody", async () => {
        await draw("/", "bob");
        await say("public", "public.answer");
        await say("mine", "mine.credited.answer");
        expect(text(id("held-amount"))).toBe("…");
        expect(ids("deposit")).toEqual([]);
    });

    it("a read that failed: why, in the plugin's words, and a press that opens the query anew", async () => {
        await draw();
        await say("public", "public.failed.answer");
        expect(text(id("failed"))).toContain("the node is not answering");
        expect(id("totals")).toBeNull();
        await press(button("Read again"));
        expect(plugin.opens("public")).toBe(2);
        await say("public", "public.answer");
        expect([id("failed"), text(id("reserve"))]).toEqual([null, "0.01"]);
    });
});

describe("Move out", () => {
    const opened = async () => {
        await draw();
        await say("public", "public.answer");
        await say("mine", "mine.credited.answer");
        await press(button("Move out"));
        return id("move-out")!;
    };

    // THE FAULTS THIS CATCHES: another amount sent than was typed (a scale, a rounding); the address rewritten on
    // its way (the plugin reads it, and its refusal names what was typed); a call made as nobody.
    it("shows the fee and what will be taken before the press, and the press sends exactly the units typed and the address as typed", async () => {
        const sheet = await opened();
        expect(text(id("out-fee", sheet))).toBe("0.00001 eth");
        expect(text(id("out-taken", sheet))).toBe("…");
        expect(text(sheet)).toContain("Paid when2 of 3 signers have signed");
        await type(id("out-amount", sheet), "0.008");
        await type(id("out-to", sheet), TO);
        expect(text(id("out-taken", sheet))).toBe("0.00801 eth");
        expect(plugin.calls).toEqual([]);
        await press(id("out-ask", sheet));
        expect(plugin.calls).toEqual([{ account: "alicesmith", method: "withdraw", args: { address: TO, amount: 800000 } }]);
        // While the plugin has not answered, it is not asked twice.
        expect((id("out-ask") as HTMLButtonElement).disabled).toBe(true);
        // The row is the plugin's (its next answer), under the sheet; when the transaction is applied the sheet goes.
        await say("mine", "mine.pending.answer");
        expect(text(id("pending", ids("withdrawal")[0]))).toBe("Pending");
        await act(async () => plugin.answer("withdraw", "ab".repeat(32)));
        await settle();
        expect(id("move-out")).toBeNull();
    });

    it("says a refusal in the plugin's words, and keeps what was typed", async () => {
        const sheet = await opened();
        await type(id("out-amount", sheet), "0.5");
        await type(id("out-to", sheet), "0x12");
        await press(id("out-ask", sheet));
        expect(plugin.calls).toEqual([{ account: "alicesmith", method: "withdraw", args: { address: "0x12", amount: 50000000 } }]);
        await act(async () => plugin.answer("withdraw", new Error("an Ethereum address is 0x and 40 hex digits")));
        await settle();
        expect(text(id("out-refused"))).toBe("an Ethereum address is 0x and 40 hex digits");
        expect([(id("out-amount") as HTMLInputElement).value, (id("out-to") as HTMLInputElement).value, (id("out-ask") as HTMLButtonElement).disabled]).toEqual(["0.5", "0x12", false]);
    });

    it("sends nothing for what is not an amount, and says why", async () => {
        const sheet = await opened();
        await type(id("out-to", sheet), TO);
        for (const [typed, why] of [
            ["0.000000001", "an amount has at most eight decimal places (one unit is 10 gwei)"],
            ["", "an amount is a number of ETH, like 0.1"],
            ["-1", "an amount is a number of ETH, like 0.1"],
            ["0", "an amount is more than nothing"],
            ["184467440737.09551616", "that is more than the bridge's token can hold"],
        ]) {
            await type(id("out-amount", sheet), typed);
            await press(id("out-ask", sheet));
            expect(text(id("out-refused")), typed).toBe(why);
            expect(text(id("out-taken", sheet)), typed).toBe("…");
        }
        expect(plugin.calls).toEqual([]);
    });

    it("a refusal that comes after the sheet was closed is said on the screen", async () => {
        const sheet = await opened();
        await type(id("out-amount", sheet), "0.008");
        await type(id("out-to", sheet), TO);
        await press(id("out-ask", sheet));
        await press(button("Close", sheet));
        expect(id("move-out")).toBeNull();
        await act(async () => plugin.answer("withdraw", new Error("chain: ETH bridge paused")));
        await settle();
        expect(text(id("not-moved-out"))).toBe("Not moved out: chain: ETH bridge paused");
    });
});

describe("Move in", () => {
    // THE FAULT THIS CATCHES: a deposit shown for another amount than was typed, or for another account; anything
    // said to have been sent.
    it("asks the plugin for the deposit of exactly the units typed, and shows its call to send from a wallet of one's own", async () => {
        await draw();
        await say("public", "public.answer");
        await say("mine", "mine.empty.answer");
        await press(button("Move in"));
        const sheet = id("move-in")!;
        expect(text(id("in-get", sheet))).toBe("eth, one for one, less 0.1%");
        expect(id("call", sheet)).toBeNull();
        await type(id("in-amount", sheet), "0.01");
        await press(id("in-ask", sheet));
        expect(plugin.calls).toEqual([{ account: "alicesmith", method: "deposit_call", args: { amount: 1000000 } }]);
        const call: EthCall = {
            chain_id: "1337",
            to: VAULT.slice(2).toLowerCase(),
            value_wei: "10000000000000000",
            data: `13765838${"00".repeat(24)}000000000000BA56`,
            text: "Deposit 0.01000000 ETH into the vault, to be credited to alicesmith",
        };
        await act(async () => plugin.answer("deposit_call", call));
        await settle();
        expect(text(id("call-text", sheet))).toBe("Deposit 0.01000000 ETH into the vault, to be credited to alicesmith");
        expect([text(id("call-network", sheet)), text(id("call-to", sheet)), text(id("call-value", sheet)), text(id("call-data", sheet))]).toEqual([
            "Ethereum chain 1337",
            VAULT,
            "0.01",
            `0x13765838${"00".repeat(24)}000000000000ba56`,
        ]);
        expect(text(id("in-next", sheet))).toBe("Nothing was sent. Send this from an Ethereum wallet of your own; the deposit shows here once its proof is published on this network.");
        // Another amount typed: the call shown is not its call, and goes.
        await type(id("in-amount", sheet), "0.02");
        expect(id("call", sheet)).toBeNull();
    });

    it("says a refusal in the plugin's words, and sends nothing for what is not an amount", async () => {
        await draw();
        await say("public", "public.answer");
        await say("mine", "mine.empty.answer");
        await press(button("Move in"));
        await type(id("in-amount"), "1.123456789");
        await press(id("in-ask"));
        expect(text(id("in-refused"))).toBe("an amount has at most eight decimal places (one unit is 10 gwei)");
        expect(plugin.calls).toEqual([]);
        await type(id("in-amount"), "1");
        await press(id("in-ask"));
        await act(async () => plugin.answer("deposit_call", new Error("the bridge is paused")));
        await settle();
        expect(text(id("in-refused"))).toBe("the bridge is paused");
        expect(id("call")).toBeNull();
    });
});

describe("the Relay screen", () => {
    it("says so until the relay's app has answered, with no dot", async () => {
        await draw("/relay");
        expect(text($("main"))).toContain("Reading the relay…");
        await say("relay", "relay.waiting.answer");
        expect(text(id("no-relay"))).toBe("The relay has said nothing yet.");
        expect([id("live"), id("relay-figures"), id("failed")]).toEqual([null, null, null]);
        expect(text(id("not-live"))).toBe("not liveRead again");
    });

    it("current: the live dot, the final slot and its time, the headers held, when it goes stale, and the blocks, newest first", async () => {
        await draw("/relay");
        await say("relay", "relay.answer");
        expect(text($("h2"))).toContain("Ethereum, as this network knows it");
        expect([!!id("live"), id("not-live")]).toEqual([true, null]);
        expect([text(id("slot")), text(id("slot-time")), text(id("kept")), text(id("stale-at"))]).toEqual(["9,010", "16 Nov 2023, 04:15:20", "3 of 32", "16 Nov 2023, 05:06:44"]);
        expect(text($$("h2")[1])).toBe("Blocks as they become final");
        expect(ids("header").map(text)).toEqual([13, 12, 11].map((number) => `${number}0x${number.toString(16).padStart(64, "0")}`));
        expect(id("relay-stopped")).toBeNull();
    });

    // THE FAULT THIS CATCHES: a dot that says "live" over figures nobody says a change of.
    it("not current, or not followed: no dot, the quiet mark, and a press that opens the query anew; nothing reads by itself", async () => {
        await draw("/relay");
        await say("relay", "relay.not-current.answer");
        expect([id("live"), text(id("not-live"))]).toEqual([null, "not liveRead again"]);
        expect(text(id("slot"))).toBe("9,010");
        expect(plugin.opens("relay")).toBe(1);
        await press(button("Read again"));
        expect([plugin.opens("relay"), plugin.open("relay").length]).toEqual([2, 1]);
        // The relay's app is told each change, and the node tells the plugin nothing (a visitor): not live either.
        await say("relay", "relay.answer", false);
        expect([id("live"), !!id("not-live")]).toEqual([null, true]);
        await say("relay", "relay.answer", true);
        expect([!!id("live"), id("not-live")]).toEqual([true, null]);
        expect(plugin.opens("relay")).toBe(2);
    });

    it("stopped: said so, with why", async () => {
        await draw("/relay");
        await say("relay", "relay.stopped.answer");
        expect(text(id("relay-stopped"))).toBe("The relay is stopped: stopped for a test");
        expect(text(id("slot"))).toBe("9,010");
    });

    it("its app stopped answering: why, in the plugin's words, and a press that opens the query anew", async () => {
        await draw("/relay");
        await say("relay", "relay.failed.answer");
        expect(text(id("failed"))).toContain("the Ethereum relay's app stopped answering");
        expect([id("live"), id("relay-figures"), id("no-relay")]).toEqual([null, null, null]);
        await press(button("Read again", id("failed")!));
        expect(plugin.opens("relay")).toBe(2);
    });
});

describe("the About screen", () => {
    it("says the bridge's terms as the bridge says them", async () => {
        await draw("/about");
        await say("public", "public.answer");
        expect(text(id("term-in"))).toBe("0.1% of the amount; 50% of that goes to whoever publishes the proof");
        expect(text(id("term-out"))).toBe("0.00001 eth");
        expect(text(id("term-batch"))).toBe("when 1 move out waits, or after five minutes");
        expect(text(id("term-network"))).toBe("Ethereum chain 1337");
        expect(text(id("term-vault"))).toBe(VAULT);
        expect(text(id("term-treasury"))).toBe("@treasury");
        expect(text(id("term-signers"))).toContain("Two of three sign each batch:");
        expect($$("li", id("term-signers")!).map(text)).toEqual([`@sigone0x${"11".repeat(20)}`, `@sigtwo0x${"22".repeat(20)}`, `@sigtri0x${"33".repeat(20)}`]);
        expect($$("h2").map(text)).toEqual(["The bridge", "Its terms", "Moving in", "Moving out", "The relay"]);
    });

    it("says a bridge that is not set up, and still how it works", async () => {
        await draw("/about", null);
        await say("public", "public.not-set-up.answer", false);
        expect(text(id("not-set-up"))).toBe("The bridge is not set up on this network.");
        expect(id("terms")).toBeNull();
        expect($$("h2").length).toBe(5);
    });

    it("is where each i of the other screens leads, at the part that says it", async () => {
        const router = await draw();
        await say("public", "public.answer");
        await say("mine", "mine.empty.answer");
        const marks = $$("a.i");
        expect(marks.map((a) => [a.getAttribute("aria-label"), a.getAttribute("href")])).toEqual([
            ["About the bridge", "/about#bridge"],
            ["About the vault", "/about#terms"],
        ]);
        expect(text($(".tip", marks[0]))).toBe("Tokens of this network. Each is backed one for one by coins locked in the bridge's vault on Ethereum.");
        await press(marks[0]);
        expect([router.state.location.pathname, router.state.location.hash]).toEqual(["/about", "#bridge"]);
        expect($("#bridge")?.tagName).toBe("H2");
        await press(id("tab-relay"));
        expect($("a.i")?.getAttribute("href")).toBe("/about#relay");
        expect(text($("a.i .tip"))).toBe("The relay follows Ethereum's own finality. A deposit is proved against one of these blocks.");
    });
});

describe("an account's name", () => {
    // THE FAULT THIS CATCHES: a name drawn without its mark, or cut short, by some screen's own hand.
    it("is drawn whole, with @, by the one component, wherever a screen shows one", async () => {
        await draw("/about");
        await say("public", "public.answer");
        expect($$(".acct").map(text)).toEqual(["@eth", "@treasury", "@sigone", "@sigtwo", "@sigtri"]);
    });
});
