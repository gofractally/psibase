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
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { SessionContext } from "@/hooks/use-session";
import type { AskHosts } from "@/lib/ask-home";
import type { EthCall, EthPlugin, LiveItem, Methods, MoveInReview, Quote, TokenSaid } from "@/lib/plugin";
import { vaultPages } from "@/lib/vault-pages";
import { timeText } from "@/lib/words";

import { routes } from "./routes";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const fixture = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, "fixtures", `${name}.bin`)));
const hex = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");

type Query = "public" | "mine" | "batch" | "relay" | "wallet" | "servers" | "moves" | "beacons";
const REQUESTS: Record<Query, string> = {
    public: hex(fixture("public.request")),
    mine: hex(fixture("mine.request")),
    batch: hex(fixture("batch.request")),
    relay: hex(fixture("relay.request")),
    wallet: hex(fixture("wallet.request")),
    servers: hex(fixture("servers.request")),
    moves: hex(fixture("moves.request")),
    beacons: hex(fixture("beacons.request")),
};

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
/** Who the session tells when the person comes back to the page; `comeBack` tells them. */
let fronts: Set<() => void>;
/** Home's question about hosts, as this network's library has it: undefined, it has none (as today). */
let askHosts: AskHosts | undefined;
/**
 * What the plugin was asked, BUT FOR THE ARRIVAL'S OWN WORD. The Wallet and the Bridge screen tell the plugin every
 * time the person opens them or comes back (`deposit_read`: what, if anything, is then read is the plugin's to know).
 * "a deposit she brings over herself" holds when that is said, and how often; the tests of everything else on those
 * screens read the calls without it.
 */
const asks = () => plugin.calls.filter((call) => call.method !== "deposit_read");
/** The client's own pages for the vault, on a network of the test's. */
const PAGES = vaultPages({ origin: (app) => `https://${app}.psibase.example`, inHome: (path) => `https://home.psibase.example/@eth${path}` });

const UTC = new Intl.DateTimeFormat("en-GB", { dateStyle: "medium", timeStyle: "medium", timeZone: "UTC" });
const SIGN_IN = "https://supervisor.psibase.example/sign-in.html?app=eth";

