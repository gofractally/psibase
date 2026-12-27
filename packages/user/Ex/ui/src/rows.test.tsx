// @vitest-environment happy-dom
// THE PERSON'S ROWS THAT COULD NOT BE READ (issue 3015): "could not be read" is never drawn as "nothing there".
// The mock's state (`show=norows`, `Dummy.rows`) answers as the plugin answers where the wallet could not say a
// signed-in person's rows: the balances and the margin accounts failed with the wallet's words, every reading that
// rests on them failed likewise, and no answer live. Each view is held apart here from the signed-out page and from an
// account that is truly empty, and the rows come back with the page open (no reload).
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Balance, Position, Unread } from "./hooks";
import { type Dummy, NO_ROWS_WORDS } from "./hooks-dummy";
import { unreadEntry } from "./lib/failure";
import { first } from "./lib/history";
import { readRows, unreadOf } from "./lib/rows";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
type Happy = { happyDOM: { setURL(url: string): void } };

let root: Root | null = null;
/** `before`: with the dummy hooks made and nothing drawn yet. */
async function page(query: string, before?: (mock: Dummy) => void) {
    (window as unknown as Happy).happyDOM.setURL("https://ex.test/?tick=off&" + query);
    vi.resetModules();
    const { App } = await import("./app");
    before?.(mock());
    document.body.innerHTML = '<div id="root"></div>';
    root = createRoot(document.getElementById("root")!);
    await act(async () => root!.render(<App />));
    await settle();
    return document;
}
afterEach(async () => {
    await act(async () => root?.unmount());
    (globalThis as { exMock?: { stop(): void } }).exMock?.stop();
    root = null;
});
const mock = () => (globalThis as unknown as { exMock: Dummy }).exMock;
const settle = () => act(async () => new Promise((r) => setTimeout(r, 30)));
const until = async (what: string, done: () => boolean) => {
    for (let i = 0; i < 300 && !done(); i++) await act(async () => new Promise((r) => setTimeout(r, 10)));
    if (!done()) throw new Error("never came: " + what);
};
const press = (selector: string) => act(async () => (document.querySelector(selector) as HTMLElement).click());
const type = async (selector: string, text: string) => {
    const input = document.querySelector(selector) as HTMLInputElement, set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!; // prettier-ignore
    await act(async () => {
        set.call(input, text);
        input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
};
const text = (selector: string) => document.querySelector(selector)?.textContent ?? null;
const off = (selector: string) => (document.querySelector(selector) as HTMLButtonElement | null)?.disabled ?? null;
const there = (selector: string) => !!document.querySelector(selector);
/** The balance in the margin form's head: its two lines, a token each, as they read. */
const held = () => [...document.querySelectorAll("#mcoll .of")].map((line) => line.textContent);
/** The wallet says the person's rows from now on, or cannot (`why`), with the page open. */
const rows = async (why: string | null, own = true) => {
    await act(async () => mock().rows(why, own));
    await settle();
};
/** What the page says outside its Details panel, as a person reads it. */
const read = () => {
    const copy = document.body.cloneNode(true) as HTMLElement;
    copy.querySelector("#details")?.remove();
    return copy.textContent ?? "";
};
/** The form's button: its words, whether it is off; under it: what stands there, and what its "Details" opens. */
const button = async () => {
    const said = [text("#go"), off("#go"), text("#msg")];
    const details = document.querySelector("#msg .det") as HTMLButtonElement | null;
    if (details) await act(async () => details.click());
    return [...said, text("#msg .raw")];
};
/** A sheet's line and its button; and what the line's "Details" opens. */
const sheet = async () => {
    const said = [text("#dlg #dmsg"), off("#dlg #ok")];
    const details = document.querySelector("#dlg #dmsg .det") as HTMLButtonElement | null;
    if (details) await act(async () => details.click());
    const raw = text("#dlg #dmsg .raw");
    if (details) await act(async () => details.click());
    return [...said, raw];
};
const WORDS = "Balances not available";
const percents = () => [...document.querySelectorAll("#form .pct button")].map((b) => (b as HTMLButtonElement).disabled);

describe("the mock's state: the wallet could not say the person's rows", () => {
    it("the balances and the margin accounts are answered as not read, with the wallet's words, and never as an empty list; every reading that rests on them fails likewise; no answer is live; an order's repayment figures are none, not noughts; signed out there are no rows to fail", async () => {
        const { makeDummy } = await import("./hooks-dummy");
        const d = makeDummy({ frozen: true, margin: "waiting" });
        const said: { b?: Balance[] | Unread; p?: Position[] | Unread; live: boolean[] } = { live: [] };
        const stops = [d.balances(null)((v, stamp) => void ((said.b = v), said.live.push(stamp!.live))), d.positions(1)((v) => void (said.p = v))];
        expect([unreadOf(said.b), unreadOf(said.p), readRows(said.b).length > 0, readRows(said.p).length, said.live.at(-1)]).toEqual([null, null, true, 1, true]);
        const repays = async () => (await first(d.orders(1))).filter((o) => o.mode === "MARGIN").map((o) => [o.cancel_repays === null, o.claim_repays === null]);
        expect((await repays()).some(([cancel]) => !cancel)).toBe(true);
        d.rows("the wallet's words");
        // (the SAME open queries say it: nothing was asked anew)
        expect([said.b, said.p, said.live.at(-1), (await first(d.stamp)).live]).toEqual([{ unread: "the wallet's words" }, { unread: "the wallet's words" }, false, false]);
        const order = { market: 1, mode: "MARGIN" as const, side: "BUY" as const, amount: 1_000_000n, limit: { quote: 64_000n, base: 10_000n }, kind: "STANDARD" as const, expires: null, auto: false };
        const [q, e, move, list] = [await first(d.quote(order, 0n)), await first(d.pool_entry(1, 1_000n, 0n)), await first(d.margin_move(1, 2, 1n, "MARGIN", "SPOT")), await first(d.wallet_tokens)];
        expect([q.refused, q.unread, e.refused, e.unread, e.shares, move]).toEqual(["not read", "the wallet's words", "not read", "the wallet's words", 0n, null]);
        // (its own list of the person's tokens the wallet still says, unless that is lost with them)
        expect(list === null).toBe(false);
        d.rows("the wallet's words", false);
        expect(await first(d.wallet_tokens)).toBeNull();
        expect((await repays()).every(([cancel, claim]) => cancel && claim)).toBe(true);
        // THE ROWS COME BACK to the queries that are open: by themselves (the wallet recovers), and at Refresh
        d.rows(null);
        expect([unreadOf(said.b), unreadOf(said.p), readRows(said.p).length, said.live.at(-1)]).toEqual([null, null, 1, true]);
        d.rows("again");
        expect(unreadOf(said.b)).toBe("again");
        d.refresh();
        expect([unreadOf(said.b), unreadOf(said.p), said.live.at(-1)]).toEqual([null, null, true]);
        stops.forEach((stop) => stop());
        d.stop();
        // NOBODY SIGNED IN: no rows are asked of the wallet, and none is the answer
        const out = makeDummy({ frozen: true, show: "signedout" });
        out.rows("the wallet's words");
        expect([await first(out.balances(null)), await first(out.positions(null)), (await first(out.stamp)).live]).toEqual([[], [], true]);
        out.stop();
    });
    it("the address begins it (`show=norows`), and with `wallet=unread` the wallet's own list is lost with the rows", async () => {
        await page("show=norows");
        expect([unreadOf(await first(mock().balances(null))), (await first(mock().wallet_tokens)) === null]).toEqual([NO_ROWS_WORDS, false]);
        await page("show=norows&wallet=unread");
        expect([unreadOf(await first(mock().balances(null))), (await first(mock().wallet_tokens)) === null]).toEqual([NO_ROWS_WORDS, true]);
    });
});

describe("the order forms: an account that could not be read is not an empty one", () => {
    it("the margin form of a person with a loan: no figure of the account and no nought, the button off and reading that the balances are not available, nothing offered that an empty account is offered, the wallet's words behind Details alone; apart from signed out and from an account truly empty; right again when the rows come, with no reload", async () => {
        await page("show=norows&margin=long");
        // (no loan line and no collateral figure: a dash before each token; no most is written, and nothing fills an amount)
        expect([text("#l-mcoll"), held(), there("#mowed"), there("#mmax"), percents()]).toEqual(["Margin balance", ["— BTC", "— USD"], false, false, [true, true, true, true]]);
        expect(read().includes(NO_ROWS_WORDS)).toBe(false);
        expect(await button()).toEqual([WORDS, true, "Details", NO_ROWS_WORDS]);
        // (an amount typed changes nothing of it: one reason, the same)
        await type("#amount", "0.01");
        expect([text("#go"), off("#go"), read().split(WORDS).length - 1, read().includes("Not available now")]).toEqual([WORDS, true, 1, false]);
        await type("#amount", "");
        // THE ROWS COME: the page is the account's, with nothing pressed
        await rows(null);
        await until("the account", () => !held().join().includes("—"));
        expect([text("#l-mcoll"), held(), text("#mowed [data-owed]"), text("#go"), off("#go"), text("#msg"), percents().includes(true)]).toEqual(["Collateral", ["0.1 BTC", "0 USD"], "4,000 USD", "Enter an amount", true, "", false]);
        // ... AND GO AGAIN, the page open
        await rows("it failed again");
        expect(await button()).toEqual([WORDS, true, "Details", "it failed again"]);
        // (words that are empty: no Details to open)
        await rows("");
        expect(await button()).toEqual([WORDS, true, "", null]);
        // AN ACCOUNT TRULY EMPTY is offered funds; SIGNED OUT, the sign-in
        await page("margin=empty");
        expect([text("#go"), off("#go"), text("#msg")]).toEqual(["Add funds", false, ""]);
        await page("show=signedout&margin=long");
        expect([text("#go"), off("#go"), held(), text("#msg")]).toEqual(["Sign in", false, ["— BTC", "— USD"], ""]);
    });
    it("the margin form before the market's account is first said: a dash before each token of the balance and no loan, never the nought of an account with nothing in it; the account's figures once it is said, with nothing pressed", async () => {
        let say = () => {};
        await page("margin=long", (m) => {
            const positions = m.positions.bind(m);
            // (the market's own account is answered when the test says so; the list of every market at once, as it is)
            vi.spyOn(m, "positions").mockImplementation((market) => {
                if (market === null) return positions(market);
                return (tell) => {
                    let stop = () => {}, over = false; // prettier-ignore
                    say = () => void (over || (stop = positions(market)(tell)));
                    return () => void ((over = true), stop());
                };
            });
        });
        expect([text("#l-mcoll"), held(), there("#mowed")]).toEqual(["Margin balance", ["— BTC", "— USD"], false]);
        await act(async () => say());
        await until("the account", () => !held().join().includes("—"));
        expect([text("#l-mcoll"), held(), text("#mowed [data-owed]")]).toEqual(["Collateral", ["0.1 BTC", "0 USD"], "4,000 USD"]);
    });
    it("the margin accounts are one thing to the page: the market's own account alone not read, or the list of every market alone, and the form and the Positions pane both say so", async () => {
        const failing = (which: (market: number | null) => boolean) => (m: Dummy) => {
            const positions = m.positions.bind(m);
            vi.spyOn(m, "positions").mockImplementation((market) => (which(market) ? (tell) => (tell({ unread: "one of the two" }, { block: 1, live: false }), () => undefined) : positions(market)));
        };
        for (const which of [(market: number | null) => market !== null, (market: number | null) => market === null]) {
            await page("margin=long&atab=positions", failing(which));
            await until("the form", () => text("#go") === WORDS);
            expect([text("#go"), off("#go"), there("#unread-positions"), there("#nopos"), there("#n-pos")]).toEqual([WORDS, true, true, false, false]);
        }
    });
    it("the spot form: Available is no nought, the button is off and says so, no Deposit is offered and Max fills nothing; apart from signed out and from nothing held; Refresh brings the balances", async () => {
        await page("");
        const [available, most] = [text("#avail"), (await press('#form .pct [data-pct="100"]'), (document.querySelector("#amount") as HTMLInputElement).value)];
        expect([/^[\d,.]+ USD$/.test(available ?? ""), Number(most.replace(/,/g, "")) > 0]).toEqual([true, true]);
        await page("show=norows");
        expect([text("#avail"), percents()]).toEqual(["—", [true, true, true, true]]);
        expect(read().includes(NO_ROWS_WORDS)).toBe(false);
        expect(await button()).toEqual([WORDS, true, "Details", NO_ROWS_WORDS]);
        await type("#amount", "0.01");
        expect([text("#go"), off("#go"), read().split(WORDS).length - 1, read().includes("Not available now")]).toEqual([WORDS, true, 1, false]);
        await type("#amount", "");
        // (the top bar says the page is not live, and its Refresh asks again: here the wallet then answers)
        expect([text("#live .badge"), there("#refresh")]).toEqual(["Not live", true]);
        await press("#refresh");
        await until("the balance", () => text("#avail") !== "—");
        expect([text("#avail"), text("#go"), off("#go"), text("#msg"), percents(), text("#live .badge")]).toEqual([available, "Enter an amount", true, "", [false, false, false, false], "Live"]);
        await press('#form .pct [data-pct="100"]');
        expect((document.querySelector("#amount") as HTMLInputElement).value).toBe(most);
        // NOTHING HELD is offered a deposit; SIGNED OUT, the sign-in
        await page("show=empty");
        expect([text("#go"), off("#go"), text("#avail") === "—", text("#msg")]).toEqual(["Deposit", false, false, ""]);
        await page("show=signedout");
        expect([text("#go"), off("#go"), text("#avail")]).toEqual(["Sign in", false, "—"]);
    });
});

describe("the panes: a list that could not be read is marked, never \"none\"", () => {
    it("Balances: the mark and its Refresh where the table would stand, no Deposit as to an empty account; Refresh brings the rows; apart from an account with nothing and from signed out", async () => {
        await page("show=norows&atab=balances");
        expect([text("#unread-balances .badge"), there("#unread-balances #reread"), there("#firstdeposit"), document.querySelectorAll("#acct tr[data-token]").length]).toEqual(["Not available", true, false, 0]);
        expect(read().includes(NO_ROWS_WORDS)).toBe(false);
        await press("#unread-balances #reread");
        await until("the rows", () => there("#acct tr[data-token]"));
        expect([there("#unread-balances"), there("#firstdeposit"), document.querySelectorAll("#acct tr[data-token]").length > 1]).toEqual([false, false, true]);
        // (and gone again, the page open: the table gives way to the mark)
        await rows(NO_ROWS_WORDS);
        expect([there("#unread-balances"), document.querySelectorAll("#acct tr[data-token]").length]).toEqual([true, 0]);
        // (an answer that was read and has no row: nothing held anywhere, and a deposit is offered)
        await page("atab=balances", (m) => void vi.spyOn(m, "balances").mockImplementation(() => (tell) => (tell([], { block: 1, live: true }), () => undefined)));
        expect([there("#unread-balances"), there("#firstdeposit")]).toEqual([false, true]);
        await page("show=signedout&atab=balances");
        expect([there("#unread-balances"), there("#firstdeposit")]).toEqual([false, false]);
        // (balances that have NOT ANSWERED YET are not balances that could not be read: no mark, and the form does not say so)
        await page("atab=balances", (m) => void vi.spyOn(m, "balances").mockImplementation(() => () => () => undefined));
        expect([there("#unread-balances"), text("#go") === WORDS]).toEqual([false, false]);
    });
    it("Positions: the mark and its Refresh, no \"No open position\" and no count on the tab; the position is there when the rows come; apart from an account that owes nothing", async () => {
        await page("show=norows&margin=long&atab=positions");
        expect([text("#unread-positions .badge"), there("#unread-positions #reread"), there("#nopos"), there("#positions .pos"), there("#n-pos")]).toEqual(["Not available", true, false, false, false]);
        await rows(null);
        await until("the position", () => there("#positions .pos"));
        expect([there("#unread-positions"), there("#nopos"), text("#n-pos")]).toEqual([false, false, "1"]);
        await rows(NO_ROWS_WORDS);
        expect([there("#unread-positions"), there("#positions .pos"), there("#n-pos")]).toEqual([true, false, false]);
        await press("#unread-positions #reread");
        await until("the position again", () => there("#positions .pos"));
        await page("margin=none&atab=positions");
        expect([there("#unread-positions"), text("#nopos")]).toEqual([false, "No open position"]);
    });
    it("Balances with the margin accounts alone not read: the Margin column says no figure of them and offers no transfer; the balances stand", async () => {
        await page("margin=long&atab=balances", (m) => void vi.spyOn(m, "positions").mockImplementation(() => (tell) => (tell({ unread: "only the accounts" }, { block: 1, live: false }), () => undefined)));
        await until("the rows", () => there('#acct tr[data-token="3"]'));
        const margin = () => ["2", "3"].map((t) => text(`#acct tr[data-token="${t}"] [data-margin]`));
        expect([margin(), there("#acct [data-move]"), there("#unread-balances"), Number((text('#acct tr[data-token="2"] [data-available]') ?? "").replace(/,/g, "")) > 0]).toEqual([["—", "—"], false, false, true]);
        // (read, the same column says the account's figures: 0.1 BTC held, no USD; and offers the transfer)
        await page("margin=long&atab=balances");
        await until("the rows", () => there('#acct tr[data-token="3"]'));
        expect([margin(), there("#acct [data-move]")]).toEqual([["0", "0.1"], true]);
    });
    it("Pool: the person's shares are not \"0\": not available is said where their figure would stand, and what follows from it is a dash", async () => {
        await page("show=norows&atab=pool");
        expect([text("#myshares"), text("#myworth"), text("#mypart"), there('[data-pool="leave"]')]).toEqual(["Not available", "—", "—", false]);
        await rows(null);
        await until("the shares", () => text("#myshares") !== "Not available");
        expect([/^[\d,.]+ · [\d.]+%$/.test(text("#myshares") ?? ""), text("#myworth") === "—", text("#mypart") === "—"]).toEqual([true, false, false]);
    });
    it("Details lists what failed each read, as it came; and nothing of it where the rows were read", async () => {
        await page("show=norows&margin=long");
        const lines = () => (text("#detailtext") ?? "").split("\n").filter((l) => l.includes("could not be read"));
        expect(lines()).toEqual([`balances could not be read: ${NO_ROWS_WORDS}`, `margin accounts could not be read: ${NO_ROWS_WORDS}`]);
        await rows("");
        expect(lines()).toEqual(["balances could not be read: no reason was given", "margin accounts could not be read: no reason was given"]);
        await rows(null);
        expect(lines()).toEqual([]);
    });
});

describe("the sheets: a balance that could not be read is a dash, and the button is off with that reason", () => {
    it("Transfer: no Available figure, Max off, the reason in the line with the wallet's words behind Details, and no place chosen from a nought that was not read; the rows come and the dialog is the account's", async () => {
        await page("show=norows&margin=long&sheet=transfer");
        await until("the dialog", () => there("#dlg #mv"));
        expect([text("#mv-avail"), off("#mv-max"), document.querySelector("#mv")?.getAttribute("data-from")]).toEqual(["—", true, "SPOT"]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
        await type("#mv-amt", "5");
        expect([text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([WORDS + "Details", true]);
        // (words that are empty: no Details to open)
        await rows("");
        expect(await sheet()).toEqual([WORDS, true, null]);
        await rows(null);
        await until("the balance", () => text("#mv-avail") !== "—");
        expect([/^[\d,.]+$/.test(text("#mv-avail") ?? ""), off("#mv-max"), text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([true, false, "", false]);
        // (out of the account, with the account alone not read: the same)
        await page("margin=long&sheet=transfer&dir=out", (m) => void vi.spyOn(m, "positions").mockImplementation(() => (tell) => (tell({ unread: "only the accounts" }, { block: 1, live: false }), () => undefined)));
        await until("the dialog", () => there("#dlg #mv"));
        expect([text("#mv-avail"), off("#mv-max")]).toEqual(["—", true]);
        expect(await sheet()).toEqual([WORDS + "Details", true, "only the accounts"]);
        // (into the account, with the balances alone not read: the same)
        await page("margin=long&sheet=transfer", (m) => void vi.spyOn(m, "balances").mockImplementation(() => (tell) => (tell({ unread: "only the balances" }, { block: 1, live: false }), () => undefined)));
        await until("the dialog", () => there("#dlg #mv"));
        expect([text("#mv-avail"), off("#mv-max"), document.querySelector("#mv")?.getAttribute("data-from")]).toEqual(["—", true, "SPOT"]);
        expect(await sheet()).toEqual([WORDS + "Details", true, "only the balances"]);
    });
    it("a press answered while the rows cannot be read: the line is the reason, with the words behind Details, never the wallet's sentence as it came; and that sentence does not come back as the line when the rows are read again", async () => {
        const SENTENCE = "the node could not be asked for what ex holds";
        const refused = { state: "REFUSED" as const, id: null, refused: SENTENCE };
        // A TRANSFER into the margin account: the read fails between the dialog's drawing and the press
        await page("margin=long&sheet=transfer");
        await until("the dialog", () => there("#dlg #mv"));
        await type("#mv-amt", "5");
        await until("the button", () => off("#dlg #ok") === false);
        vi.spyOn(mock(), "to_margin").mockImplementation(() => (mock().rows(SENTENCE), Promise.resolve(refused)));
        await press("#dlg #ok");
        await settle();
        expect(await sheet()).toEqual([WORDS + "Details", true, SENTENCE]);
        await rows(null);
        await until("the button", () => off("#dlg #ok") === false);
        expect(text("#dlg #dmsg")).toBe("");
        // A NEW MARKET: the answer first (the page's own read still says the balances), and then the read fails
        await page("sheet=new");
        await until("the sheet", () => there("#dlg #m-b"));
        await type("#m-b", "30000");
        await type("#m-q", "0.1");
        expect([text("#dlg #dmsg"), off("#dlg #ok")]).toEqual(["", false]);
        vi.spyOn(mock(), "create_market").mockImplementation(() => Promise.resolve(refused));
        await press("#dlg #ok");
        await settle();
        // (a refusal that names no kind is a sentence, said as it came: the page cannot know more of it than its own read says)
        expect([text("#dlg #dmsg")?.toLowerCase(), off("#dlg #ok")]).toEqual([SENTENCE, false]);
        await rows(SENTENCE);
        expect(await sheet()).toEqual([WORDS + "Details", true, SENTENCE]);
        await rows(null);
        expect([text("#dlg #dmsg"), off("#dlg #ok")]).toEqual(["", false]);
    });
    it("Close, and Stop / take profit: a sheet open when the account can no longer be read stands, with the reason and no figure, its button off; it is the position's again when the rows come", async () => {
        for (const [opens, title, figure] of [["[data-close]", "Close BTC/USD", "#c-amount"], ["[data-stops]", "Stop / take profit · BTC/USD", "#st-amount"]]) {
            await page("margin=long&atab=positions");
            await until("the position", () => there(`#positions ${opens}`));
            await press(`#positions ${opens}`);
            await until("the sheet", () => there(`#dlg ${figure}`));
            await rows(NO_ROWS_WORDS);
            expect([text("#dlg h3"), there(`#dlg ${figure}`), text("#dlg .body")]).toEqual([title, false, ""]);
            expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
            await rows(null);
            await until("the sheet's figures", () => there(`#dlg ${figure}`));
            expect([/[\d.]+ BTC$/.test(text(`#dlg ${figure}`) ?? ""), text("#dlg #dmsg")]).toEqual([true, ""]);
        }
    });
    /** The Transfer dialog's Available: its figure ("—": none could be read), whether Max can be pressed, and whether Show stands for the figure. */
    const avail = () => [text("#mv-avail"), document.querySelector("#mv-max") ? !off("#mv-max") : null, there("#mv-read")];
    const way = () => [document.querySelector<HTMLElement>("#mv")?.dataset.from, document.querySelector<HTMLElement>("#mv")?.dataset.to];
    it("a transfer from Spot to the wallet (Withdraw) rests on the balances: off, with a dash; from the wallet to Spot (Deposit) it rests on the wallet's own figure alone: live as on any day where the wallet says it, off with the reason where it cannot say that either", async () => {
        await page("atab=balances");
        await until("the rows", () => there('#acct tr[data-token="2"] [data-fund="withdraw"]'));
        await press('#acct tr[data-token="2"] [data-fund="withdraw"]');
        const max = text("#mv-avail"), unit = text("#mv-unit"); // prettier-ignore
        expect([way(), /^[\d,.]*[1-9][\d,.]*$/.test(max ?? ""), avail().slice(1)]).toEqual([["SPOT", "WALLET"], true, [true, false]]);
        await rows(NO_ROWS_WORDS);
        expect([way(), text("#mv-unit"), avail()]).toEqual([["SPOT", "WALLET"], unit, ["—", false, false]]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
        await type("#mv-amt", "1");
        expect([text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([WORDS + "Details", true]);
        await rows(null);
        expect([avail(), text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([[max, true, false], "", false]);
        // FROM THE WALLET, the wallet's own list said: its figure, and a press deposits
        await page("atab=balances");
        await until("the rows", () => there('#acct tr[data-token="2"] [data-fund="deposit"]'));
        await press('#acct tr[data-token="2"] [data-fund="deposit"]');
        const inWallet = text("#mv-avail"), sent = vi.spyOn(mock(), "deposit"); // prettier-ignore
        expect([way(), /^[\d,.]*[1-9][\d,.]*$/.test(inWallet ?? "")]).toEqual([["WALLET", "SPOT"], true]);
        await rows(NO_ROWS_WORDS);
        expect([way(), text("#mv-unit"), avail(), text("#dlg #dmsg")]).toEqual([["WALLET", "SPOT"], unit, [inWallet, true, false], ""]);
        await type("#mv-amt", "1");
        expect([text("#dlg #dmsg"), off("#dlg #ok")]).toEqual(["", false]);
        await type("#mv-amt", "999999999");
        expect([text("#dlg #dmsg"), off("#dlg #ok")]).toEqual(["Not enough in wallet", true]);
        // (the turn while the balances cannot be read: to a withdrawal, which rests on them)
        await press("#mv-swap");
        expect([way(), avail()]).toEqual([["SPOT", "WALLET"], ["—", false, false]]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
        await press("#mv-swap");
        await type("#mv-amt", "1");
        await press("#dlg #ok");
        await until("the deposit", () => !there("#dlg"));
        expect([sent.mock.calls.length, sent.mock.calls[0]?.slice(0, 2)]).toEqual([1, [2, 10_000n]]);
        // ... AND ITS OWN LIST LOST TOO: the figure is not known
        await page("atab=balances");
        await until("the rows", () => there('#acct tr[data-token="2"] [data-fund="deposit"]'));
        await press('#acct tr[data-token="2"] [data-fund="deposit"]');
        await rows(NO_ROWS_WORDS, false);
        expect([way(), text("#mv-unit"), avail()]).toEqual([["WALLET", "SPOT"], unit, ["—", false, false]]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
        await type("#mv-amt", "1");
        expect([text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([WORDS + "Details", true]);
        // (a wallet that has NOT LET this app read is another thing: "Show", and the deposit goes)
        await page("show=nowallet&atab=balances");
        await until("the rows", () => there('#acct tr[data-token="2"] [data-fund="deposit"]'));
        await press('#acct tr[data-token="2"] [data-fund="deposit"]');
        await type("#mv-amt", "1");
        expect([avail(), text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([[null, null, true], "", false]);
    });
    it("a transfer from the wallet while the wallet's own list has not answered: no figure yet, the button off, and nothing said; a dialog of a token that is none of the open market's two stays that token's", async () => {
        await page("atab=balances");
        await until("the rows", () => there("#acct tr[data-token]"));
        const token = [...document.querySelectorAll("#acct tr[data-token]")].map((r) => r.getAttribute("data-token")!).find((t) => t !== "2" && t !== "3")!;
        await press(`#acct tr[data-token="${token}"] [data-fund="deposit"]`);
        const unit = text("#mv-unit");
        expect([way(), !!unit, /^[\d,.]+$/.test(text("#mv-avail") ?? ""), there("#mv-read")]).toEqual([["WALLET", "SPOT"], true, true, false]);
        // (the wallet's own list is asked and has not answered)
        vi.spyOn(mock(), "wallet_tokens").mockImplementation(() => () => undefined);
        await rows(NO_ROWS_WORDS);
        await type("#mv-amt", "1");
        expect([text("#mv-unit"), avail(), text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([unit, ["—", false, false], "", true]);
        // (and the wallet's own list lost with the balances: the same token's dialog, off with the reason)
        await page("atab=balances");
        await until("the rows", () => there(`#acct tr[data-token="${token}"] [data-fund="deposit"]`));
        await press(`#acct tr[data-token="${token}"] [data-fund="deposit"]`);
        await rows(NO_ROWS_WORDS, false);
        expect([text("#mv-unit"), avail()]).toEqual([unit, ["—", false, false]]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
    });
    it("a transfer from the wallet of a token the wallet has none of: 0, Max off, and the button off with that in its line; with the balances not read and the wallet's own list read, which has no line of the token, it is still 0 and never Show", async () => {
        await page("atab=balances");
        await until("the rows", () => there("#acct tr[data-token]"));
        // (a token held at the exchange that the wallet's own list has no line of)
        const listed = ((await first(mock().wallet_tokens)) ?? []).map((b) => String(b.token.id));
        const token = [...document.querySelectorAll("#acct tr[data-token]")].map((r) => r.getAttribute("data-token")!).find((t) => !listed.includes(t))!;
        await press(`#acct tr[data-token="${token}"] [data-fund="deposit"]`);
        expect([listed.length > 0, way(), avail(), text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([true, ["WALLET", "SPOT"], ["0", false, false], "Nothing in wallet", true]);
        await rows(NO_ROWS_WORDS);
        expect([way(), avail(), text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([["WALLET", "SPOT"], ["0", false, false], "Nothing in wallet", true]);
    });
    it("the mock-up's own sheet that rests on a balance (a lending order's move): a dash, and off with the reason", async () => {
        await page("stage2=on&atab=lending");
        await until("the order", () => there("#acct [data-edit]"));
        await press("#acct [data-edit]");
        await until("the sheet", () => there("#e-rests"));
        await type("#e-amt", "3000");
        expect([document.querySelector("#e-max")?.tagName, text("#dlg #dmsg"), off("#dlg #ok")]).toEqual(["BUTTON", "", false]);
        await rows(NO_ROWS_WORDS);
        expect([document.querySelector("#e-max")?.tagName, text("#e-max")]).toEqual(["B", "—"]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
    });
    it("the pool's sheets: Enter pool is off with the reason, both Available figures a dash, and no press waits; Exit pool and Sell shares likewise when the balances go while they are open", async () => {
        await page("show=norows&atab=pool");
        await press('[data-pool="join"]');
        expect([text("#dlg h3"), text("#p-bmax"), text("#p-qmax"), document.querySelector("#p-bmax")?.tagName]).toEqual(["Enter pool", "—", "—", "B"]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
        await type("#p-base", "0.01");
        expect([text("#dlg #dmsg"), off("#dlg #ok"), text("#p-shares")]).toEqual([WORDS + "Details", true, "—"]);
        await rows(null);
        await until("the entry", () => text("#p-shares") !== "—");
        expect([document.querySelector("#p-bmax")?.tagName, text("#dlg #dmsg"), off("#dlg #ok")]).toEqual(["BUTTON", "", false]);
        // EXIT POOL, open when the balances go
        await page("atab=pool");
        await until("the shares", () => there('[data-pool="leave"]'));
        await press('[data-pool="leave"]');
        const mine = text("#x-max");
        await type("#x-amt", "1");
        expect([document.querySelector("#x-max")?.tagName, text("#dlg #dmsg"), off("#dlg #ok")]).toEqual(["BUTTON", "", false]);
        await rows(NO_ROWS_WORDS);
        expect([text("#dlg h3"), document.querySelector("#x-max")?.tagName, text("#x-max")]).toEqual(["Exit pool", "B", "—"]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
        await rows(null);
        expect([text("#x-max"), text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([mine, "", false]);
        // SELL SHARES likewise
        await press("#dlg button.ghost");
        await press('[data-pool="sell"]');
        await type("#s-amt", "1");
        await until("the sale's reading", () => text("#s-get") !== "—");
        expect([text("#dlg h3")?.startsWith("Sell "), document.querySelector("#s-max")?.tagName, text("#dlg #dmsg"), off("#dlg #ok")]).toEqual([true, "BUTTON", "", false]);
        await rows(NO_ROWS_WORDS);
        expect([document.querySelector("#s-max")?.tagName, text("#s-max")]).toEqual(["B", "—"]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
    });
    it("Enter pool, the entry's reading alone not had: the button is off and says so, with what failed it behind Details, and a press between two keys is answered (it never waits without end)", async () => {
        let fails = true;
        await page("atab=pool", (m) => {
            const entry = m.pool_entry.bind(m);
            vi.spyOn(m, "pool_entry").mockImplementation((market, base, quote) => (tell) => (fails ? (tell(unreadEntry("only the entry"), { block: 1, live: false }), () => undefined) : entry(market, base, quote)(tell)));
        });
        await press('[data-pool="join"]');
        await type("#p-base", "0.01");
        expect([text("#p-shares"), document.querySelector("#p-bmax")?.tagName]).toEqual(["—", "BUTTON"]);
        expect(await sheet()).toEqual(["Not available now" + "Details", true, "only the entry"]);
        // (the hook itself, as a press between two keys asks it: an answer, refused as not read)
        const e = await first(mock().pool_entry(1, 1_000_000n, 0n));
        expect([e.refused, e.unread]).toEqual(["not read", "only the entry"]);
        fails = false;
        await type("#p-base", "0.02");
        await until("the entry", () => text("#p-shares") !== "—");
        expect([text("#dlg #dmsg"), off("#dlg #ok")]).toEqual(["", false]);
    });
    it("New market: no figure, the button off with the reason, and the wallet is NOT asked to show itself (that is for a wallet that has not let this app read)", async () => {
        const asked = (m: Dummy) => vi.spyOn(m, "request_read");
        let spy: ReturnType<typeof asked> | null = null;
        // (the wallet's own list lost with the rows, as on a network: no token to choose)
        await page("show=norows&wallet=unread&sheet=new", (m) => void (spy = asked(m)));
        await until("the sheet", () => there("#dlg #ok"));
        expect([text("#dlg #ok"), spy!.mock.calls.length, there("#m-bmax")]).toEqual(["Create", 0, false]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
        // (its own list said: the tokens can be chosen, and what there is of each is a dash)
        await page("show=norows&sheet=new", (m) => void (spy = asked(m)));
        await until("the sheet", () => there("#dlg #m-bmax"));
        expect([text("#dlg #ok"), spy!.mock.calls.length, text("#m-bmax"), text("#m-qmax"), document.querySelector("#m-bmax")?.tagName]).toEqual(["Create", 0, "—", "—", "B"]);
        expect(await sheet()).toEqual([WORDS + "Details", true, NO_ROWS_WORDS]);
        await rows(null);
        expect([document.querySelector("#m-bmax")?.tagName, text("#dlg #dmsg")]).toEqual(["BUTTON", ""]);
        // A WALLET THAT HAS NOT LET THIS APP READ, and no two tokens without it, IS asked as the sheet opens
        await page("markets=none&show=nowallet", (m) => void (spy = asked(m)));
        await press("#firstmarket");
        await until("the sheet", () => there("#dlg #ok"));
        expect(spy!.mock.calls.length).toBe(1);
    });
});

describe("an order of the margin account while the account cannot be read", () => {
    it("its row says nothing of a repayment (the plugin says none: null, which is no nought), and Cancel cancels it and says so", async () => {
        await page("margin=waiting&atab=orders");
        await until("the orders", () => there("#acct [data-repays]"));
        const id = document.querySelector("#acct [data-repays]")!.getAttribute("data-repays")!;
        expect(/^Cancel repays ≈ [\d,.]+ USD$/.test(text(`#acct [data-repays="${id}"]`) ?? "")).toBe(true);
        await rows(NO_ROWS_WORDS);
        expect([there(`#acct tr[data-mark="${id}"]`), there("#acct [data-repays]"), (text("#acct") ?? "").includes("repays")]).toEqual([true, false, false]);
        const cancelled = vi.spyOn(mock(), "cancel");
        await press(`#acct [data-cancel="${id}"]`);
        await until("the cancel", () => !there(`#acct tr[data-mark="${id}"]`));
        expect([cancelled.mock.calls.map(([order]) => String(order)), text("#toast")]).toEqual([[id], "Order cancelled"]);
    });
});