const settle = async () => {
    for (let turn = 0; turn < 5; turn++) await act(async () => void (await Promise.resolve()));
};
/** The page, opened at `at` as `account` (null: nobody is signed in). */
const draw = async (at = "/bridge", account: string | null = "alicesmith") => {
    const router = createMemoryRouter(routes, { initialEntries: [at] });
    const onFront = (handler: () => void) => {
        fronts.add(handler);
        return () => void fronts.delete(handler);
    };
    await act(async () => {
        root.render(
            <SessionContext.Provider value={{ plugin, account, signIn: { href: SIGN_IN, go: () => void signedIn++ }, times: UTC, onFront, vaultPages: PAGES, askHosts }}>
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
    fronts = new Set();
    askHosts = undefined;
});
afterEach(() => {
    act(() => root.unmount());
    host.remove();
});

// The session's own addresses, in the form the page shows them (lib/words.test.ts holds the form to EIP-55).
const TO = "0xFFcf8FDEE72ac11b5c542428B35EEF5769C409f0";
const VAULT = "0x00000000000000000000000000000000000000AA";

describe("the page's places", () => {
    it("are Wallet, Bridge, Relay and (a gear) Settings, in its first line, and nothing else", async () => {
        await draw();
        expect($$("a", id("places")!).map((a) => [text(a) || a.getAttribute("aria-label"), a.getAttribute("href")])).toEqual([
            ["Wallet", "/"],
            ["Bridge", "/bridge"],
            ["Relay", "/relay"],
            ["Settings", "/settings"],
        ]);
        // (The gear is a drawing: its name is said to who cannot see it.)
        expect([id("tab-settings")?.getAttribute("title"), !!$("svg[aria-hidden]", id("tab-settings")!)]).toEqual(["Settings", true]);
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
        await draw("/bridge", null);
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
        expect(asks()).toEqual([{ account: "alicesmith", method: "cancel", args: { request: 1 } }]);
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
        expect(asks()).toEqual([]);

        // Two signatures are gathered, with nothing pressed: the batch says a call, and the plugin is asked for it.
        const call: EthCall = { chain_id: "1337", to: VAULT.slice(2).toLowerCase(), value_wei: "0", data: "8A2E1F6D00FF10", text: "Execute batch 0: 0.00800000 ETH to 1 recipient" };
        plugin.answers.batch_call = call;
        await say("public", "public.signed.answer");
        await say("batch", "batch.signed.answer");
        expect(asks()).toEqual([{ account: "alicesmith", method: "batch_call", args: { nonce: 0 } }]);
        expect(text(id("batch-signed", sheet()))).toBe("signed 2 of 3");
        expect($$("li", id("batch-signers", sheet())!).map(text)).toEqual(["@sigonegathered", "@sigtwogathered", "@sigtrinot yet"]);
        expect(text(id("call-text", sheet()))).toBe("Execute batch 0: 0.00800000 ETH to 1 recipient");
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
        expect(asks()).toEqual([]);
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
        await draw("/bridge", null);
        await say("public", "public.answer", false);
        expect(plugin.opens("mine")).toBe(0);
        expect(text(id("sign-in"))).toBe("Sign in to see what the bridge holds for you, and to move a token in or out.Sign in");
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
        await draw("/bridge", "bob");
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
        expect(asks()).toEqual([]);
        await press(id("out-ask", sheet));
        expect(asks()).toEqual([{ account: "alicesmith", method: "withdraw", args: { token: 7, address: TO, amount: 800000 } }]);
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
        expect(asks()).toEqual([{ account: "alicesmith", method: "withdraw", args: { token: 7, address: "0x12", amount: 50000000 } }]);
        await act(async () => plugin.answer("withdraw", new Error("an Ethereum address is 0x and 40 hex digits")));
        await settle();
        expect(text(id("out-refused"))).toBe("an Ethereum address is 0x and 40 hex digits");
        expect([(id("out-amount") as HTMLInputElement).value, (id("out-to") as HTMLInputElement).value, (id("out-ask") as HTMLButtonElement).disabled]).toEqual(["0.5", "0x12", false]);
    });

    it("sends nothing for what is not an amount, and says why", async () => {
        const sheet = await opened();
        await type(id("out-to", sheet), TO);
        for (const [typed, why] of [
            ["0.000000001", "this coin has at most 8 decimal places"],
            ["", "an amount is a number, like 0.1"],
            ["-1", "an amount is a number, like 0.1"],
            ["0", "an amount is more than nothing"],
            ["184467440737.09551616", "that is more than the bridge's token can hold"],
        ]) {
            await type(id("out-amount", sheet), typed);
            await press(id("out-ask", sheet));
            expect(text(id("out-refused")), typed).toBe(why);
            expect(text(id("out-taken", sheet)), typed).toBe("…");
        }
        expect(asks()).toEqual([]);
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
        // ANOTHER FEE IS ANNOUNCED: said under what she gets, with when it begins; and gone when it is not.
        expect(id("in-fee-ahead", sheet)).toBeNull();
        await say("public", "public.announced.answer");
        expect(text(id("in-get", sheet))).toBe("eth, one for one, less 0.1%");
        expect(text(id("in-fee-ahead", sheet))).toBe(`From ${timeText(1700090000n)} the bridge keeps 1% of what is brought over from then on.`);
        await say("public", "public.answer");
        expect(id("in-fee-ahead", sheet)).toBeNull();
        expect(id("call", sheet)).toBeNull();
        await type(id("in-amount", sheet), "0.01");
        await press(id("in-ask", sheet));
        expect(asks()).toEqual([{ account: "alicesmith", method: "deposit_call", args: { token: 7, amount: 1000000 } }]);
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
        expect(text(id("in-next", sheet))).toBe("Nothing was sent. Send this from an Ethereum wallet of your own; then give the deposit's transaction hash below.");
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
        expect(text(id("in-refused"))).toBe("this coin has at most 8 decimal places");
        expect(asks()).toEqual([]);
        await type(id("in-amount"), "1");
        await press(id("in-ask"));
        await act(async () => plugin.answer("deposit_call", new Error("the bridge is paused")));
        await settle();
        expect(text(id("in-refused"))).toBe("the bridge is paused");
        expect(id("call")).toBeNull();
    });
});

// ANOTHER COIN OF THE BRIDGE'S (mine.coins.answer and after: the token service has named token 9 `usdt`; six places).
const TO_2 = addressText("22d491bde2303f2f43325b2108d26f1eaba1e32b");
const COIN_CONTRACT = addressText("c0".repeat(20));
/** Opens of a batch's sheet other than batch 0's are other requests: the plugin's next answer to the query opened last. */
const sayToLast = async (name: string) => {
    const open = plugin.opened.filter((one) => !one.closed).at(-1)!;
    await act(async () => open.onItem({ block: 40, pending: false, followed: true, answer: fixture(name) }));
    await settle();
};
const byCoin = (name: string, label: string) => $(`[data-testid="${name}"][data-coin="${label}"]`);

describe("the bridge's coins", () => {
    it("are listed as the plugin says them: a coin nobody has named by its token's number beside its contract, each amount with its own places", async () => {
        await draw();
        await say("public", "public.empty.answer");
        await say("mine", "mine.empty.answer");
        expect(ids("held").map((row) => row.getAttribute("data-coin"))).toEqual(["eth", "eth.#9"]);
        expect(text(byCoin("held", "eth.#9"))).toBe(`eth.#9token${COIN_CONTRACT} Not named by the bridge.0`);
        expect(text(byCoin("vault-coin", "eth.#9"))).toBe(`eth.#9${COIN_CONTRACT} Not named by the bridge.0 locked 0`);
        // Named by the token service: the label is the plugin's, and the mark of a coin not named is gone.
        await say("public", "public.coins.answer");
        await say("mine", "mine.coins.answer");
        expect(ids("held").map((row) => row.getAttribute("data-coin"))).toEqual(["eth", "eth.usdt"]);
        expect(text(byCoin("held", "eth.usdt"))).toBe(`eth.usdttoken${COIN_CONTRACT}249.75`);
        expect(id("coin-unnamed")).toBeNull();
        // THE FAULT THIS CATCHES: a coin's amount written with ETH's eight places (249.75 of a coin of six would read 2.4975).
        expect(text(id("held-amount", byCoin("held", "eth.usdt")!))).toBe("249.75");
        expect(text(id("held-amount", byCoin("held", "eth")!))).toBe("0.00198");
        expect([text(id("reserve", byCoin("vault-coin", "eth.usdt")!)), text(id("locked", byCoin("vault-coin", "eth.usdt")!))]).toEqual(["250", "0"]);
        expect(ids("deposit").map(text)).toEqual(["Move in 250 eth.usdtcredited249.75 after the fee", "Move in 0.01 ethcredited0.00999 after the fee"]);
    });

    // THE FAULT THIS CATCHES: what a contract calls itself shown as the coin's name (any contract may say "ETH").
    it("what a coin's contract calls itself is shown in quotes, as its own claim, and never as the coin's name", async () => {
        await draw();
        await say("public", "public.said.answer");
        const rows = ids("vault-coin");
        expect(rows.map((row) => text(id("coin-label", row)))).toEqual(["eth", "eth.#9", "eth.#12"]);
        expect(text(id("coin-contract", rows[2]))).toBe(`${addressText("0dd0000000000000000000000000000000000001")} calls itself “ETH”. Not named by the bridge.`);
        expect(text(id("coin-said", rows[1]))).toBe("calls itself “TEST”.");
        // (Of ETH itself there is no contract, and no claim.)
        expect([id("coin-contract", rows[0]), id("coin-said", rows[0])]).toEqual([null, null]);
        expect(ids("coin-label").filter((label) => text(label) === "ETH" || text(label) === "TEST")).toEqual([]);
    });

    // THE FAULT THIS CATCHES: a coin kept on the screen from an earlier answer (a list held in the page) after the plugin says there is none.
    it("a coin is shown only while the plugin's answer says it: none in the answer is none on the page", async () => {
        await draw("/bridge", null);
        await say("public", "public.said.answer", false);
        expect(ids("vault-coin").map((row) => row.getAttribute("data-coin"))).toEqual(["eth", "eth.#9", "eth.#12"]);
        // (The next answer has no coin of token 12, and token 9 is named in it: exactly what it says is shown.)
        await say("public", "public.coins.answer", false);
        expect(ids("vault-coin").map((row) => row.getAttribute("data-coin"))).toEqual(["eth", "eth.usdt"]);
        await say("public", "public.not-set-up.answer", false);
        expect(ids("vault-coin")).toEqual([]);
        expect(ids("coin-label")).toEqual([]);
        expect(text($("main"))).toBe("The bridge is not set up on this network.");
    });

    // THE FAULTS THIS CATCHES: a coin's withdrawal sent with ETH's token or at ETH's scale; ETH's fee charged on it.
    it("Move out takes a coin: its own fee and places before the press, and the press sends its token and its units", async () => {
        await draw();
        await say("public", "public.coins.answer");
        await say("mine", "mine.coins.answer");
        await press(button("Move out"));
        const sheet = id("move-out")!;
        expect($$("option", id("out-coin", sheet)!).map(text)).toEqual(["eth", "eth.usdt"]);
        await choose(id("out-coin", sheet), "9");
        expect(text(id("out-fee", sheet))).toBe("0 eth.usdt");
        await type(id("out-amount", sheet), "200");
        await type(id("out-to", sheet), TO_2);
        expect(text(id("out-taken", sheet))).toBe("200 eth.usdt");
        // (Seven places are one more than this coin has: nothing is sent.)
        await type(id("out-amount", sheet), "0.0000001");
        await press(id("out-ask", sheet));
        expect(text(id("out-refused"))).toBe("this coin has at most 6 decimal places");
        expect(asks()).toEqual([]);
        await type(id("out-amount", sheet), "200");
        await press(id("out-ask", sheet));
        expect(asks()).toEqual([{ account: "alicesmith", method: "withdraw", args: { token: 9, address: TO_2, amount: 200000000 } }]);
    });

    it("a coin's withdrawal is a row of that coin, from the first: pending, waiting, in its batch and paid", async () => {
        await draw();
        await say("public", "public.coins.answer");
        await say("mine", "mine.coin-pending.answer");
        let row = ids("withdrawal")[0];
        expect([text($(".t b", row)), text(id("pending", row)), text($("small", row))]).toEqual(["Move out 200 eth.usdt", "Pending", `to ${TO_2} · fee 0`]);
        await say("mine", "mine.coin-waiting.answer");
        row = ids("withdrawal")[0];
        expect([text($(".t b", row)), text(id("state", row)), row.getAttribute("data-request")]).toEqual(["Move out 200 eth.usdt", "waiting for a batch", "3"]);
        expect(text(id("held-amount", byCoin("held", "eth.usdt")!))).toBe("49.75");
        // (The rows of ETH are still ETH's.)
        expect(ids("withdrawal").map((one) => text($(".t b", one)))).toEqual(["Move out 200 eth.usdt", "Move out 0.0005 eth", "Move out 0.008 eth"]);
        await say("public", "public.mixed.answer");
        await say("mine", "mine.coin-in-batch.answer");
        row = ids("withdrawal")[0];
        expect(text(id("state", row))).toBe("in batch 1, signed 2 of 3");
        // Its batch pays two coins: what it pays in all, coin by coin, and each payment with its coin.
        await press(id("state", row));
        await sayToLast("batch.mixed.answer");
        const sheet = id("batch")!;
        expect(text(id("batch-sums", sheet))).toBe("In all: 0.001 eth, 200 eth.usdt");
        expect($$("li", id("batch-payments", sheet)!).map(text)).toEqual([`0.001 ethto ${TO}`, `200 eth.usdtto ${TO_2}`]);
        await say("public", "public.settled.answer");
        await say("mine", "mine.coin-paid.answer");
        expect(text(id("state", ids("withdrawal")[0]))).toBe("paid");
        expect(text(id("reserve", byCoin("vault-coin", "eth.usdt")!))).toBe("50");
    });

    // THE FAULT THIS CATCHES: a batch opened under every row it pays (the walk's batch of three coins was drawn three times).
    it("a batch that pays several of her rows opens once, under the row that was pressed", async () => {
        await draw();
        await say("public", "public.settled.answer");
        await say("mine", "mine.two-of-a-batch.answer");
        const paid = () => ids("withdrawal").slice(0, 2);
        expect(paid().map((row) => [row.getAttribute("data-request"), text(id("state", row))])).toEqual([
            ["4", "paid"],
            ["3", "paid"],
        ]);
        await press(id("state", paid()[1]));
        expect(ids("batch").length).toBe(1);
        expect([id("batch", paid()[0]), id("batch", paid()[1]) !== null]).toEqual([null, true]);
        // The other row of the same batch: the batch is under that one now.
        await press(id("state", paid()[0]));
        expect(ids("batch").length).toBe(1);
        expect([id("batch", paid()[0]) !== null, id("batch", paid()[1])]).toEqual([true, null]);
        // The same row again: closed.
        await press(id("state", paid()[0]));
        expect(ids("batch")).toEqual([]);
    });

    // THE FAULT THIS CATCHES: a coin's deposit shown as one call (the vault cannot take a coin it was not allowed), or in the wrong order.
    it("Move in takes a coin: the coin's own call that allows the vault, then the vault's deposit, each in the plugin's words", async () => {
        await draw();
        await say("public", "public.coins.answer");
        await say("mine", "mine.coins.answer");
        await press(button("Move in"));
        const sheet = id("move-in")!;
        await choose(id("in-coin", sheet), "9");
        expect(text(id("in-get", sheet))).toBe("eth.usdt, one for one, less 0.1%");
        await type(id("in-amount", sheet), "2.5");
        const call = (to: string, words: string): EthCall => ({ chain_id: "1337", to, value_wei: "0", data: "095ea7b3", text: words });
        plugin.answers = {
            approve_call: call(COIN_CONTRACT.slice(2).toLowerCase(), "Allow the vault to take 2.500000 eth.usdt from you"),
            deposit_call: call(VAULT.slice(2).toLowerCase(), "Deposit 2.500000 eth.usdt into the vault, to be credited to alicesmith"),
        };
        await press(id("in-ask", sheet));
        expect(asks()).toEqual([
            { account: "alicesmith", method: "approve_call", args: { token: 9, amount: 2500000 } },
            { account: "alicesmith", method: "deposit_call", args: { token: 9, amount: 2500000 } },
        ]);
        expect(ids("in-step", sheet).map(text)).toEqual(["1. Allow the vault", "2. Deposit"]);
        expect(ids("call-text", sheet).map(text)).toEqual(["Allow the vault to take 2.500000 eth.usdt from you", "Deposit 2.500000 eth.usdt into the vault, to be credited to alicesmith"]);
        expect(ids("call-to", sheet).map(text)).toEqual([COIN_CONTRACT, VAULT]);
        expect(text(id("in-next", sheet))).toContain("Send these, in this order, from an Ethereum wallet of your own");
        // Another coin chosen: the calls shown are not its calls, and go.
        await choose(id("in-coin", sheet), "7");
        expect(ids("call", sheet)).toEqual([]);
    });

    // THE FAULT THIS CATCHES: a deposit's call for the amount typed before shown under another amount; the second
    // call of a coin's deposit asked for after the amount it was for is gone.
    it("Move in shows no call that comes after another amount was typed, and asks nothing more for the amount that went", async () => {
        await draw();
        await say("public", "public.coins.answer");
        await say("mine", "mine.coins.answer");
        await press(button("Move in"));
        const sheet = id("move-in")!;
        const call = (to: string, words: string): EthCall => ({ chain_id: "1337", to, value_wei: "0", data: "095ea7b3", text: words });
        // ETH: one call.
        await type(id("in-amount", sheet), "0.01");
        await press(id("in-ask", sheet));
        await type(id("in-amount", sheet), "0.02");
        expect((id("in-ask", sheet) as HTMLButtonElement).disabled).toBe(false);
        await act(async () => plugin.answer("deposit_call", call(VAULT.slice(2).toLowerCase(), "Deposit 0.01000000 ETH into the vault, to be credited to alicesmith")));
        await settle();
        expect([id("call", sheet), id("in-next", sheet), id("in-refused", sheet)]).toEqual([null, null, null]);
        // A coin: the call that allows the vault comes after another amount was typed; the deposit's is not asked for.
        await choose(id("in-coin", sheet), "9");
        await type(id("in-amount", sheet), "2.5");
        const before = plugin.calls.length;
        await press(id("in-ask", sheet));
        await type(id("in-amount", sheet), "3");
        await act(async () => plugin.answer("approve_call", call(COIN_CONTRACT.slice(2).toLowerCase(), "Allow the vault to take 2.500000 eth.usdt from you")));
        await settle();
        expect(plugin.calls.slice(before).map((one) => one.method)).toEqual(["approve_call"]);
        expect([id("call", sheet), id("in-next", sheet)]).toEqual([null, null]);
    });

    // THE FAULT THIS CATCHES: ETH's deposit call shown under a coin chosen after it was asked for; a refusal of an
    // amount typed before said of the amount on the screen.
    it("Move in shows no call that comes after another coin was chosen, and no refusal that comes after another amount was typed", async () => {
        await draw();
        await say("public", "public.coins.answer");
        await say("mine", "mine.coins.answer");
        await press(button("Move in"));
        const sheet = id("move-in")!;
        await type(id("in-amount", sheet), "0.01");
        await press(id("in-ask", sheet));
        await choose(id("in-coin", sheet), "9");
        const call: EthCall = { chain_id: "1337", to: VAULT.slice(2).toLowerCase(), value_wei: "0", data: "d0e30db0", text: "Deposit 0.01000000 ETH into the vault, to be credited to alicesmith" };
        await act(async () => plugin.answer("deposit_call", call));
        await settle();
        expect([id("call", sheet), id("in-next", sheet), id("in-refused", sheet)]).toEqual([null, null, null]);
        await press(id("in-ask", sheet));
        await type(id("in-amount", sheet), "0.02");
        await act(async () => plugin.answer("approve_call", new Error("the bridge takes no deposits now: it is stopped")));
        await settle();
        expect([id("call", sheet), id("in-refused", sheet), disabled(id("in-ask", sheet))]).toEqual([null, null, false]);
    });

    it("Bring another token hands the contract's address to the plugin as typed, and shows its call or its refusal", async () => {
        await draw();
        await say("public", "public.coins.answer");
        await say("mine", "mine.coins.answer");
        await press(button("Bring another token"));
        const sheet = id("bring")!;
        expect(text(id("bring-shown", sheet))).toBe("eth.#N, until the bridge names it");
        await type(id("bring-contract", sheet), COIN_CONTRACT);
        await press(id("bring-ask", sheet));
        expect(asks()).toEqual([{ account: "alicesmith", method: "register_call", args: { contract: COIN_CONTRACT } }]);
        await act(async () => plugin.answer("register_call", new Error("the bridge has that coin already: eth.usdt")));
        await settle();
        expect(text(id("bring-refused", sheet))).toBe("the bridge has that coin already: eth.usdt");
        await type(id("bring-contract", sheet), "0x5b1869d9a4c187f2eaa108f3062412ecf0526b24");
        expect(id("bring-refused", sheet)).toBeNull();
        await press(id("bring-ask", sheet));
        const call: EthCall = { chain_id: "1337", to: VAULT.slice(2).toLowerCase(), value_wei: "0", data: "4420e486", text: "Register the coin at 0x5B18…" };
        await act(async () => plugin.answer("register_call", call));
        await settle();
        expect([text(id("call-text", sheet)), text(id("call-to", sheet))]).toEqual(["Register the coin at 0x5B18…", VAULT]);
        expect(text(id("bring-next", sheet))).toContain("Nothing was sent.");
    });

    // THE FAULT THIS CATCHES: the call that registers a coin typed before shown under another address.
    it("Bring another token shows no call that comes after another address was typed", async () => {
        await draw();
        await say("public", "public.coins.answer");
        await say("mine", "mine.coins.answer");
        await press(button("Bring another token"));
        const sheet = id("bring")!;
        await type(id("bring-contract", sheet), COIN_CONTRACT);
        await press(id("bring-ask", sheet));
        await type(id("bring-contract", sheet), "0x5b1869d9a4c187f2eaa108f3062412ecf0526b24");
        expect((id("bring-ask", sheet) as HTMLButtonElement).disabled).toBe(false);
        const call: EthCall = { chain_id: "1337", to: VAULT.slice(2).toLowerCase(), value_wei: "0", data: "4420e486", text: "Register the coin at 0xC0c0…" };
        await act(async () => plugin.answer("register_call", call));
        await settle();
        expect([id("call", sheet), id("bring-next", sheet), id("bring-refused", sheet)]).toEqual([null, null, null]);
    });

    // THE FAULT THIS CATCHES: the plugin's refusal of an address typed before said of the address on the screen.
    it("Bring another token says no refusal that comes after another address was typed", async () => {
        await draw();
        await say("public", "public.coins.answer");
        await say("mine", "mine.coins.answer");
        await press(button("Bring another token"));
        const sheet = id("bring")!;
        await type(id("bring-contract", sheet), "0x12");
        await press(id("bring-ask", sheet));
        await type(id("bring-contract", sheet), COIN_CONTRACT);
        await act(async () => plugin.answer("register_call", new Error("that is not an Ethereum address: 40 hex digits")));
        await settle();
        expect([id("call", sheet), id("bring-refused", sheet), disabled(id("bring-ask", sheet))]).toEqual([null, null, false]);
    });

    // THE FAULT THIS CATCHES: the claim asked for another coin or another address than the row's.
    it("what the vault keeps is listed with its coin and address, and Claim asks the plugin for that coin's call for that address", async () => {
        await draw();
        await say("public", "public.said.answer");
        await say("mine", "mine.empty.answer");
        expect(id("kept-list")).toBeNull();
        await say("mine", "mine.kept.answer");
        const kept = ids("kept");
        expect(kept.map((row) => [row.getAttribute("data-coin"), text(id("kept-amount", row)), text($("small", row))])).toEqual([
            ["eth", "0.0005 eth", `there to claim, for ${addressText("254dffcd3277c0b1660f6d42efbb754edababc2b")}`],
        ]);
        await press(id("claim", kept[0]));
        expect(asks()).toEqual([{ account: "alicesmith", method: "claim_call", args: { token: 7, recipient: "254dffcd3277c0b1660f6d42efbb754edababc2b" } }]);
        const call: EthCall = { chain_id: "1337", to: VAULT.slice(2).toLowerCase(), value_wei: "0", data: "b4ba9e11", text: "Send on what the vault keeps of eth" };
        await act(async () => plugin.answer("claim_call", call));
        await settle();
        expect(text(id("call-text", ids("kept")[0]))).toBe("Send on what the vault keeps of eth");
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
        // (No other fee is announced: none is said.)
        expect([id("term-in-from"), id("term-in-next")]).toEqual([null, null]);
        // ANOTHER FEE IS ANNOUNCED: the fee as it is, and the announced one with when it begins.
        await say("public", "public.announced.answer");
        expect(text(id("term-in"))).toBe("0.1% of the amount; 50% of that goes to whoever publishes the proof");
        expect(text(id("term-in-from"))).toBe(`Brought over from ${timeText(1700090000n)} on, it costs`);
        expect(text(id("term-in-next"))).toBe("1% of the amount; 0% of that goes to whoever publishes the proof");
        await say("public", "public.answer");
        expect(text(id("term-out"))).toBe("0.00001 eth");
        expect(text(id("term-batch"))).toBe("when 1 move out waits, or after five minutes");
        expect(text(id("term-network"))).toBe("Ethereum chain 1337");
        expect(text(id("term-vault"))).toBe(VAULT);
        expect(text(id("term-treasury"))).toBe("@treasury");
        expect(text(id("term-signers"))).toContain("Two of three sign each batch:");
        expect($$("li", id("term-signers")!).map(text)).toEqual([`@sigone0x${"11".repeat(20)}`, `@sigtwo0x${"22".repeat(20)}`, `@sigtri0x${"33".repeat(20)}`]);
        expect($$("h2").map(text)).toEqual([
            "The bridge",
            "Other coins",
            "Its terms",
            "Moving in",
            "Bringing a deposit over",
            "Moving out",
            "The relay",
            "Your own Ethereum",
            "The Ethereum node",
            "The beacon node",
            "Keys",
            "What the wallet does not do yet",
        ]);
    });

    it("says a bridge that is not set up, and still how it works", async () => {
        await draw("/about", null);
        await say("public", "public.not-set-up.answer", false);
        expect(text(id("not-set-up"))).toBe("The bridge is not set up on this network.");
        expect(id("terms")).toBeNull();
        expect($$("h2").length).toBe(12);
        // (How another coin is named, and what a contract's own word is worth, is said whether or not a bridge is set up.)
        expect(text(id("about-coins"))).toContain("until then it is eth.#N beside its contract's address");
    });

    it("is where each i of the other screens leads, at the part that says it", async () => {
        const router = await draw();
        await say("public", "public.answer");
        await say("mine", "mine.empty.answer");
        const marks = $$("a.i");
        expect(marks.map((a) => [a.getAttribute("aria-label"), a.getAttribute("href")])).toEqual([
            ["About the bridge", "/about#bridge"],
            ["About moving out", "/about#move-out"],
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
        expect($$(".acct").map(text)).toEqual(["@eth", "@eth", "@treasury", "@sigone", "@sigtwo", "@sigtri"]);
    });
});

// ---------------------------------------------------------------------------
// THE ACCOUNT'S OWN ETHEREUM: the Wallet screen and Settings, drawn from the
// plugin's own answers to the page's two queries of it
// (../client-plugin/tests/page_queries.rs, the wallet's session), with the
// vault's pages on a network of the test's and Home's question as the test
// gives it.
// ---------------------------------------------------------------------------

import { addressText } from "@/lib/address";

/** The session's addresses and contracts, as the plugin says them. */
const ME = addressText("f39fd6e51aad88f6f4ce6ab8827279cfffb92266");
const TEST_COIN = "5fbdb2315678afecb367f032d93f642f64180aa3";
const USDT_COIN = "e7f1725e7734ce288f8367e1bb143e90bb3f0512";
const ODD_COIN = "0dd0000000000000000000000000000000000001";

/** The two calls the Wallet makes when it is opened: answered at once. */
const quiet = () => void (plugin.answers = { wallet_open: null, wallet_read: null });
const methods = (from = 0) => plugin.calls.slice(from).map((call) => call.method);
/** The person comes back to the page. */
const comeBack = async () => {
    await act(async () => fronts.forEach((tell) => tell()));
    await settle();
};
/** Choosing in a list, as a browser does it. */
const choose = async (element: Element | null, value: string) => {
    expect(element, "the list is on the page").toBeTruthy();
    await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value")!.set!.call(element, value);
        element!.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await settle();
};
const disabled = (element: Element | null | undefined) => (element as HTMLButtonElement | null | undefined)?.disabled;

describe("the Wallet screen", () => {
    // THE FAULTS THIS CATCHES: a read nobody asked for (on an answer, on a timer); the vault not asked before the
    // read; a call as nobody; a screen that is gone still being told the person came back.
    it("asks the vault and then reads Ethereum when it is opened and when the person comes back (and tells the plugin she arrived, for her deposits), and the read alone on a press: never otherwise", async () => {
        await draw("/");
        expect(plugin.calls).toEqual([
            { account: "alicesmith", method: "wallet_open", args: { seed: "", more: 0 } },
            { account: "alicesmith", method: "deposit_read", args: {} },
        ]);
        await act(async () => plugin.answer("wallet_open", null));
        await settle();
        expect(plugin.calls.slice(2)).toEqual([{ account: "alicesmith", method: "wallet_read", args: {} }]);
        await act(async () => plugin.answer("wallet_read", null));
        await settle();
        // The plugin's answers come, one after another: the screen draws them and asks for nothing.
        await say("wallet", "wallet.ready.answer");
        await say("servers", "servers.own.answer");
        await say("wallet", "wallet.reading.answer");
        await say("wallet", "wallet.read.answer");
        await say("servers", "servers.answering.answer");
        expect(methods()).toEqual(["wallet_open", "deposit_read", "wallet_read"]);
        // She comes back to it.
        quiet();
        await comeBack();
        expect(methods(3)).toEqual(["wallet_open", "deposit_read", "wallet_read"]);
        // "Read again".
        await press(id("read-again"));
        expect(methods(6)).toEqual(["wallet_read"]);
        expect([plugin.opens("wallet"), plugin.opens("servers")]).toEqual([1, 1]);
        // Another screen: nobody of this one is told any more.
        expect(fronts.size).toBe(1);
        await press(id("tab-relay"));
        expect(fronts.size).toBe(0);
        await comeBack();
        expect(methods(7)).toEqual([]);
    });

    it("nobody signed in: the words to sign in, and nothing is asked of the plugin", async () => {
        await draw("/", null);
        expect(text($("main"))).toBe("Sign in to see your own Ethereum: its address, what it holds, and to send.Sign in");
        expect([plugin.calls.length, plugin.opens("wallet"), plugin.opens("servers")]).toEqual([0, 0, 0]);
        await press(button("Sign in"));
        expect(signedIn).toBe(1);
        await comeBack();
        expect(plugin.calls).toEqual([]);
    });

    it("waits in words; and before the vault has been asked it says no state of it", async () => {
        quiet();
        await draw("/");
        expect(text($("main"))).toBe("Reading your wallet…");
        await say("wallet", "wallet.not-asked.answer");
        expect([text(id("network")), text(id("no-address")), text(id("as-of"))]).toEqual(["Ethereum chain 1337", "…", "not read yet"]);
        expect([id("vault"), id("address"), id("open-send"), id("read-said")]).toEqual([null, null, null, null]);
        expect(ids("coin").map(text)).toEqual(["ETHEther…"]);
        expect(text(id("sends"))).toBe("Nothing sent.");
    });

    it("the bridge not set up: said, with nothing of a wallet", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.no-bridge.answer");
        expect(text($("main"))).toBe("The bridge is not set up on this network, and it is the bridge that says which Ethereum network your wallet is on.");
    });

    it("another account's answer is shown to nobody", async () => {
        quiet();
        await draw("/", "bob");
        await say("wallet", "wallet.coins.answer");
        expect(text($("main"))).toBe("Reading your wallet…");
        expect(plugin.calls.every((call) => call.account === "bob")).toBe(true);
        expect(methods().sort()).toEqual(["deposit_read", "wallet_open", "wallet_read"]);
    });

    // THE FAULT THIS CATCHES: a vault with nothing to press; the page going to the vault's page itself (it is in
    // Home's frame, which may not move the tab: the link opens a tab of its own).
    it("no vault on this device, or a locked one: said in the plugin's words, with the client's own screen as a link that opens a tab of its own", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.no-vault.answer");
        expect(text(id("vault-said"))).toBe("This account has no vault on this device.");
        let link = id("open-vault")!;
        expect([text(link), link.tagName, link.getAttribute("target")]).toEqual(["Make it with your passkey", "A", "_blank"]);
        expect(link.getAttribute("href")).toBe("https://supervisor.psibase.example/sign-in.html?step=vault&account=alicesmith&return=https%3A%2F%2Fhome.psibase.example%2F%40eth%2F");
        expect(text(id("no-address"))).toBe("Your address shows here once your vault is open.");
        expect([id("open-send"), id("open-receive")]).toEqual([null, null]);

        // Locked: what was kept and read still shows; a send is not offered.
        await say("wallet", "wallet.locked.answer");
        expect(text(id("vault-said"))).toBe("Your vault is locked.");
        link = id("open-vault")!;
        expect([text(link), link.getAttribute("target"), link.getAttribute("href")?.startsWith("https://supervisor.psibase.example/sign-in.html?step=vault&account=alicesmith&")]).toEqual(["Open it with your passkey", "_blank", true]);
        expect(text(id("address"))).toBe(ME);
        expect(ids("coin").map((coin) => text(id("coin-amount", coin)))).toEqual(["3.9999769", "1000", "2500", "12345"]);
        expect([disabled(id("open-send")), disabled(id("open-receive"))]).toEqual([true, false]);
        // She opens it there and comes back: the vault is asked again.
        const before = plugin.calls.length;
        await comeBack();
        expect(methods(before)).toEqual(["wallet_open", "deposit_read", "wallet_read"]);
        await say("wallet", "wallet.in-block.answer");
        expect([id("vault"), disabled(id("open-send"))]).toEqual([null, false]);
    });

    it("the address: whole, in the checksum form, with Copy; Receive says it again, with no picture", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.ready.answer");
        expect([text(id("address")), text(id("address-of"))]).toEqual(["0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266", "Your address"]);
        expect(text(id("address-card"))).toBe("0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266Your addressCopy");
        expect(id("address-pick")).toBeNull();
        await press(id("open-receive"));
        expect(text(id("receive"))).toBe("Receive0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266ETH and any ERC20 coin, on Ethereum chain 1337.CopyClose");
        // (No QR code in this part.)
        expect($("svg, canvas, img", id("receive")!)).toBeNull();
        await press(button("Close", id("receive")!));
        expect(id("receive")).toBeNull();
    });

    // THE FAULT THIS CATCHES: "not allowed" drawn as a node that fails (the person would change nodes for nothing),
    // and a host the person never allowed with no word of how it is allowed.
    it("no node, a node that is not allowed, one that does not answer: each in the plugin's words, and only the second is Home's to ask about", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.no-node.answer");
        await say("servers", "servers.none.answer");
        expect(text(id("read-said"))).toBe("No Ethereum node is set for this network. Give your own in Settings.");
        expect(id("not-allowed")).toBeNull();

        await say("wallet", "wallet.not-allowed.answer");
        await say("servers", "servers.not-allowed.answer");
        expect(text(id("read-said"))).toBe("node.example is not allowed: you have not allowed this app to reach it.");
        // (This tree's Home has no question for a list of hosts yet.)
        expect(text(id("not-allowed"))).toBe("Allowing node.example is Home's to ask you.This network cannot ask yet.");
        expect([text(id("cannot-ask")), id("ask-home")]).toEqual(["This network cannot ask yet.", null]);
        expect(text(id("as-of"))).toBe("not read yet");

        await say("wallet", "wallet.not-answering.answer");
        await say("servers", "servers.not-answering.answer");
        expect(text(id("read-said"))).toBe("node.example is not answering: it answered HTTP 503.");
        expect(id("not-allowed")).toBeNull();
        expect(text($("main"))).not.toContain("not allowed");
    });

    // THE FAULTS THIS CATCHES: Home asked with nobody pressing; asked twice for one press; a host that is allowed
    // asked about; nothing read after a yes.
    it("where Home can be asked: one press asks once, about the hosts that are not allowed, and a yes reads again", async () => {
        const asked: string[][] = [];
        let answer: (said: { domain: string; allowed: boolean }[]) => void = () => undefined;
        let refuse: (why: Error) => void = () => undefined;
        askHosts = (domains) => {
            asked.push([...domains]);
            return new Promise((resolve, reject) => ((answer = resolve), (refuse = reject)));
        };
        quiet();
        await draw("/");
        await say("wallet", "wallet.not-allowed.answer");
        await say("servers", "servers.not-allowed.answer");
        expect([id("cannot-ask"), asked.length]).toEqual([null, 0]);
        const before = plugin.calls.length;
        await press(id("ask-home"));
        expect(asked).toEqual([["node.example"]]);
        // (While Home asks her, there is nothing to press again.)
        expect(disabled(id("ask-home"))).toBe(true);
        await act(async () => answer([{ domain: "node.example", allowed: true }]));
        await settle();
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "wallet_read", args: {} }]);
        expect([asked.length, id("ask-said")]).toEqual([1, null]);
        // She says no: said, and nothing is read.
        await press(id("ask-home"));
        await act(async () => answer([{ domain: "node.example", allowed: false }]));
        await settle();
        expect([text(id("ask-said")), plugin.calls.length, asked.length]).toEqual(["Not allowed.", before + 1, 2]);
        // Home does not answer: its words.
        await press(id("ask-home"));
        await act(async () => refuse(new Error("no answer from Home")));
        await settle();
        expect([text(id("ask-said")), plugin.calls.length, disabled(id("ask-home"))]).toEqual(["no answer from Home", before + 1, false]);
    });

    it("a read under way is said and cannot be asked for again; then what is held, and as of when", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.reading.answer");
        expect([text(id("as-of")), disabled(id("read-again"))]).toEqual(["reading…", true]);
        await say("wallet", "wallet.read.answer");
        expect([text(id("as-of")), disabled(id("read-again")), id("read-said")]).toEqual(["as of 15 Jan 2027, 08:01:00", false, null]);
        expect(ids("coin").map(text)).toEqual(["ETHEther5"]);
    });

    it("the node used in place of one that did not answer is said, in the plugin's words", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.fallback.answer");
        await say("servers", "servers.mainnet.answer");
        expect(text(id("network"))).toBe("Ethereum Mainnet");
        expect(text(id("read-said"))).toBe("ethereum-rpc.publicnode.com is not answering: it answered HTTP 503. Using ethereum.rpc.thirdweb.com.");
        expect([text(id("coin-amount")), id("not-allowed")]).toEqual(["0.25", null]);
    });

    // THE FAULTS THIS CATCHES: a contract's word for itself drawn as a name (a coin that calls itself "ETH" looking
    // like ETH); an amount scaled by another coin's decimals, or rounded; a coin with no decimals given some.
    it("the coins: ETH by the app's word; an ERC20 by what its contract says, in quotes, beside its address; each amount exact in its own decimals", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.coins.answer");
        const coins = ids("coin");
        expect(coins.map((coin) => coin.getAttribute("data-contract"))).toEqual(["", TEST_COIN, USDT_COIN, ODD_COIN]);
        expect(coins.map((coin) => text(id("coin-symbol", coin)))).toEqual(["ETH", "“TEST”", "“USDT”", "“ETH”"]);
        expect(coins.map((coin) => text(id("coin-amount", coin)))).toEqual(["5", "1000", "2500", "12345"]);
        expect(text(coins[0])).toBe("ETHEther5");
        expect(text(coins[2])).toBe(`“USDT”calls itself “Tether USD”${addressText(USDT_COIN)}2500Remove`);
        expect(text(coins[3])).toBe(`“ETH”calls itself “Ether (real, trust me)”, and says no decimals${addressText(ODD_COIN)}12345Remove`);
        expect(text(id("as-of"))).toBe("as of 15 Jan 2027, 08:01:03");
        // A coin is taken off the list by the plugin; ETH cannot be.
        expect(id("coin-remove", coins[0])).toBeNull();
        const before = plugin.calls.length;
        await press(id("coin-remove", coins[1]));
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "wallet_remove_token", args: { contract: TEST_COIN } }]);
        await act(async () => plugin.answer("wallet_remove_token", new Error("that coin is not on your list")));
        await settle();
        expect(text(id("wallet-refused"))).toBe("that coin is not on your list");
    });

    // THE FAULT THIS CATCHES: a send not shown until a block has it, or shown as done before one has.
    it("what was sent: at once, as sent; then the block it is in, or that it failed there", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.sent.answer");
        let rows = ids("sent");
        expect(rows.map((row) => [text(id("sent-what", row)), text(id("state", row))])).toEqual([["Sent 1 ETH", "sent"]]);
        expect(rows[0].getAttribute("data-hash")).toBe("7c1b418b8d561299be85d2987cd7802cf1f7927e5e3634579cd75c512a75e9e1");
        expect(text(rows[0])).toBe(`Sent 1 ETHsentto ${TO} · 15 Jan 2027, 08:01:130x7c1b418b8d561299be85d2987cd7802cf1f7927e5e3634579cd75c512a75e9e1`);
        await say("wallet", "wallet.in-block.answer");
        rows = ids("sent");
        expect(rows.map((row) => [text(id("sent-what", row)), text(id("state", row))])).toEqual([
            ["Sent 40 “USDT”", "failed in block 78"],
            ["Sent 1 ETH", "in block 77"],
        ]);
        expect(id("sent-from", rows[0])).toBeNull();
    });

    it("another wallet of the vault's, with two addresses: which is shown, the other at a choice, and what another address sent says which", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.imported.answer");
        const first = addressText("58a57ed9d8d624cbd12e2c467d34787555bb1b25");
        const second = addressText("0d3eb21b6b21833a4939cfff4810e9ae0758e12c");
        expect([text(id("address")), text(id("address-of"))]).toEqual([first, "Your address, 1 of 2 · Brought in, 1"]);
        expect($$("option", id("address-pick")!).map(text)).toEqual([`1: ${first}`, `2: ${second}`]);
        // (Nothing was read of this wallet yet.)
        expect(ids("coin").map((coin) => text(id("coin-amount", coin)))).toEqual(["…", "…", "…", "…"]);
        await choose(id("address-pick"), "1");
        expect([text(id("address")), text(id("address-of"))]).toEqual([second, "Your address, 2 of 2 · Brought in, 1"]);
        expect(ids("sent").map((row) => text(id("sent-from", row)))).toEqual([`from ${ME}`, `from ${ME}`]);
    });
});

describe("Send", () => {
    const QUOTE: Quote = {
        from: "f39fd6e51aad88f6f4ce6ab8827279cfffb92266",
        coin: USDT_COIN,
        to: "ffcf8fdee72ac11b5c542428b35eef5769c409f0",
        amount: "0000000000000000000000000000000000000000000000000000000002625A00",
        nonce: 4,
        estimate: 52000,
        gas: 62400,
        base_fee: 1000000000,
        tip: 100000000,
        max_fee: 2100000000,
        // (52,000 gas at 1.1 gwei; 62,400 gas at 2.1 gwei: as a call answers bytes, in hex of either case.)
        fee: "00000000000000000000000000000000000000000000000000003405E9AE6000",
        fee_most: "0000000000000000000000000000000000000000000000000000772e20a6c000",
        server: "node.example",
    };
    const opened = async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.coins.answer");
        await press(id("open-send"));
        return id("send")!;
    };

    // THE FAULTS THIS CATCHES: an amount scaled by ETH's decimals for another coin; the address rewritten on its
    // way; something sent that was not reviewed; a send with one press.
    it("is two presses: Review asks what it costs with exactly what was typed, in the coin's own decimals, and Send sends exactly that", async () => {
        const sheet = await opened();
        expect($$("option", id("send-coin", sheet)!).map((option) => [text(option), option.getAttribute("value")])).toEqual([
            ["ETH", ""],
            ["“TEST”", TEST_COIN],
            ["“USDT”", USDT_COIN],
            ["“ETH”", ODD_COIN],
        ]);
        expect([text(id("send-held", sheet)), id("send-contract", sheet), id("send-quote", sheet), id("send-go", sheet)]).toEqual(["5 ETH", null, null, null]);
        await choose(id("send-coin", sheet), USDT_COIN);
        expect([text(id("send-held", sheet)), text(id("send-contract", sheet))]).toEqual(["2500 “USDT”", `The coin at ${addressText(USDT_COIN)}`]);
        await type(id("send-to", sheet), ` ${TO} `);
        await type(id("send-amount", sheet), "40");
        const before = plugin.calls.length;
        await press(id("send-review", sheet));
        const send = { from: "f39fd6e51aad88f6f4ce6ab8827279cfffb92266", coin: USDT_COIN, to: ` ${TO} `, amount: `${"0".repeat(57)}2625a00` };
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "wallet_quote", args: send }]);
        expect(send.amount.length).toBe(64);
        // (Until the plugin has answered there is nothing to send.)
        expect([id("send-go", sheet), disabled(id("send-review", sheet))]).toEqual([null, true]);
        await act(async () => plugin.answer("wallet_quote", QUOTE));
        await settle();
        expect([text(id("send-fee", sheet)), text(id("send-fee-most", sheet)), text(id("send-server", sheet))]).toEqual(["about 0.0000572 ETH", "0.00013104 ETH", "node.example"]);
        // WHAT THE PRESS SENDS IS ON THE SCREEN, as the plugin says it reviewed it: how much of which coin, and to whom.
        expect([text(id("send-what", sheet)), text(id("send-whom", sheet))]).toEqual(["40 “USDT”", TO]);
        expect(id("send-review", sheet)).toBeNull();
        await press(id("send-go", sheet));
        expect(plugin.calls.slice(before + 1)).toEqual([{ account: "alicesmith", method: "wallet_send", args: send }]);
        await act(async () => plugin.answer("wallet_send", "c1a03bd66ed461fde36dc50798cb948e4d4bb7d8158a28b0bb16651b113a7dd0"));
        await settle();
        // Sent: the sheet is gone, and the row is the plugin's to say.
        expect(id("send")).toBeNull();
    });

    it("what is typed after a review drops it: there is nothing to send until it is reviewed again", async () => {
        const sheet = await opened();
        await type(id("send-to", sheet), TO);
        await type(id("send-amount", sheet), "1");
        await press(id("send-review", sheet));
        await act(async () => plugin.answer("wallet_quote", { ...QUOTE, coin: "" }));
        await settle();
        expect(!!id("send-go", sheet)).toBe(true);
        await type(id("send-amount", sheet), "2");
        expect([id("send-go", sheet), id("send-quote", sheet), !!id("send-review", sheet)]).toEqual([null, null, true]);
        const before = plugin.calls.length;
        await press(id("send-review", sheet));
        expect((plugin.calls[before].args as { amount: string }).amount).toBe(`${"0".repeat(48)}1bc16d674ec80000`);
    });

    // THE FAULT THIS CATCHES (issue 3138): a review that answers after the person typed something else taken as the
    // review of what is on the screen, so that the press sends an address and an amount the screen no longer shows.
    it("a review that answers after something else was typed is no review: no Send is offered, and the next review is of what is typed now", async () => {
        const sheet = await opened();
        await type(id("send-to", sheet), TO);
        await type(id("send-amount", sheet), "1");
        const before = plugin.calls.length;
        await press(id("send-review", sheet));
        // Before the plugin answers, another address and another amount are typed.
        await type(id("send-to", sheet), TO_2);
        await type(id("send-amount", sheet), "2");
        expect(id("send-go", sheet)).toBeNull();
        // The answer comes, for what was typed before: it is the review of nothing on the screen.
        await act(async () => plugin.answer("wallet_quote", { ...QUOTE, coin: "" }));
        await settle();
        expect([id("send-go", sheet), id("send-quote", sheet), !!id("send-review", sheet)]).toEqual([null, null, true]);
        expect(methods(before)).toEqual(["wallet_quote"]);
        // (And the review that was on its way did not hold the form: one can be asked for at once.)
        expect(disabled(id("send-review", sheet))).toBe(false);
        // The review of what is typed now is asked with that, and that is what Send sends.
        await press(id("send-review", sheet));
        const send = { from: "f39fd6e51aad88f6f4ce6ab8827279cfffb92266", coin: "", to: TO_2, amount: `${"0".repeat(48)}1bc16d674ec80000` };
        expect(plugin.calls.slice(before + 1)).toEqual([{ account: "alicesmith", method: "wallet_quote", args: send }]);
        await act(async () => plugin.answer("wallet_quote", { ...QUOTE, coin: "", to: "22d491bde2303f2f43325b2108d26f1eaba1e32b", amount: send.amount }));
        await settle();
        expect([text(id("send-what", sheet)), text(id("send-whom", sheet))]).toEqual(["2 ETH", TO_2]);
        await press(id("send-go", sheet));
        expect(plugin.calls.slice(before + 2)).toEqual([{ account: "alicesmith", method: "wallet_send", args: send }]);
    });

    it("a refusal that comes after something else was typed is said of nothing", async () => {
        const sheet = await opened();
        await type(id("send-to", sheet), "not an address");
        await type(id("send-amount", sheet), "1");
        await press(id("send-review", sheet));
        await type(id("send-to", sheet), TO);
        await act(async () => plugin.answer("wallet_quote", new Error("that is not an Ethereum address: 40 hex digits")));
        await settle();
        expect([id("send-refused", sheet), id("send-go", sheet), disabled(id("send-review", sheet))]).toEqual([null, null, false]);
    });

    // THE FAULT THIS CATCHES: something typed while a send is on its way freeing the form, so that a second send can
    // be reviewed and pressed before the vault has answered for the first.
    it("something typed while a send is on its way does not free the form: nothing more is asked until the send is answered", async () => {
        const sheet = await opened();
        await type(id("send-to", sheet), TO);
        await type(id("send-amount", sheet), "1");
        await press(id("send-review", sheet));
        await act(async () => plugin.answer("wallet_quote", { ...QUOTE, coin: "" }));
        await settle();
        const before = plugin.calls.length;
        await press(id("send-go", sheet));
        await type(id("send-amount", sheet), "2");
        expect([id("send-go", sheet), disabled(id("send-review", sheet))]).toEqual([null, true]);
        await press(id("send-review", sheet));
        expect(methods(before)).toEqual(["wallet_send"]);
        // The send is answered (refused here): its words are said, and the form is free again.
        await act(async () => plugin.answer("wallet_send", new Error("vault-locked: your vault is locked on this device: open it with your passkey")));
        await settle();
        expect([text(id("send-refused", sheet)), disabled(id("send-review", sheet))]).toEqual(["vault-locked: your vault is locked on this device: open it with your passkey", false]);
    });

    // THE FAULTS THIS CATCHES: a review of a coin the list does not have drawn with a name, or with places it was not
    // said to have; the box drawn from the fields, where the plugin's answer is what the review is of.
    it("a review of a coin that is not on the list says the coin's address and the amount in its smallest part; the address is the one the plugin read", async () => {
        const sheet = await opened();
        await type(id("send-to", sheet), TO);
        await type(id("send-amount", sheet), "1");
        await press(id("send-review", sheet));
        // (The plugin's answer is the review: here it names another address than the field holds, and the box says the plugin's.)
        await act(async () => plugin.answer("wallet_quote", { ...QUOTE, coin: "ab".repeat(20), to: "22d491bde2303f2f43325b2108d26f1eaba1e32b" }));
        await settle();
        expect(text(id("send-what", sheet))).toBe(`40000000 of the smallest part of the coin at ${addressText("ab".repeat(20))}`);
        expect(text(id("send-whom", sheet))).toBe(TO_2);
    });

    it("says a refusal in the plugin's words and keeps what was typed; what is not a number of this coin is not sent on at all", async () => {
        const sheet = await opened();
        await type(id("send-to", sheet), "not an address");
        await type(id("send-amount", sheet), "1");
        await press(id("send-review", sheet));
        await act(async () => plugin.answer("wallet_quote", new Error("that is not an Ethereum address: 40 hex digits")));
        await settle();
        expect(text(id("send-refused", sheet))).toBe("that is not an Ethereum address: 40 hex digits");
        expect((id("send-to", sheet) as HTMLInputElement).value).toBe("not an address");
        const before = plugin.calls.length;
        // A coin with six places, and seven typed; a coin with none, and a fraction typed.
        await choose(id("send-coin", sheet), USDT_COIN);
        await type(id("send-amount", sheet), "0.0000001");
        await press(id("send-review", sheet));
        expect(text(id("send-refused", sheet))).toBe("this coin has at most 6 decimal places");
        await choose(id("send-coin", sheet), ODD_COIN);
        await type(id("send-amount", sheet), "1.5");
        await press(id("send-review", sheet));
        expect(text(id("send-refused", sheet))).toBe("this coin has no decimal places: an amount of it is a whole number");
        expect(plugin.calls.length).toBe(before);
        // A send the plugin refuses (the vault was locked meanwhile): its words, and the sheet stays.
        await type(id("send-amount", sheet), "5");
        await press(id("send-review", sheet));
        await act(async () => plugin.answer("wallet_quote", { ...QUOTE, coin: ODD_COIN }));
        await settle();
        await press(id("send-go", sheet));
        await act(async () => plugin.answer("wallet_send", new Error("vault-locked: your vault is locked on this device: open it with your passkey")));
        await settle();
        expect(text(id("send-refused", sheet))).toBe("vault-locked: your vault is locked on this device: open it with your passkey");
        expect(!!id("send")).toBe(true);
    });
});

describe("Add a token", () => {
    const SAID: TokenSaid = { contract: USDT_COIN, symbol: "USDT", name: "Tether USD", decimals: 6 };
    const opened = async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.read.answer");
        await press(id("open-token"));
        return id("add-token")!;
    };

    // THE FAULTS THIS CATCHES: a coin added before the person saw what its contract says; what it says drawn as a
    // name; nothing read after it is added (what is held of it would not show).
    it("asks the contract first and shows what it says of itself, in quotes, before anything is added; adding it reads again", async () => {
        const sheet = await opened();
        expect([id("token-said", sheet), id("token-add", sheet)]).toEqual([null, null]);
        await type(id("token-contract", sheet), `0x${USDT_COIN}`);
        const before = plugin.calls.length;
        await press(id("token-ask", sheet));
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "wallet_token", args: { contract: `0x${USDT_COIN}` } }]);
        expect(id("token-add", sheet)).toBeNull();
        await act(async () => plugin.answer("wallet_token", SAID));
        await settle();
        expect(text(id("token-said", sheet))).toBe(
            `The contract${addressText(USDT_COIN)}Calls itself“USDT”Says its name is“Tether USD”Says its decimals are6Any contract can call itself anything. The address is what the coin is.`,
        );
        await press(id("token-add", sheet));
        expect(plugin.calls.slice(before + 1)).toEqual([{ account: "alicesmith", method: "wallet_add_token", args: { contract: USDT_COIN } }]);
        await act(async () => plugin.answer("wallet_add_token", null));
        await settle();
        expect(plugin.calls.slice(before + 2)).toEqual([{ account: "alicesmith", method: "wallet_read", args: {} }]);
        expect(id("add-token")).toBeNull();
    });

    it("a contract that says nothing of itself is shown as that; another address typed drops what the first said; a refusal is the plugin's words", async () => {
        const sheet = await opened();
        await type(id("token-contract", sheet), ODD_COIN);
        await press(id("token-ask", sheet));
        await act(async () => plugin.answer("wallet_token", { contract: ODD_COIN, symbol: "", name: "", decimals: null }));
        await settle();
        expect([text(id("token-symbol", sheet)), text(id("token-name", sheet)), text(id("token-decimals", sheet))]).toEqual(["nothing", "nothing", "none: an amount of it is a whole number"]);
        await type(id("token-contract", sheet), "0x12");
        expect([id("token-said", sheet), id("token-add", sheet), !!id("token-ask", sheet)]).toEqual([null, null, true]);
        delete plugin.answers.wallet_token;
        await press(id("token-ask", sheet));
        await act(async () => plugin.answer("wallet_token", new Error("that is not an Ethereum address: 40 hex digits")));
        await settle();
        expect(text(id("token-refused", sheet))).toBe("that is not an Ethereum address: 40 hex digits");
        expect(methods().includes("wallet_add_token")).toBe(false);
    });

    // THE FAULT THIS CATCHES: what a contract typed before says of itself shown, with "Add", under another address.
    it("what a contract says after another address was typed is shown of nothing", async () => {
        const sheet = await opened();
        await type(id("token-contract", sheet), `0x${USDT_COIN}`);
        await press(id("token-ask", sheet));
        await type(id("token-contract", sheet), `0x${TEST_COIN}`);
        await act(async () => plugin.answer("wallet_token", SAID));
        await settle();
        expect([id("token-said", sheet), id("token-add", sheet), id("token-refused", sheet)]).toEqual([null, null, null]);
        // (And what was on its way did not hold the form: the contract typed now can be asked at once.)
        expect(disabled(id("token-ask", sheet))).toBe(false);
    });

    // THE FAULT THIS CATCHES: the plugin's refusal of an address typed before said of the address on the screen.
    it("a refusal that comes after another address was typed is said of nothing", async () => {
        const sheet = await opened();
        await type(id("token-contract", sheet), "0x12");
        await press(id("token-ask", sheet));
        await type(id("token-contract", sheet), `0x${USDT_COIN}`);
        await act(async () => plugin.answer("wallet_token", new Error("that is not an Ethereum address: 40 hex digits")));
        await settle();
        expect([id("token-refused", sheet), id("token-said", sheet), disabled(id("token-ask", sheet))]).toEqual([null, null, false]);
    });

    // THE FAULT THIS CATCHES: an address typed while a token is being added freeing the form, so that another contract
    // is asked and added before the plugin has answered for the first.
    it("an address typed while a token is being added does not free the form: nothing more is asked until that is answered", async () => {
        const sheet = await opened();
        await type(id("token-contract", sheet), `0x${USDT_COIN}`);
        await press(id("token-ask", sheet));
        await act(async () => plugin.answer("wallet_token", SAID));
        await settle();
        const before = plugin.calls.length;
        await press(id("token-add", sheet));
        await type(id("token-contract", sheet), `0x${TEST_COIN}`);
        expect([id("token-add", sheet), disabled(id("token-ask", sheet))]).toEqual([null, true]);
        await press(id("token-ask", sheet));
        expect(methods(before)).toEqual(["wallet_add_token"]);
        // Refused: the plugin's words, and the form is free again.
        await act(async () => plugin.answer("wallet_add_token", new Error("vault-locked: your vault is locked on this device: open it with your passkey")));
        await settle();
        expect([text(id("token-refused", sheet)), disabled(id("token-ask", sheet))]).toEqual(["vault-locked: your vault is locked on this device: open it with your passkey", false]);
    });
});

describe("Settings", () => {
    const opened = async (servers: string, wallet = "wallet.ready.answer") => {
        plugin.answers = { wallet_open: null };
        await draw("/settings");
        await say("servers", servers);
        await say("wallet", wallet);
    };

    // THE FAULT THIS CATCHES: a node asked to see whether it answers (a read nobody asked for).
    it("asks the vault when it is opened and when the person comes back, and never an Ethereum node", async () => {
        await opened("servers.own.answer");
        expect(plugin.calls).toEqual([{ account: "alicesmith", method: "wallet_open", args: { seed: "", more: 0 } }]);
        await comeBack();
        expect(methods()).toEqual(["wallet_open", "wallet_open"]);
    });

    it("a network the app names no node for says so; her own is typed and handed to the plugin as typed", async () => {
        await opened("servers.none.answer");
        expect([text(id("network")), text(id("nodes")), ids("node").length]).toEqual(["Ethereum chain 1337", "No node is built in for Ethereum chain 1337. Give your own.", 0]);
        expect([(id("own-address") as HTMLInputElement).value, id("own-remove")]).toEqual(["", null]);
        await type(id("own-address"), " https://node.example ");
        const before = plugin.calls.length;
        await press(id("own-save"));
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "servers_own", args: { address: "https://node.example" } }]);
        // Refused: the plugin's words, and what was typed stays.
        await act(async () => plugin.answer("servers_own", new Error("your own node is an https address")));
        await settle();
        expect([text(id("settings-refused")), (id("own-address") as HTMLInputElement).value]).toEqual(["your own node is an https address", " https://node.example "]);
        // Taken: it is listed, as the plugin says it, and nothing is known of it yet.
        await say("servers", "servers.own.answer");
        const node = id("node")!;
        expect(text(node)).toBe("node.exampleyour ownNot asked yet.");
        expect([node.getAttribute("data-allowed"), node.getAttribute("data-answering"), ($("input", node) as HTMLInputElement).checked]).toEqual(["null", "null", true]);
        await press(id("own-save"));
        await act(async () => plugin.answer("servers_own", null));
        await settle();
        expect((id("own-address") as HTMLInputElement).value).toBe("https://node.example");
        await press(id("own-remove"));
        expect(plugin.calls.at(-1)).toEqual({ account: "alicesmith", method: "servers_own", args: { address: "" } });
    });

    // THE FAULT THIS CATCHES: "not allowed" and "not answering" drawn as one state.
    it("each node's state as it was when last asked: not allowed, not answering (and why), answering (and when), not asked", async () => {
        await opened("servers.not-allowed.answer");
        expect([text(id("node-said")), id("node")?.getAttribute("data-allowed"), id("node")?.getAttribute("data-answering")]).toEqual(["Not allowed: you have not allowed this app to reach it.", "false", "null"]);
        expect(text(id("not-allowed"))).toBe("Allowing node.example is Home's to ask you.This network cannot ask yet.");
        await say("servers", "servers.not-answering.answer");
        expect([text(id("node-said")), id("node")?.getAttribute("data-allowed"), id("node")?.getAttribute("data-answering")]).toEqual(["Not answering: it answered HTTP 503.", "true", "false"]);
        expect(id("not-allowed")).toBeNull();
        await say("servers", "servers.answering.answer");
        expect([text(id("node-said")), id("node")?.getAttribute("data-answering")]).toEqual(["Answering. Last answered 15 Jan 2027, 08:01:00.", "true"]);
    });

    it("Ethereum itself: the nodes the app names and her own, which is asked first, and the two choices, each an intent of the plugin's", async () => {
        await opened("servers.mainnet.answer");
        expect(text(id("network"))).toBe("Ethereum Mainnet");
        expect(ids("node").map((node) => [node.getAttribute("data-address"), text($(".chip", node)), ($("input", node) as HTMLInputElement).checked, text(id("node-said", node))])).toEqual([
            ["ethereum-rpc.publicnode.com", "built in", true, "Not answering: it answered HTTP 503."],
            ["ethereum.rpc.thirdweb.com", "built in", false, "Answering. Last answered 15 Jan 2027, 08:01:00."],
            ["public-eth.nownodes.io", "built in", false, "Not asked yet."],
            ["mainnet.example.org/v3/abc", "your own", false, "Not asked yet."],
        ]);
        expect([(id("own-address") as HTMLInputElement).value, (id("next") as HTMLInputElement).checked]).toEqual(["https://mainnet.example.org/v3/abc", true]);
        const before = plugin.calls.length;
        await press($("input", ids("node")[1]));
        await press(id("next"));
        expect(plugin.calls.slice(before)).toEqual([
            { account: "alicesmith", method: "servers_pick", args: { address: "ethereum.rpc.thirdweb.com" } },
            { account: "alicesmith", method: "servers_next", args: { on: false } },
        ]);
    });

    // THE FAULTS THIS CATCHES: a phrase's page reached with no press; the words asked for anywhere but the vault's
    // own page; the page going there itself, out of Home's frame.
    it("the keys: which wallet is shown; the recovery phrase and bringing one in are the vault's own page, by a ticket, in a tab of its own", async () => {
        await opened("servers.own.answer", "wallet.imported.answer");
        expect(ids("wallet-name").map((row) => [row.getAttribute("data-name"), text(row), ($("input", row) as HTMLInputElement).checked])).toEqual([
            ["ethereum", "This vault's wallet", false],
            ["imported/1", "Brought in, 12 addresses", true],
        ]);
        const before = plugin.calls.length;
        await press($("input", ids("wallet-name")[0]));
        await press(id("more-addresses"));
        expect(plugin.calls.slice(before)).toEqual([
            { account: "alicesmith", method: "wallet_open", args: { seed: "ethereum", more: 0 } },
            { account: "alicesmith", method: "wallet_open", args: { seed: "imported/1", more: 1 } },
        ]);
        // The phrase: a ticket from the plugin, then a link she presses. No link before the ticket.
        expect(id("vault-page")).toBeNull();
        await press(id("show-phrase"));
        expect(plugin.calls.at(-1)).toEqual({ account: "alicesmith", method: "wallet_ticket", args: { kind: 1 } });
        expect(id("vault-page")).toBeNull();
        await act(async () => plugin.answer("wallet_ticket", "ticket-1"));
        await settle();
        let link = id("open-vault-page")!;
        expect(text(id("vault-page"))).toBe("Your vault's own page shows it, after your passkey.Open the vault's page");
        expect([link.tagName, link.getAttribute("target"), link.getAttribute("href")]).toEqual([
            "A",
            "_blank",
            "https://vault.psibase.example/?account=alicesmith&export=ticket-1&return=https%3A%2F%2Fhome.psibase.example%2F%40eth%2Fsettings",
        ]);
        await press(id("bring-phrase"));
        expect(plugin.calls.at(-1)).toEqual({ account: "alicesmith", method: "wallet_ticket", args: { kind: 2 } });
        await act(async () => plugin.answer("wallet_ticket", "ticket-2"));
        await settle();
        link = id("open-vault-page")!;
        expect(text(id("vault-page"))).toBe("Your vault's own page takes it in. Nothing is typed here.Open the vault's page");
        expect(link.getAttribute("href")).toBe("https://vault.psibase.example/?account=alicesmith&import=ticket-2&return=https%3A%2F%2Fhome.psibase.example%2F%40eth%2Fsettings");
        // She comes back: the ticket is spent or old, and the vault is asked again (a wallet brought in is then listed).
        await comeBack();
        expect([id("vault-page"), plugin.calls.at(-1)?.method]).toEqual([null, "wallet_open"]);
        // No field of this page takes a phrase.
        expect($$("input").map((input) => input.getAttribute("data-testid") ?? input.getAttribute("type"))).toEqual(["radio", "own-address", "next", "radio", "radio"]);
    });

    it("a locked vault: said, with the way to open it; the keys' presses wait for it", async () => {
        await opened("servers.own.answer", "wallet.locked.answer");
        expect([text(id("vault-said")), text(id("open-vault"))]).toEqual(["Your vault is locked.", "Open it with your passkey"]);
        expect(id("open-vault")?.getAttribute("href")).toContain("return=https%3A%2F%2Fhome.psibase.example%2F%40eth%2Fsettings");
        expect([disabled(id("show-phrase")), disabled(id("bring-phrase")), disabled(id("more-addresses"))]).toEqual([true, true, true]);
    });

    it("nobody signed in, and a network with no bridge: said; About is reached from here", async () => {
        await draw("/settings", null);
        expect(text(id("sign-in"))).toBe("Sign in to choose the Ethereum node your wallet asks, and to see its keys.Sign in");
        expect(plugin.calls).toEqual([]);
        const router = await draw("/settings");
        await say("servers", "servers.no-bridge.answer");
        expect(text(id("no-wallet"))).toBe("The bridge is not set up on this network, and it is the bridge that says which Ethereum network your wallet is on.");
        await press(id("open-about"));
        expect(router.state.location.pathname).toBe("/about");
        expect($$("#own-proof, #wallet, #nodes, #beacons, #keys, #wallet-not").map((part) => part.tagName)).toEqual(["H2", "H2", "H2", "H2", "H2", "H2"]);
        // (The wallet moves coins in to the bridge now: that it does not is no longer on the list.)
        expect($$("li", id("wallet-not")!).length).toBe(5);
        expect(text(id("wallet-not"))).not.toContain("move coins in");
    });

    it("every i of the wallet's screens leads to the part of About that says it", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.read.answer");
        expect($$("a.i").map((mark) => [mark.getAttribute("aria-label"), mark.getAttribute("href")])).toEqual([
            ["About your own Ethereum", "/about#wallet"],
            ["About what is listed", "/about#wallet-not"],
        ]);
        await press(id("tab-settings"));
        await say("servers", "servers.own.answer");
        await say("beacons", "beacons.own.answer");
        expect($$("a.i").map((mark) => [mark.getAttribute("aria-label"), mark.getAttribute("href")])).toEqual([
            ["About the Ethereum node", "/about#nodes"],
            ["About the beacon node", "/about#beacons"],
            ["About the keys", "/about#keys"],
        ]);
        // And of a deposit she brings over herself, where one is listed.
        await press(id("tab-wallet"));
        await say("wallet", "wallet.read.answer");
        await say("moves", "moves.ready.answer");
        expect($$("a.i").map((mark) => [mark.getAttribute("aria-label"), mark.getAttribute("href")])).toEqual([
            ["About your own Ethereum", "/about#wallet"],
            ["About bringing a deposit over", "/about#own-proof"],
            ["About what is listed", "/about#wallet-not"],
        ]);
    });
});

// ====================================================================================================================
// A DEPOSIT THE PERSON BRINGS OVER THEMSELVES. The answers are the plugin's own
// (../client-plugin/tests/own.rs, `what_the_pages_tests_read_of_a_deposit_on_its_way`): the evidence's deposit of 0.01
// ETH for alicesmith, named by its hash and proven against a development node's test beacon chain; and a move in of
// 0.02 ETH sent from the wallet. Her own beacon node there is beacon.example.

const READY_SAID = "Final on Ethereum, and its proof is checked on this device. Bring it over sends 3 proof steps in 1 transaction of this network.";
/** The deposits she follows, as the page lists them: what, and how far it has come. */
const moveRows = () => ids("own-deposit").map((row) => [text(id("own-what", row)), text(id("own-state", row))]);
/** The Wallet, open and read, on a bridge of one coin (ETH: token 7); the reads the screen asks for are answered at once. */
const walletWithBridge = async () => {
    plugin.answers = { wallet_open: null, wallet_read: null, deposit_read: null };
    await draw("/");
    await say("wallet", "wallet.coins.answer");
    await say("public", "public.answer");
};

describe("a deposit she brings over herself", () => {
    // THE FAULTS THIS CATCHES: a state of the page's own making; "Bring it over" offered where no proof is ready;
    // the press sending for another deposit, or twice.
    it("is drawn only where she follows one; each row is the plugin's: how far it has come and its sentence; Bring it over is offered only where the proof is ready, and is one call with that deposit's hash", async () => {
        await walletWithBridge();
        await say("moves", "moves.none.answer");
        expect([id("own-deposits"), id("moves-read"), $$("h2").some((head) => text(head).startsWith("Moving in"))]).toEqual([null, null, false]);
        // Sent from this wallet: said at once, with when to come back. Nothing to bring over yet. It can be taken off
        // the list, as whatever is not being brought over now can (the plugin's rule, and the page makes no other).
        await say("moves", "moves.sent.answer");
        expect(moveRows()).toEqual([["Move in 0.02 eth", "sent"]]);
        expect(text(id("own-said"))).toBe("Sent to Ethereum. Come back in a minute: it is in a block then.");
        expect(text(id("own-deposit"))).toContain("sent from here");
        expect([id("bring-over"), text(id("own-forget"))]).toEqual([null, "Take off the list"]);
        const sent = id("own-deposit")!.getAttribute("data-hash")!;
        await press(id("own-forget"));
        expect(plugin.calls.at(-1)).toEqual({ account: "alicesmith", method: "deposit_forget", args: { hash: sent } });
        await say("moves", "moves.in-block.answer");
        expect(moveRows()).toEqual([["Move in 0.02 eth", "in block 5"]]);
        expect(text(id("own-said"))).toBe("In Ethereum block 5. Ethereum has made final up to block 3. Ethereum makes this final about 15 minutes after it is in a block: come back then.");
        expect(id("bring-over")).toBeNull();
        // Named by its hash, final, and its proof made on the device: the press is offered.
        await say("moves", "moves.ready.answer");
        expect(moveRows()).toEqual([["Move in 0.01 eth", "proof ready"]]);
        expect([text(id("own-said")), text(id("own-account"))]).toEqual([READY_SAID, "· for @alicesmith"]);
        // (The account is drawn by the one component every name is drawn by.)
        expect($(".acct", id("own-account")!)?.textContent).toBe("@alicesmith");
        expect(text(id("own-deposit"))).toContain("named by its hash");
        const hash = id("own-deposit")!.getAttribute("data-hash")!;
        expect(hash).toMatch(/^[0-9a-f]{64}$/);
        const before = plugin.calls.length;
        await press(id("bring-over"));
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "deposit_bring", args: { hash } }]);
        // While the plugin says it is under way, there is nothing to press again.
        await say("moves", "moves.bringing.answer");
        expect([moveRows()[0][1], disabled(id("bring-over")), id("own-forget")]).toEqual(["bringing it over…", true, null]);
        await press(id("bring-over"));
        expect(plugin.calls.length).toBe(before + 1);
        await act(async () => plugin.answer("deposit_bring", ["a1"]));
        await settle();
        await say("moves", "moves.credited.answer");
        expect(moveRows()).toEqual([["Move in 0.01 eth", "credited"]]);
        expect([text(id("own-said")), id("bring-over"), id("moves-refused")]).toEqual(["Credited.", null, null]);
        // Over: taking it off the list is the plugin's to do.
        await press(id("own-forget"));
        expect(plugin.calls.at(-1)).toEqual({ account: "alicesmith", method: "deposit_forget", args: { hash } });
        // What is no deposit: said in the plugin's words, and never offered.
        await say("moves", "moves.nothing.answer");
        expect(moveRows()).toEqual([
            ["A deposit", "nothing to bring over"],
            ["Move in 0.01 eth", "credited"],
        ]);
        expect(text(id("own-said"))).toContain("This transaction is no deposit into the bridge's vault");
        expect(id("bring-over")).toBeNull();
    });

    it("a press the plugin refuses is said in its words", async () => {
        await walletWithBridge();
        await say("moves", "moves.ready.answer");
        await press(id("bring-over"));
        await act(async () => plugin.answer("deposit_bring", new Error("the relay has moved on since this proof was made: nothing was sent. Read again.")));
        await settle();
        expect(text(id("moves-refused"))).toBe("the relay has moved on since this proof was made: nothing was sent. Read again.");
    });

    // THE FAULTS THIS CATCHES: a read because an answer came; a read on a timer; no word to the plugin when she
    // comes back, or more than one; THE PAGE DECIDING BY ITSELF WHETHER THERE IS ANYTHING TO READ (that is the
    // plugin's to know: where nothing is on its way its read asks nobody, which the plugin's own tests hold).
    it("the plugin is told when she opens the screen, comes back or presses Read again, each time once, whatever the list says: never because an answer came, and by no timer", async () => {
        // (Every timer the page or its library sets while this runs is seen: none may be one that reads later.)
        const intervals = vi.spyOn(globalThis, "setInterval");
        const timeouts = vi.spyOn(globalThis, "setTimeout");
        const reads = () => plugin.calls.filter((call) => call.method === "deposit_read");
        await walletWithBridge();
        // She opened it: once, before any list was said.
        expect(methods().sort()).toEqual(["deposit_read", "wallet_open", "wallet_read"]);
        expect(reads()).toEqual([{ account: "alicesmith", method: "deposit_read", args: {} }]);
        // Nothing is on the list: her coming back is told all the same, once.
        await say("moves", "moves.none.answer");
        expect(methods(3)).toEqual([]);
        await comeBack();
        expect(methods(3).sort()).toEqual(["deposit_read", "wallet_open", "wallet_read"]);
        // One is on its way now, by the plugin's answer: the answer itself asks for nothing.
        await say("moves", "moves.sent.answer");
        expect(methods(6)).toEqual([]);
        await comeBack();
        expect(methods(6).sort()).toEqual(["deposit_read", "wallet_open", "wallet_read"]);
        // "Read again", of the deposits: that read alone.
        await press(id("moves-read"));
        expect(methods(9)).toEqual(["deposit_read"]);
        // Answers come, one after another: nothing is asked.
        await say("moves", "moves.in-block.answer");
        await say("moves", "moves.ready.answer");
        await say("beacons", "beacons.answering.answer");
        expect(methods(10)).toEqual([]);
        // All she follows is over: her coming back is told all the same.
        await say("moves", "moves.credited.answer");
        await comeBack();
        expect(methods(10).sort()).toEqual(["deposit_read", "wallet_open", "wallet_read"]);
        expect(reads().length).toBe(5);
        expect(intervals).not.toHaveBeenCalled();
        expect(timeouts.mock.calls.map(([, ms]) => Number(ms ?? 0)).filter((ms) => ms >= 1000)).toEqual([]);
        intervals.mockRestore();
        timeouts.mockRestore();
    });

    it("on the Bridge screen too: the plugin is told once when it is opened, and the deposits are listed above what is under way", async () => {
        plugin.answers = { deposit_read: null };
        await draw("/bridge");
        expect(plugin.calls).toEqual([{ account: "alicesmith", method: "deposit_read", args: {} }]);
        await say("public", "public.answer");
        await say("mine", "mine.empty.answer");
        await say("moves", "moves.in-block.answer");
        expect(plugin.calls.length).toBe(1);
        await say("moves", "moves.ready.answer");
        expect(plugin.calls.length).toBe(1);
        expect(moveRows()).toEqual([["Move in 0.01 eth", "proof ready"]]);
        const heads = $$("h2").map((head) => text($("span", head)));
        expect(heads.indexOf("Moving in")).toBeGreaterThanOrEqual(0);
        expect(heads.indexOf("Moving in")).toBeLessThan(heads.indexOf("Under way"));
        await comeBack();
        expect(methods(1)).toEqual(["deposit_read"]);
        const hash = id("own-deposit")!.getAttribute("data-hash")!;
        await press(id("bring-over"));
        expect(plugin.calls.at(-1)).toEqual({ account: "alicesmith", method: "deposit_bring", args: { hash } });
        // Another screen: nobody of this one is told any more.
        expect(fronts.size).toBe(1);
        await press(id("tab-relay"));
        expect(fronts.size).toBe(0);
        const before = plugin.calls.length;
        await comeBack();
        expect(plugin.calls.length).toBe(before);
    });

    // THE FAULT THIS CATCHES: a beacon node she never allowed drawn as one that fails, with no word of how it is
    // allowed; or one that does not answer said to be hers to allow.
    it("a beacon node she never allowed is said so in the plugin's words, and is Home's to ask about; one that does not answer is not", async () => {
        await walletWithBridge();
        await say("moves", "moves.beacon-not-allowed.answer");
        await say("beacons", "beacons.not-allowed.answer");
        expect(moveRows()).toEqual([["Move in 0.01 eth", "in block 2"]]);
        expect(text(id("own-said"))).toContain("beacon.example is not allowed: you have not allowed this app to reach it.");
        expect(text(id("moves-not-allowed"))).toBe("Allowing beacon.example is Home's to ask you.This network cannot ask yet.");
        // (In whatever case the plugin writes it.)
        expect(text($("main")).toLowerCase()).not.toContain("not answering");
        await say("beacons", "beacons.not-answering.answer");
        expect(id("moves-not-allowed")).toBeNull();
    });

    // THE FAULTS THIS CATCHES: a second read asked for while one is under way; what a read as a whole has to say
    // (no node answered) left unsaid, or said in words of the page's own.
    it("while Ethereum is being read, Read again is not to be pressed; what the read as a whole has to say is said in the plugin's words", async () => {
        await walletWithBridge();
        await say("moves", "moves.ready.answer");
        expect([disabled(id("moves-read")), text(id("moves-reading")), id("moves-said")]).toEqual([false, "", null]);
        await say("moves", "moves.reading.answer");
        expect([disabled(id("moves-read")), text(id("moves-reading"))]).toEqual([true, "reading…"]);
        const before = plugin.calls.length;
        await press(id("moves-read"));
        expect(plugin.calls.length).toBe(before);
        await say("moves", "moves.no-node.answer");
        expect([disabled(id("moves-read")), text(id("moves-reading"))]).toEqual([false, ""]);
        expect(text(id("moves-said"))).toMatch(/^node\.example is not answering: \S/);
        // (What was read before is still shown.)
        expect(moveRows()).toEqual([["Move in 0.01 eth", "proof ready"]]);
    });

    it("where Home can be asked about it, a yes reads the deposits again", async () => {
        const asked: string[][] = [];
        askHosts = (domains) => {
            asked.push([...domains]);
            return Promise.resolve(domains.map((domain) => ({ domain, allowed: true })));
        };
        await walletWithBridge();
        await say("moves", "moves.beacon-not-allowed.answer");
        await say("beacons", "beacons.not-allowed.answer");
        const before = plugin.calls.length;
        await press(id("ask-home", id("moves-not-allowed")!));
        expect(asked).toEqual([["beacon.example"]]);
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "deposit_read", args: {} }]);
    });
});

describe("Move in, from the Wallet", () => {
    const FROM = "f39fd6e51aad88f6f4ce6ab8827279cfffb92266";
    const word = (units: bigint) => units.toString(16).padStart(64, "0");
    /** 2.5 of the coin of six places, with an unspent allowance of another amount there: three transactions, at 2.1 gwei a gas at most. */
    const REVIEW: MoveInReview = {
        from: FROM,
        token: 9,
        units: 2500000,
        amount: word(2500000n),
        txs: [
            { text: "Set what the vault may take of eth.usdt from you to nothing", to: "c0".repeat(20), nonce: 4, gas: 55000, fee_most: word(55000n * 2100000000n) },
            { text: "Allow the vault to take 2.500000 eth.usdt from you", to: "c0".repeat(20), nonce: 5, gas: 100000, fee_most: word(100000n * 2100000000n) },
            { text: "Deposit 2.500000 eth.usdt into the vault, to be credited to alicesmith", to: "00".repeat(19) + "aa", nonce: 6, gas: 300000, fee_most: word(300000n * 2100000000n).toUpperCase() },
        ],
        fee_most: word(455000n * 2100000000n),
        max_fee: 2100000000,
        bridge_fee: 2500,
        publisher_part: 1250,
        credited: 2497500,
        next_fee_at: 0,
        next_credited: 2497500,
        server: "node.example",
    };
    const opened = async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.coins.answer");
        await say("public", "public.coins.answer");
        await press(id("open-move-in"));
        return id("move-in-wallet")!;
    };

    // THE FAULTS THIS CATCHES: a transaction sent that the review did not list; the amount at another coin's scale;
    // a move in with one press; a read made because it was sent.
    it("is offered where the vault is ready and the bridge takes deposits; Review lists every Ethereum transaction in order, with its fee, and the bridge's fee; Move in sends exactly what was reviewed, and reads nothing", async () => {
        quiet();
        await draw("/");
        await say("wallet", "wallet.coins.answer");
        // (Until the bridge has said its coins, and while it is stopped, there is nothing to move in.)
        expect(disabled(id("open-move-in"))).toBe(true);
        await say("public", "public.stopped.answer");
        expect(disabled(id("open-move-in"))).toBe(true);
        await say("public", "public.coins.answer");
        expect(disabled(id("open-move-in"))).toBe(false);
        await press(id("open-move-in"));
        const sheet = id("move-in-wallet")!;
        expect($$("option", id("movein-coin", sheet)!).map((option) => [text(option), option.getAttribute("value")])).toEqual([
            ["eth", "7"],
            ["eth.usdt", "9"],
        ]);
        await choose(id("movein-coin", sheet), "9");
        await type(id("movein-amount", sheet), "2.5");
        expect([id("movein-review", sheet), id("movein-go", sheet)]).toEqual([null, null]);
        const before = plugin.calls.length;
        await press(id("movein-review-press", sheet));
        const args = { from: FROM, token: 9, units: 2500000 };
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "movein_quote", args }]);
        // (Until the plugin has answered there is nothing to send.)
        expect([id("movein-go", sheet), disabled(id("movein-review-press", sheet))]).toEqual([null, true]);
        await act(async () => plugin.answer("movein_quote", REVIEW));
        await settle();
        expect(ids("movein-tx", sheet).map((tx) => [text(id("movein-tx-text", tx)), text(id("movein-tx-fee", tx))])).toEqual([
            ["Set what the vault may take of eth.usdt from you to nothing", "fee at most 0.0001155 ETH"],
            ["Allow the vault to take 2.500000 eth.usdt from you", "fee at most 0.00021 ETH"],
            ["Deposit 2.500000 eth.usdt into the vault, to be credited to alicesmith", "fee at most 0.00063 ETH"],
        ]);
        expect([text(id("movein-fee-most", sheet)), text(id("movein-bridge-fee", sheet)), text(id("movein-publisher", sheet)), text(id("movein-credited", sheet)), text(id("movein-server", sheet))]).toEqual([
            "0.0009555 ETH",
            "0.0025 eth.usdt",
            "0.00125 eth.usdt",
            "2.4975 eth.usdt",
            "node.example",
        ]);
        // (No other fee is announced: one figure for what she gets.)
        expect([id("movein-next-from", sheet), id("movein-next-credited", sheet)]).toEqual([null, null]);
        expect(id("movein-review-press", sheet)).toBeNull();
        await press(id("movein-go", sheet));
        expect(plugin.calls.slice(before + 1)).toEqual([{ account: "alicesmith", method: "movein_send", args }]);
        await act(async () => plugin.answer("movein_send", "ab".repeat(32)));
        await settle();
        // Sent: the sheet is gone, the row is the plugin's to say, and nothing was read because of it.
        expect(id("move-in-wallet")).toBeNull();
        expect(plugin.calls.length).toBe(before + 2);
    });

    // THE FAULT THIS CATCHES: a review that promises today's figure for a deposit that will be charged the announced fee.
    it("another fee is announced: the review says what she gets at the fee as it is, and what she gets if it is brought over once the announced fee applies", async () => {
        const sheet = await opened();
        await choose(id("movein-coin", sheet), "9");
        await type(id("movein-amount", sheet), "2.5");
        await press(id("movein-review-press", sheet));
        await act(async () => plugin.answer("movein_quote", { ...REVIEW, next_fee_at: "1700090000", next_credited: 2475000 }));
        await settle();
        expect([text(id("movein-credited", sheet)), text(id("movein-next-from", sheet)), text(id("movein-next-credited", sheet))]).toEqual([
            "2.4975 eth.usdt",
            `If it is brought over from ${timeText(1700090000n)} on, you get`,
            "2.475 eth.usdt",
        ]);
    });

    it("what is typed after a review drops it; a refusal is the plugin's words and keeps what was typed; what is not an amount of the coin is not sent on; a send that is refused is reviewed again", async () => {
        const sheet = await opened();
        await type(id("movein-amount", sheet), "1");
        await press(id("movein-review-press", sheet));
        await act(async () => plugin.answer("movein_quote", { ...REVIEW, token: 7, units: 100000000, txs: REVIEW.txs.slice(2) }));
        await settle();
        expect([ids("movein-tx", sheet).length, !!id("movein-go", sheet)]).toEqual([1, true]);
        await type(id("movein-amount", sheet), "2");
        expect([id("movein-review", sheet), id("movein-go", sheet)]).toEqual([null, null]);
        await press(id("movein-review-press", sheet));
        await act(async () => plugin.answer("movein_quote", new Error("this address holds the amount, and not Ethereum's fee on top of it")));
        await settle();
        expect([text(id("movein-refused", sheet)), (id("movein-amount", sheet) as HTMLInputElement).value, id("movein-go", sheet)]).toEqual(["this address holds the amount, and not Ethereum's fee on top of it", "2", null]);
        // (Nine places are one more than ETH has here: the plugin is not asked.)
        await type(id("movein-amount", sheet), "0.123456789");
        const before = plugin.calls.length;
        await press(id("movein-review-press", sheet));
        expect([text(id("movein-refused", sheet)), plugin.calls.length]).toEqual(["this coin has at most 8 decimal places", before]);
        // A send the plugin refuses: its words, and the review is gone (what was reviewed is sent once, or not at all).
        await type(id("movein-amount", sheet), "1");
        await press(id("movein-review-press", sheet));
        await act(async () => plugin.answer("movein_quote", { ...REVIEW, token: 7, units: 100000000, txs: REVIEW.txs.slice(2) }));
        await settle();
        await press(id("movein-go", sheet));
        await act(async () => plugin.answer("movein_send", new Error("this client has no vault: nothing was signed")));
        await settle();
        expect([text(id("movein-refused", sheet)), id("movein-go", sheet), !!id("movein-review-press", sheet)]).toEqual(["this client has no vault: nothing was signed", null, true]);
        expect(methods(before)).toEqual(["movein_quote", "movein_send"]);
    });

    // THE FAULT THIS CATCHES: the review of one amount shown, with "Move in" under it, beside another amount typed
    // since (the answer came late): a press would send what the field does not say.
    it("a review that answers after the amount was typed again is not shown: neither it, nor its refusal", async () => {
        const sheet = await opened();
        await type(id("movein-amount", sheet), "1");
        await press(id("movein-review-press", sheet));
        expect(disabled(id("movein-review-press", sheet))).toBe(true);
        // She types another amount while the node is asked: that review is for nothing on the screen any more.
        await type(id("movein-amount", sheet), "2");
        expect(disabled(id("movein-review-press", sheet))).toBe(false);
        await act(async () => plugin.answer("movein_quote", { ...REVIEW, token: 7, units: 100000000, txs: REVIEW.txs.slice(2) }));
        await settle();
        expect([id("movein-review", sheet), id("movein-go", sheet), id("movein-refused", sheet)]).toEqual([null, null, null]);
        // The same of a refusal that comes late.
        await press(id("movein-review-press", sheet));
        await type(id("movein-amount", sheet), "3");
        await act(async () => plugin.answer("movein_quote", new Error("this address holds the amount, and not Ethereum's fee on top of it")));
        await settle();
        expect([id("movein-refused", sheet), disabled(id("movein-review-press", sheet))]).toEqual([null, false]);
        // The review of what is typed now is shown, and is what a press sends.
        await press(id("movein-review-press", sheet));
        await act(async () => plugin.answer("movein_quote", { ...REVIEW, token: 7, units: 300000000, txs: REVIEW.txs.slice(2) }));
        await settle();
        expect(!!id("movein-go", sheet)).toBe(true);
        await press(id("movein-go", sheet));
        expect(plugin.calls.at(-1)).toEqual({ account: "alicesmith", method: "movein_send", args: { from: FROM, token: 7, units: 300000000 } });
    });
});

describe("a deposit named by its hash", () => {
    // THE FAULT THIS CATCHES: the page judging what a hash is; a deposit said to be followed that the plugin refused.
    it("the Bridge screen's Move in hands the hash to the plugin as typed, says a refusal in its words, and says where the deposit is then listed", async () => {
        await draw();
        await say("public", "public.answer");
        await say("mine", "mine.empty.answer");
        await press(button("Move in"));
        const sheet = id("move-in")!;
        expect(disabled(id("in-follow", sheet))).toBe(true);
        await type(id("in-hash", sheet), " 0xAB12 ");
        await press(id("in-follow", sheet));
        expect(asks()).toEqual([{ account: "alicesmith", method: "deposit_add", args: { hash: " 0xAB12 " } }]);
        await act(async () => plugin.answer("deposit_add", new Error("a transaction's hash is 64 hex digits")));
        await settle();
        expect([text(id("in-hash-refused", sheet)), (id("in-hash", sheet) as HTMLInputElement).value, id("in-hash-followed", sheet)]).toEqual(["a transaction's hash is 64 hex digits", " 0xAB12 ", null]);
        await type(id("in-hash", sheet), `0x${"ab".repeat(32)}`);
        expect(id("in-hash-refused", sheet)).toBeNull();
        await press(id("in-follow", sheet));
        await act(async () => plugin.answer("deposit_add", null));
        await settle();
        expect([text(id("in-hash-followed", sheet)), (id("in-hash", sheet) as HTMLInputElement).value]).toEqual(["It is among your deposits, below.", ""]);
        expect(asks().map((call) => call.method)).toEqual(["deposit_add", "deposit_add"]);
    });
});

describe("the beacon nodes, in Settings", () => {
    const opened = async (beacons: string) => {
        plugin.answers = { wallet_open: null };
        await draw("/settings");
        await say("servers", "servers.own.answer");
        await say("wallet", "wallet.ready.answer");
        await say("beacons", beacons);
    };
    const state = () => [text(id("beacon-said")), id("beacon")?.getAttribute("data-allowed"), id("beacon")?.getAttribute("data-answering")];

    // THE FAULT THIS CATCHES: a beacon node asked to see whether it answers; her beacon node put among the Ethereum nodes.
    it("a network the app names none for says so; her own is typed and handed to the plugin as typed; naming it reads nothing", async () => {
        await opened("beacons.none.answer");
        expect([text(id("no-beacons")), ids("beacon").length]).toEqual(["No beacon node is built in for Ethereum chain 1337. Give your own.", 0]);
        expect([(id("beacon-own-address") as HTMLInputElement).value, id("beacon-own-remove")]).toEqual(["", null]);
        await type(id("beacon-own-address"), " https://beacon.example ");
        const before = plugin.calls.length;
        await press(id("beacon-own-save"));
        expect(plugin.calls.slice(before)).toEqual([{ account: "alicesmith", method: "beacons_own", args: { address: "https://beacon.example" } }]);
        // Refused: the plugin's words, and what was typed stays.
        await act(async () => plugin.answer("beacons_own", new Error("your own node is an https address")));
        await settle();
        expect([text(id("beacons-refused")), (id("beacon-own-address") as HTMLInputElement).value]).toEqual(["your own node is an https address", " https://beacon.example "]);
        // Taken: it is listed, as the plugin says it, and nothing is known of it yet.
        await say("beacons", "beacons.own.answer");
        const node = id("beacon")!;
        expect(text(node)).toBe("beacon.exampleyour ownNot asked yet.");
        expect([node.getAttribute("data-allowed"), node.getAttribute("data-answering"), ($("input", node) as HTMLInputElement).checked]).toEqual(["null", "null", true]);
        await press(id("beacon-own-save"));
        await act(async () => plugin.answer("beacons_own", null));
        await settle();
        expect((id("beacon-own-address") as HTMLInputElement).value).toBe("https://beacon.example");
        await press(id("beacon-own-remove"));
        expect(plugin.calls.at(-1)).toEqual({ account: "alicesmith", method: "beacons_own", args: { address: "" } });
        // The Ethereum nodes are another list; and nothing here asked for a read.
        expect(ids("node").map((one) => one.getAttribute("data-address"))).toEqual(["node.example"]);
        expect(methods().filter((method) => method.endsWith("_read"))).toEqual([]);
    });

    // THE FAULT THIS CATCHES: "not allowed" and "not answering" drawn as one state.
    it("each beacon node's state as it was when last asked: not allowed (Home's to ask about), not answering (and why), answering (and when)", async () => {
        await opened("beacons.not-allowed.answer");
        expect(state()).toEqual(["Not allowed: you have not allowed this app to reach it.", "false", "null"]);
        expect(text(id("beacons-not-allowed"))).toBe("Allowing beacon.example is Home's to ask you.This network cannot ask yet.");
        await say("beacons", "beacons.not-answering.answer");
        // (It gave no answer at all: the plugin claims nothing of whether it is allowed, and no longer says it is not.)
        expect(state().slice(1)).toEqual(["null", "false"]);
        expect(text(id("beacon-said"))).toMatch(/^Not answering: /);
        expect(text(id("beacon-said"))).not.toContain("allowed");
        expect(id("beacons-not-allowed")).toBeNull();
        await say("beacons", "beacons.answering.answer");
        expect(state().slice(1)).toEqual(["true", "true"]);
        expect(text(id("beacon-said"))).toMatch(/^Answering\. Last answered /);
    });

    it("Ethereum itself: the beacon nodes the app names, the first asked first, and the two choices, each an intent of the plugin's", async () => {
        await opened("beacons.mainnet.answer");
        expect(ids("beacon").map((node) => [node.getAttribute("data-address"), text($(".chip", node)), ($("input", node) as HTMLInputElement).checked, text(id("beacon-said", node))])).toEqual([
            ["ethereum-beacon-api.publicnode.com", "built in", true, "Not asked yet."],
            ["lodestar-mainnet.chainsafe.io", "built in", false, "Not asked yet."],
        ]);
        expect((id("beacon-next") as HTMLInputElement).checked).toBe(true);
        const before = plugin.calls.length;
        await press($("input", ids("beacon")[1]));
        await press(id("beacon-next"));
        expect(plugin.calls.slice(before)).toEqual([
            { account: "alicesmith", method: "beacons_pick", args: { address: "lodestar-mainnet.chainsafe.io" } },
            { account: "alicesmith", method: "beacons_next", args: { on: false } },
        ]);
    });
});
