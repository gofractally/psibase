// @vitest-environment happy-dom
//
// The page itself over the plugin played at its API (test/fake-plugin.ts):
// what it draws from the plugin's answers in each of the mock-up's
// scenarios, what a press becomes as a call of the client plugin, and that
// it reads again when the plugin says the account's disk changed.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { num } from "@/lib/words";
import { FakePlugin } from "@/test/fake-plugin";

import { App } from "./app";

// The account menu is the host's, not this app's.
vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
const signIn = vi.fn();
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: signIn }) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;

const settle = async () => {
    for (let i = 0; i < 20; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const show = async (plugin: FakePlugin, ownTab = true) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root.render(<App plugin={plugin} ownTab={ownTab} />));
    await settle();
};
const find = <T extends HTMLElement = HTMLElement>(id: string) => document.querySelector<T>(`[data-testid="${id}"]`);
const said = (id: string) => (find(id)?.textContent ?? "").replace(/\s+/g, " ").trim();
const press = async (el: Element | null | undefined) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settle();
};
const type = async (input: HTMLInputElement | null, value: string) => {
    expect(input).toBeTruthy();
    await act(async () => {
        const set = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")!.set!;
        set.call(input, value);
        input!.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
};
const key = async (el: Element | null, name: string) => {
    expect(el).toBeTruthy();
    await act(async () => { el!.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true })); });
};
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="history-row"]'), (row) => (row.textContent ?? "").replace(/\s+/g, " "));

beforeEach(() => {
    document.body.innerHTML = "";
    signIn.mockClear();
});
afterEach(async () => { await act(async () => root?.unmount()); });

describe("a quiet network", () => {
    it("says each resource's price now and what the disk is allocated to", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        expect(said("tile-cpu")).toBe("CPU8.10PSI / ms▲ 85% in 90 d");
        expect(said("tile-net")).toBe("Network0.90PSI / kB▼ 5% in 90 d");
        expect(said("tile-spot")).toBe("Disk, spot16.8200PSI / MB▲ 30% in 90 d");
        expect(said("tile-surge")).toBe("Disk surge0.0000PSI / MBnone in 90 d");
        expect(said("tile-allocated")).toBe("Disk allocated60%of 19.0 GB8.8 GB in use, 1.5 GB reserved, 1.1 GB system");
        expect(said("tile-index")).toBe("Disk index16.4400PSI / MB1 day average of spot");
        expect(said("whoami")).toBe("alice");
        expect(said("fuel-balance")).toBe("4812.4000PSI");
        // The page asked for the default range, 90 days, once.
        expect(plugin.made("bars")).toEqual([{ days: 90 }]);
    });

    it("draws disk in MB or GB and never in bytes, with one measure to a chart", async () => {
        await show(new FakePlugin("alice").holds());
        // With nothing pointed at: the latest day's figures.
        expect(said("allocated-figures")).toBe("4 Dec system 1.1 GB in use 8.8 GB reserved 1.5 GB freed, waiting 0.0 MB capacity 19.0 GB");
        expect(said("spot-figures")).toBe("4 Dec at the end 16.82");
        expect(said("surge-figures")).toBe("4 Dec start 0.00 high 0.00 low 0.00 end 0.00");
        expect(said("own-figures")).toBe("4 Dec in use 277.9 MB reserved 109.8 MB");
        expect(said("cpu-figures")).toBe("4 Dec at the end 8.10");
        // No count of bytes anywhere on the page.
        // (The block's number stands over the figures now, in the page: it is the one long number, and no count of bytes.)
        const main = document.querySelector("main")!.textContent!.replace(/block \d+ · read again/, "");
        expect(main).not.toMatch(/\d{7,}/);
        expect(main).not.toMatch(/\bbytes\b/i);
    });

    it("gives a day's figures under the arrow keys", async () => {
        await show(new FakePlugin("alice").holds());
        const chart = find("spot-chart");
        await key(chart, "ArrowLeft");
        expect(said("spot-figures")).toBe("3 Dec at the end 16.65");
        await key(chart, "ArrowLeft");
        expect(said("spot-figures")).toMatch(/^2 Dec /);
        await key(chart, "ArrowRight");
        expect(said("spot-figures")).toMatch(/^3 Dec /);
    });

    it("draws every chart again over the range chosen", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        for (const days of [7, 30, 365]) {
            await press(find(`range-${days}`));
            expect(plugin.made("bars").at(-1)).toEqual({ days });
            expect(plugin.made("own_bars").at(-1)).toEqual({ days });
        }
        expect(said("tile-spot")).toContain("in 1 y");
        expect(find("range-365")?.getAttribute("aria-pressed")).toBe("true");
    });

    it("says so where the network has no figures for a range yet", async () => {
        const plugin = new FakePlugin("alice");
        plugin.barsKept = 0;
        await show(plugin);
        expect(said("spot-empty")).toBe("No figures yet for this range.");
        expect(said("tile-spot")).toBe("Disk, spot16.8200PSI / MBfrom the curve");
        expect(said("tile-cpu")).toBe("CPU8.10PSI / ms42.0000% in use");
    });
});

describe("a surge in progress", () => {
    it("shows the surge apart from the curve's price, on the tile, the candles and the quote", async () => {
        const plugin = new FakePlugin("alice").holds().surging();
        plugin.ownSurgePpm = 50_000;
        await show(plugin);
        expect(said("tile-surge")).toBe("Disk surge2.1025PSI / MB12.5% on top of the curve's price");
        expect(said("tile-spot")).toContain("16.8200");
        expect(said("surge-figures")).toBe("4 Dec start 0.6308 high 3.15 low 0.00 end 2.10");
        // 64 MB at 16.82: the curve's price, then each surge by itself.
        await type(find<HTMLInputElement>("amount"), "64");
        expect(said("quote-curve")).toBe("1,076.4800 PSI");
        expect(said("quote-network-surge")).toBe("134.5600 PSI");
        expect(said("quote-account-surge")).toBe("53.8240 PSI");
        expect(said("quote-total")).toBe("1,264.8640 PSI");
        expect(num(said("quote-curve")) + num(said("quote-network-surge")) + num(said("quote-account-surge"))).toBeCloseTo(num(said("quote-total")), 4);
        expect(said("reserve-note")).toContain("The surge fee is not returned.");
        expect(said("own-surge")).toContain("Your own surge is 5% of the curve's price");
    });

    it("says there was one in the range once it is over", async () => {
        const plugin = new FakePlugin("alice");
        plugin.pastSurgePpm = 125_000;
        await show(plugin);
        expect(said("tile-surge")).toBe("Disk surge0.0000PSI / MBnone now; highest 3.15 in 90 d");
    });
});

describe("an account with a reservation", () => {
    it("values the reservation at what giving it back pays, not at the market's price", async () => {
        await show(new FakePlugin("alice").holds());
        const reserved = said("position-reserved");
        // 109.8 MB that cost 919.0260: nine tenths of it, not 109.8 x 16.82 = 1,846.84.
        expect(said("position-value")).toBe("827.1234 PSI");
        expect(reserved).toContain("109.8 MB");
        expect(reserved).toContain("8.3700 PSI / MB");
        expect(reserved).toContain("A rise in the price adds nothing.");
        expect(reserved).not.toContain("1,846");
        expect(said("position-in-use")).toContain("277.9 MB");
        expect(said("position-in-use")).toContain("8.5600 PSI / MB");
        expect(said("position-in-use")).toContain("It cost you 2,378.8240 PSI. If freed: returns to your reserved disk at what it cost you. No tokens are paid.");
        expect(said("own-surge")).toContain("You pay no surge of your own now");
    });

    it("lists the history newest first, a free with its value and no tokens", async () => {
        await show(new FakePlugin("alice").holds());
        const list = rows();
        expect(list.map((row) => row.match(/(Use|Give back|Free|Reserve)/)?.[0])).toEqual(["Use", "Give back", "Free", "Reserve"]);
        expect(list[2]).toContain("+40.0 MB");
        expect(list[2]).toContain("—");
        expect(list[2]).toContain("returned to your reserved disk at what it cost you");
        expect(list[1]).toContain("-100.0 MB");
        expect(list[1]).toContain("+753.2200 PSI");
        expect(list[3]).toContain("-2,191.9900 PSI");
        expect(list[3]).toContain("from the curve; curve 2,191.9900 PSI + surge 0.0000 PSI");
        expect(find("show-older")).toBeNull();
    });

    it("reads older history a page at a time", async () => {
        const plugin = new FakePlugin("alice").holds();
        plugin.moves = Array.from({ length: 45 }, () => plugin.moves[0]);
        await show(plugin);
        expect(rows()).toHaveLength(20);
        await press(find("show-older"));
        expect(plugin.made("history").at(-1)).toEqual({ count: 20, before: "20" });
        expect(rows()).toHaveLength(40);
        await press(find("show-older"));
        expect(rows()).toHaveLength(45);
        expect(find("show-older")).toBeNull();
    });

    it("reserves: the three parts add up, the command is one call, and the page reads again", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        expect(plugin.made("quote").at(-1)).toEqual({ bytes: 1_000_000 });
        await type(find<HTMLInputElement>("amount"), "10");
        expect(plugin.made("quote").at(-1)).toEqual({ bytes: 10_000_000 });
        expect(said("quote-curve")).toBe("168.2000 PSI");
        expect(said("quote-network-surge")).toBe("0.0000 PSI");
        expect(said("quote-total")).toBe("168.2000 PSI");
        expect(said("estimate")).toMatch(/^An estimate/);
        expect(said("reserve-note")).toMatch(/^Giving these 10.0 MB back straight away would pay about [\d,.]+ PSI: your average cost less 10%\. The surge fee is not returned\.$/);
        expect(said("fuel-note")).toBe("Paid from your fuel (4812.4000 PSI).");
        expect(said("send")).toBe("Reserve 10.0 MB");
        const holdings = plugin.made("holding").length;
        await press(find("send"));
        expect(plugin.made("reserve")).toEqual([{ bytes: 10_000_000 }]);
        expect(said("reserve-done")).toBe("Reserved 10.0 MB. Transaction a1b2c3d4e5f6…");
        // The plugin said the disk changed: the account's part was read again, and shows it.
        expect(plugin.made("holding").length).toBeGreaterThan(holdings);
        expect(said("position-reserved")).toContain("119.8 MB");
        expect(rows()[0]).toContain("Reserve");
        expect(rows()[0]).toContain("+10.0 MB");
        expect(rows()[0]).toContain("-168.2000 PSI");
        expect(said("fuel-balance")).toBe("4644.2000PSI");
    });

    it("says when a reservation costs more than the fuel holds", async () => {
        const plugin = new FakePlugin("alice").holds();
        plugin.fuel = 100;
        await show(plugin);
        await type(find<HTMLInputElement>("amount"), "64");
        expect(said("fuel-note")).toContain("That is less than this costs: what is missing is moved from your balance in the same transaction, and you are asked first.");
    });

    it("gives back: what is paid is the quote's, never more than is held", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        await press(find("mode-give-back"));
        await type(find<HTMLInputElement>("amount"), "9.8");
        expect(said("held")).toBe("109.8 MB");
        // 9.8 of 109.8 MB whose basis is 919.0260: nine tenths to the account, a tenth kept.
        expect(said("quote-paid")).toBe("73.8234 PSI");
        expect(said("quote-fee")).toBe("8.2026 PSI");
        expect(said("give-back-note")).toContain("A rise in the price adds nothing.");
        await press(find("send"));
        expect(plugin.made("give_back")).toEqual([{ bytes: 9_800_000 }]);
        expect(said("reserve-done")).toMatch(/^Given back 9.8 MB\./);
        expect(said("position-reserved")).toContain("100.0 MB");
        expect(rows()[0]).toContain("+73.8234 PSI");
        // More than is held cannot be sent.
        await type(find<HTMLInputElement>("amount"), "500");
        expect(said("give-back-note")).toContain("You hold 100.0 MB reserved: that is the most you can give back.");
        expect(find<HTMLButtonElement>("send")?.disabled).toBe(true);
    });

    it("shows the plugin's own sentence when a command is refused, and an amount that is not one", async () => {
        const plugin = new FakePlugin("alice").holds();
        plugin.failing.reserve = "Your fuel and your balance together do not cover this reservation.";
        await show(plugin);
        await press(find("send"));
        expect(said("reserve-problem")).toBe("Your fuel and your balance together do not cover this reservation.");
        expect(find("reserve-done")).toBeNull();
        await type(find<HTMLInputElement>("amount"), "lots");
        expect(said("reserve-problem")).toBe("An amount is megabytes, as a number: 64, or 0.5.");
        expect(find<HTMLButtonElement>("send")?.disabled).toBe(true);
    });
});

describe("the bars of a range", () => {
    it("draws a week as bars of two hours, a quarter as days, each read in one call", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        expect(said("disk-surge")).toContain("one candle for each day");
        expect(said("spot-figures")).toBe("4 Dec at the end 16.82");
        await press(find("range-7"));
        expect(plugin.made("bars")).toEqual([{ days: 90 }, { days: 7 }]);
        expect(said("disk-surge")).toContain("one candle for each 2 hours");
        // The bar still open is the last: it starts at midnight of the 4th.
        expect(said("spot-figures")).toBe("4 Dec 00:00 at the end 16.82");
        await key(find("spot-chart"), "ArrowLeft");
        expect(said("spot-figures")).toMatch(/^3 Dec 22:00 at the end /);
        await press(find("range-365"));
        expect(said("disk-surge")).toContain("one candle for each 4 days");
    });
});

describe("while the page is open", () => {
    it("follows each block's figures of the network: the tiles and the open bar, with nothing asked again", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        const asked = plugin.calls.length;
        expect(said("spot-figures")).toBe("4 Dec at the end 16.82");
        await act(async () => plugin.block({ spot: 17.5, surgePpm: 100_000, pool: 950 * 1_000_000 }));
        expect(said("tile-spot")).toContain("17.5000");
        expect(said("tile-surge")).toBe("Disk surge1.7500PSI / MB10% on top of the curve's price");
        expect(said("tile-allocated")).toContain("950.0 MB freed and waiting");
        expect(said("again")).toBe("block 1796001 · read again");
        // The open bar moved with it: its end, its high, and the allocation at its end.
        expect(said("spot-figures")).toBe("4 Dec at the end 17.50");
        expect(said("surge-figures")).toBe("4 Dec start 0.00 high 1.75 low 0.00 end 1.75");
        expect(said("allocated-figures")).toContain("freed, waiting 950.0 MB");
        // A closed bar did not.
        await key(find("spot-chart"), "ArrowLeft");
        expect(said("spot-figures")).toBe("3 Dec at the end 16.65");
        expect(plugin.calls.slice(asked).filter((call) => call.method !== "overview_after")).toEqual([]);
    });

    it("asks for the network's figures as of a later block while the service does not say them, one question at a time", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        // One question is open, for a block after the one shown.
        expect(plugin.made("overview_after")).toEqual([{ block: 1_796_000 }]);
        const asked = plugin.calls.length;
        await act(async () => plugin.laterBlock({ spot: 17.5 }));
        await settle();
        expect(said("tile-spot")).toContain("17.5000");
        expect(said("spot-figures")).toBe("4 Dec at the end 17.50");
        expect(said("again")).toBe("block 1796005 · read again");
        // Nothing else was read for it, and the next question waits its turn.
        expect(plugin.calls.slice(asked).filter((call) => call.method !== "overview_after")).toEqual([]);
    });

    it("follows the account's own transactions: its disk and fuel, with nothing of them asked again", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        const asked = plugin.calls.length;
        // A file stored from another app: 9.8 MB from the reservation.
        await act(async () => plugin.stores(9_800_000));
        expect(said("position-reserved")).toContain("100.0 MB");
        expect(said("position-in-use")).toContain("287.7 MB");
        expect(said("fuel-balance")).toBe("4812.3900PSI");
        expect(rows()[0]).toContain("Use");
        expect(rows()[0]).toContain("-9.8 MB");
        expect(rows()[0]).toContain("from your reservation");
        // Nothing of the account was read again; only the form's quote, which is for the reservation as it now is.
        expect(plugin.calls.slice(asked).map((call) => call.method).filter((method) => method !== "overview_after")).toEqual(["quote"]);
    });
});

describe("a transaction that removed as much as it wrote", () => {
    it("is a row that says nothing changed, and changes no figure", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        const before = [said("position-reserved"), said("position-in-use")];
        await act(async () => plugin.rewrites());
        expect(rows()[0]).toContain("No change");
        expect(rows()[0]).toContain("Wrote 1,024 B, removed 1,024 B: no change to your disk");
        // No disk and no tokens are said to have moved; the disk after is what it was.
        expect(rows()[0]).toContain("No change——109.8 MB277.9 MB");
        expect([said("position-reserved"), said("position-in-use")]).toEqual(before);
        // It is in the kept history too, after the page reads again.
        await press(find("again"));
        expect(rows()[0]).toContain("Wrote 1,024 B, removed 1,024 B: no change to your disk");
        expect(rows().filter((row) => row.includes("No change"))).toHaveLength(1);
    });
});

describe("an account whose history the network does not keep", () => {
    it("shows its disk as it is now, says why there is no history, and offers to have it kept", async () => {
        const plugin = new FakePlugin("alice").holds().keepsNoHistory();
        await show(plugin);
        // The positions are the account's row: they need no history.
        expect(said("position-value")).toBe("827.1234 PSI");
        expect(said("own-now")).toContain("In use277.9 MB");
        expect(said("own-now")).toContain("Reserved109.8 MB");
        expect(said("own-now")).toContain("Your disk over time is drawn only for an account whose history the network keeps");
        expect(find("own-chart")).toBeNull();
        expect(said("history-off")).toContain("The network keeps no history of your disk");
        expect(said("history-off")).toContain("Each kept record costs 0.0100 PSI, with the transaction it is of.");
        expect(said("no-history")).toBe("Nothing since you opened this page.");
        expect(rows()).toEqual([]);
    });

    it("lists what its transactions did since the page was opened, from their billing", async () => {
        const plugin = new FakePlugin("alice").holds().keepsNoHistory();
        await show(plugin);
        await act(async () => plugin.stores(9_800_000));
        expect(rows()).toHaveLength(1);
        expect(rows()[0]).toContain("-9.8 MB");
        expect(said("own-now")).toContain("Reserved100.0 MB");
        // Its own command too: the row stays after the page reads again.
        await press(find("send"));
        expect(plugin.made("reserve")).toEqual([{ bytes: 1_000_000 }]);
        expect(rows()).toHaveLength(2);
        expect(rows()[0]).toContain("Reserve");
        expect(said("position-reserved")).toContain("101.0 MB");
    });

    it("has the network keep it when asked, and then shows what is kept", async () => {
        const plugin = new FakePlugin("alice").holds().keepsNoHistory();
        await show(plugin);
        await press(find("keep-history"));
        expect(plugin.made("keep_history")).toEqual([{ on: true }]);
        expect(find("history-off")).toBeNull();
        expect(rows()).toHaveLength(4);
        expect(find("own-chart")).toBeTruthy();
        expect(said("history")).toContain("The network keeps a record of each of your transactions. Each kept record costs 0.0100 PSI");
        await press(find("stop-history"));
        expect(plugin.made("keep_history").at(-1)).toEqual({ on: false });
        expect(said("history-off")).toContain("The network keeps no history of your disk");
    });

    it("says the plugin's sentence when that is refused", async () => {
        const plugin = new FakePlugin("alice").holds().keepsNoHistory();
        plugin.failing.keep_history = "Out of fuel: the transaction costs more than your fuel holds.";
        await show(plugin);
        await press(find("keep-history"));
        expect(said("history-problem")).toBe("Out of fuel: the transaction costs more than your fuel holds.");
        expect(said("history-off")).toContain("The network keeps no history");
    });
});

describe("disk that others freed", () => {
    it("shows the pool in the allocation, the account's share that waits, and a share made reserved in the history", async () => {
        await show(new FakePlugin("alice").holds().shares());
        expect(said("tile-allocated")).toBe("Disk allocated65%of 19.0 GB8.8 GB in use, 1.5 GB reserved, 1.1 GB system, 950.0 MB freed and waiting");
        expect(said("position-waiting")).toBe("Freed disk, waiting12.0 MB———Your share of disk that others freed. It becomes reserved with your next transaction, by itself.");
        expect(said("own-waiting")).toBe("12.0 MB waiting: your share of freed disk becomes reserved with your next transaction.");
        expect(rows()[0]).toContain("From the pool");
        expect(rows()[0]).toContain("+5.0 MB");
        expect(rows()[0]).toContain("your share of freed disk became reserved, at what your disk in use cost you");
        // The allocation's chart draws the pool as a band of its own.
        expect(said("allocated-figures")).toBe("4 Dec system 1.1 GB in use 8.8 GB reserved 1.5 GB freed, waiting 950.0 MB capacity 19.0 GB");
    });

    it("says nothing of a share where none waits", async () => {
        await show(new FakePlugin("alice").holds());
        expect(find("position-waiting")).toBeNull();
        expect(find("own-waiting")).toBeNull();
    });
});

describe("an account with no reservation", () => {
    it("shows nothing held, nothing to give back and an empty history", async () => {
        await show(new FakePlugin("bob"));
        expect(said("position-reserved")).toContain("0.0 MB");
        expect(said("position-value")).toBe("0.0000 PSI");
        expect(said("own-empty")).toBe("You have used and reserved no disk in this range.");
        expect(said("no-history")).toMatch(/^Nothing yet\./);
        await press(find("mode-give-back"));
        expect(said("give-back-note")).toContain("You hold 0.0 MB reserved");
        expect(find<HTMLButtonElement>("send")?.disabled).toBe(true);
    });
});

describe("nobody signed in", () => {
    it("shows the network's part and invites sign-in for the account's", async () => {
        const plugin = new FakePlugin("");
        await show(plugin);
        expect(said("tile-spot")).toContain("16.8200");
        expect(said("spot-figures")).toBe("4 Dec at the end 16.82");
        expect(find("whoami")).toBeNull();
        for (const part of ["own-disk", "positions", "history"]) expect(find(part)?.querySelector("[data-signed-out]")).toBeTruthy();
        // Nothing of an account was asked for.
        for (const method of ["holding", "history", "own_bars", "fuel", "reserve", "give_back", "keep_history"] as const) expect(plugin.made(method)).toEqual([]);
        // The market's price is still quoted, without an account's surge.
        expect(said("quote-total")).toBe("16.8200 PSI");
        expect(said("quote-account-surge")).toBe("sign in to see");
        expect(find("send")).toBeNull();
        await press(find("reserve-sign-in"));
        expect(signIn).toHaveBeenCalledTimes(1);
        await press(find("header-sign-in"));
        expect(signIn).toHaveBeenCalledTimes(2);
    });
});

describe("a network that does not bill", () => {
    it("says so plainly, with no prices and no zeros", async () => {
        const plugin = new FakePlugin("alice");
        plugin.billing = false;
        await show(plugin);
        expect(said("no-billing")).toContain("This network does not bill");
        expect(said("no-billing")).toContain("Using this network costs nothing now");
        expect(find("tiles")).toBeNull();
        expect(find("reserve")).toBeNull();
        expect(document.body.textContent).not.toMatch(/0\.0000|0\.0 MB/);
        // Nothing with a price was asked for; the settings are still to read.
        for (const method of ["bars", "holding", "quote", "history"] as const) expect(plugin.made(method)).toEqual([]);
        expect(document.querySelectorAll('[data-testid="param"]').length).toBeGreaterThan(0);
    });
});

describe("what is not built yet", () => {
    it("keeps its place and says so", async () => {
        await show(new FakePlugin("alice").holds());
        for (const part of ["index-market", "trade", "fund", "proposals", "changes"]) {
            expect(find(part)?.querySelector("[data-soon]")?.textContent).toMatch(/^Not available yet\./);
        }
        expect(said("params")).toContain("Disk: fee on giving back10%");
        expect(said("params")).toContain("Proposing a change is not available here yet.");
    });

    it("says why where a part could not be read, and keeps the rest", async () => {
        const plugin = new FakePlugin("alice").holds();
        plugin.failing.bars = "the resource service did not answer `candles`";
        plugin.failing.history = "the resource service: refused the query";
        await show(plugin);
        expect(said("disk-spot")).toContain("This could not be read: the resource service did not answer `candles`");
        expect(said("history")).toContain("This could not be read: the resource service: refused the query");
        expect(said("tile-spot")).toContain("16.8200");
        expect(said("position-value")).toBe("827.1234 PSI");
    });
});

describe("inside the dock", () => {
    it("draws no header of its own: the range, read again and the fuel are in the page", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin, false);
        expect(find("own-header")).toBeNull();
        expect(document.querySelector("header.rs-header")).toBeNull();
        expect(find("whoami")).toBeNull();
        // What the header held is in the page, and works there.
        const main = document.querySelector("main")!;
        expect(main.contains(find("controls"))).toBe(true);
        expect(main.contains(find("fuel-balance"))).toBe(true);
        expect(said("fuel-balance")).toBe("4812.4000PSI");
        await press(find("range-7"));
        expect(plugin.made("bars").at(-1)).toEqual({ days: 7 });
        expect(said("again")).toMatch(/^block \d+ · read again$/);
        // The page still has a first heading.
        expect(document.querySelector("h1")?.textContent).toBe("Resources");
    });

    it("offers a visitor sign-in in the page, not in a strip", async () => {
        await show(new FakePlugin(""), false);
        expect(find("header-sign-in")).toBeNull();
        await press(find("get-sign-in"));
        expect(signIn).toHaveBeenCalledTimes(1);
    });
});

describe("at its own address", () => {
    it("keeps a header with the page's name and the account, and the controls are in the page all the same", async () => {
        await show(new FakePlugin("alice").holds(), true);
        expect(said("own-header")).toBe("Resourcesalice");
        expect(find("own-header")?.contains(find("range-90") as Node)).toBe(false);
        expect(document.querySelector("main")!.contains(find("range-90"))).toBe(true);
    });
});

describe("get resources", () => {
    it("says the fuel, what a full one holds, and the prices it is spent at: the plugin's figures", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        expect(said("fuel-balance")).toBe("4812.4000PSI");
        expect(said("fuel-of")).toBe("96% of 5000.0000 PSI, what your fuel is topped up to.");
        expect(find("fuel-meter")?.getAttribute("aria-valuenow")).toBe("96");
        expect(said("fuel-what")).toContain("8.10 PSI / ms of CPU time, 0.90 PSI / kB of network use, and 16.8200 PSI / MB for disk");
        // What a fill moves at most is what is missing to the capacity: the one subtraction.
        expect(said("fill-cost")).toBe("Filling moves 187.6000 PSI from your balance into your fuel: what is missing to 5000.0000 PSI. If your balance holds less, all of it is moved.");
        // What the plugin does not report is said in words, with no figure.
        expect(said("fill-unknown")).toContain("This page is not told your balance");
        expect(said("fill-unknown")).not.toMatch(/\d/);
        expect(find("auto-unknown")).toBeNull();
        expect(said("auto-kept")).toBe("Kept on this device. Changing it sends no transaction and costs nothing; another device starts from on, below 20%, up to your initial amount.");
    });

    it("says what of the fuel is credit and what waits, where some waits", async () => {
        const plugin = new FakePlugin("alice");
        Object.assign(plugin, { fuel: 13.75, initial: 13.75, fuelWaiting: 13.75 });
        await show(plugin);
        expect(said("fuel-of")).toBe("100% of 13.7500 PSI, what your fuel is topped up to. 0.0000 PSI is credit with the network; 13.7500 PSI is bought and waits to be taken into it.");
        expect(said("fill-cost")).toBe("Your fuel is full: there is nothing to fill, and filling costs nothing.");
    });

    it("fills now: one call of the plugin, and the fuel is read again", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        const read = plugin.made("fuel").length;
        await press(find("fill"));
        expect(plugin.made("fill")).toEqual([{}]);
        expect(said("fill-done")).toBe("Your fuel was filled from your balance. Transaction f111f111f111…");
        expect(plugin.made("fuel").length).toBeGreaterThan(read);
        expect(said("fuel-balance")).toBe("5000.0000PSI");
        expect(said("fill-cost")).toContain("Your fuel is full");
    });

    it("says the fill was made where the client answers no id for an applied transaction: the fuel is read, not assumed", async () => {
        const plugin = new FakePlugin("alice").holds();
        plugin.silentIds = true;
        await show(plugin);
        await press(find("fill"));
        expect(said("fill-done")).toBe("Your fuel was filled from your balance.");
        expect(said("fuel-balance")).toBe("5000.0000PSI");
    });

    it("marks the section on arrival", async () => {
        window.location.hash = "#get";
        try {
            await show(new FakePlugin("alice").holds(), false);
            expect(document.getElementById("get")?.hasAttribute("data-arrived")).toBe(true);
        } finally {
            window.location.hash = "";
        }
    });

    it("says that nothing was added when the fuel is full", async () => {
        const plugin = new FakePlugin("alice");
        Object.assign(plugin, { fuel: 5000 });
        await show(plugin);
        expect(said("fill")).toBe("Fill now");
        await press(find("fill"));
        expect(plugin.made("fill")).toEqual([{}]);
        expect(said("fill-done")).toBe("Nothing was added: your fuel is already full.");
    });

    it("says so when there was nothing to buy fuel with, and shows no balance", async () => {
        const plugin = new FakePlugin("alice");
        Object.assign(plugin, { fuel: 10, initial: 13.75, wallet: 0 });
        await show(plugin);
        expect(said("fill")).toBe("Fill to 13.7500 PSI");
        await press(find("fill"));
        expect(said("fill-done")).toBe(
            "Nothing was added. Your fuel is 3.7500 PSI short of full, and nothing was moved into it: that is the answer when your balance of PSI has nothing to buy fuel with.",
        );
        expect(said("fuel-balance")).toBe("10.0000PSI");
    });

    it("shows the plugin's own sentence when a fill is refused", async () => {
        const plugin = new FakePlugin("alice");
        plugin.failing.fill = "the user declined";
        await show(plugin);
        await press(find("fill"));
        expect(said("fill-problem")).toBe("the user declined");
        expect(find("fill-done")).toBeNull();
    });

    it("with nothing kept on the device: on, below 20%, up to the initial amount; an invited account's and a signed-up one's", async () => {
        const invited = new FakePlugin("alice");
        Object.assign(invited, { fuel: 100, initial: 100 });
        await show(invited);
        expect(find("auto-state")?.getAttribute("data-on")).toBe("true");
        expect(said("auto-state")).toBe("On. Before a transaction of yours is signed, if your fuel is below 20.0000 PSI, it is filled to 100.0000 PSI from your balance, in the same transaction.");
        expect(said("below-percent")).toBe("20%");
        expect(said("below-amount")).toBe("20% of 100.0000 PSI is 20.0000 PSI.");
        expect(find<HTMLInputElement>("level")?.value).toBe("100.0000");
        expect(said("level-says")).toBe("Your initial amount: the fuel this account was created with. Your fuel is at that level now: a fill would move nothing.");
        expect(find("level-initial")).toBeNull();
        // Nothing was written to show it: the defaults are not kept as if they were chosen.
        expect(invited.made("set_auto_fill")).toEqual([]);
        expect(invited.kept).toBeNull();
        document.body.innerHTML = "";
        const signedUp = new FakePlugin("bob");
        Object.assign(signedUp, { fuel: 10, initial: 13.75 });
        await show(signedUp);
        expect(find<HTMLInputElement>("level")?.value).toBe("13.7500");
        expect(said("below-amount")).toBe("20% of 13.7500 PSI is 2.7500 PSI.");
        expect(said("level-says")).toBe(
            "Your initial amount: the fuel this account was created with. A fill to that level now would move 3.7500 PSI: the level less your fuel. A fill only takes what your balance has.",
        );
    });

    it("turns auto-fill off and on with one press each: kept on the device, no transaction, and the percent is the one it had", async () => {
        const plugin = new FakePlugin("alice");
        plugin.kept = { on: true, threshold_percent: 35, top_up: "", at: 5 };
        await show(plugin);
        expect(said("auto-state")).toContain("On. Before a transaction of yours is signed, if your fuel is below 1750.0000 PSI, it is filled to 5000.0000 PSI");
        await press(find("auto-fill"));
        expect(plugin.made("set_auto_fill").map(({ at: _at, ...rest }) => rest)).toEqual([{ on: false, threshold_percent: 35, top_up: "" }]);
        expect(said("auto-done")).toBe("Auto-fill is off. Kept on this device.");
        expect(said("auto-done")).not.toContain("Transaction");
        expect(said("auto-state")).toContain("Off. Nothing is filled for you");
        expect(said("auto-fill")).toBe("Turn auto-fill on");
        expect(said("below-percent")).toBe("35%");
        await press(find("auto-fill"));
        expect(plugin.made("set_auto_fill").map(({ at: _at, ...rest }) => rest).at(-1)).toEqual({ on: true, threshold_percent: 35, top_up: "" });
        expect(said("auto-state")).toContain("On.");
        // Nothing of the wallet's moved, and no fill was asked for.
        expect(plugin.made("fill")).toEqual([]);
        expect(plugin.wallet).toBe(10_000);
    });

    it("moves the percent a step a press, and says the amount it comes to", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await press(find("below-more"));
        expect(said("below-percent")).toBe("25%");
        expect(said("below-amount")).toBe("25% of 5000.0000 PSI is 1250.0000 PSI.");
        expect(plugin.kept).toMatchObject({ on: true, threshold_percent: 25, top_up: "" });
        await press(find("below-less"));
        await press(find("below-less"));
        expect(said("below-percent")).toBe("15%");
        expect(said("auto-done")).toBe("Filled when below 15%. Kept on this device.");
        expect(plugin.kept).toMatchObject({ threshold_percent: 15 });
    });

    it("sets the level the fuel is topped up to, says what a fill to it would move, and goes back to the initial amount", async () => {
        const plugin = new FakePlugin("alice");
        Object.assign(plugin, { fuel: 30, initial: 100 });
        await show(plugin);
        await type(find<HTMLInputElement>("level"), "40.5");
        await press(find("level-keep"));
        expect(plugin.kept).toMatchObject({ on: true, threshold_percent: 20, top_up: "405000" });
        expect(said("auto-done")).toBe("Your fuel is topped up to 40.5000 PSI. Kept on this device.");
        expect(find<HTMLInputElement>("level")?.value).toBe("40.5000");
        expect(said("level-says")).toBe(
            "Your own choice. Your initial amount, the fuel this account was created with, is 100.0000 PSI. A fill to that level now would move 10.5000 PSI: the level less your fuel. A fill only takes what your balance has.",
        );
        // The meter, the fill and the auto-fill sentence all go by the same level.
        expect(said("fuel-of")).toBe("74% of 40.5000 PSI, what your fuel is topped up to.");
        expect(said("fill")).toBe("Fill to 40.5000 PSI");
        expect(said("auto-state")).toContain("below 8.1000 PSI, it is filled to 40.5000 PSI");
        await press(find("level-initial"));
        expect(plugin.kept).toMatchObject({ top_up: "" });
        expect(find<HTMLInputElement>("level")?.value).toBe("100.0000");
        expect(said("auto-done")).toBe("Your fuel is topped up to your initial amount, 100.0000 PSI. Kept on this device.");
        expect(find("level-initial")).toBeNull();
    });

    it("refuses a level that is nothing, not an amount, or under what the network says an account needs, before anything is kept", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        for (const [typed, says] of [
            ["0", "A top-up level is more than nothing."],
            ["1.23456", "An amount of PSI with at most 4 decimals."],
            ["abc", "An amount of PSI with at most 4 decimals."],
            ["2.7499", "At least 2.7500 PSI: what the network says an account needs to act."],
        ]) {
            await type(find<HTMLInputElement>("level"), typed);
            expect(said("level-says")).toBe(says);
            expect(find<HTMLButtonElement>("level-keep")?.disabled).toBe(true);
        }
        expect(plugin.made("set_auto_fill")).toEqual([]);
        await type(find<HTMLInputElement>("level"), "2.75");
        expect(find<HTMLButtonElement>("level-keep")?.disabled).toBe(false);
    });

    it("says so where the network keeps no initial amount, and fills to nothing until a level is chosen", async () => {
        const plugin = new FakePlugin("alice");
        Object.assign(plugin, { fuel: 3, initial: 0 });
        await show(plugin);
        expect(said("auto-state")).toBe("On, with no level to fill to: the network keeps no initial amount for this account. Choose what to top up to.");
        expect(said("fuel-of")).toBe("No top-up level is set.");
        expect(find<HTMLInputElement>("level")?.value).toBe("");
        expect(said("level-says")).toBe("The network keeps no initial amount for this account.");
        expect(said("fill-cost")).toBe("There is no level to fill to: choose what to top up to.");
    });

    it("shows what is kept where another page of this device changed it, and the plugin's sentence where a change is refused", async () => {
        const plugin = new FakePlugin("alice");
        plugin.kept = { on: false, threshold_percent: 50, top_up: "200000", at: 9 };
        await show(plugin);
        expect(said("auto-state")).toContain("Off.");
        expect(said("below-percent")).toBe("50%");
        expect(find<HTMLInputElement>("level")?.value).toBe("20.0000");
        plugin.failing.set_auto_fill = "the host could not keep it";
        await press(find("auto-fill"));
        expect(said("auto-problem")).toBe("the host could not keep it");
        // What is shown is what the device has: still off.
        expect(said("auto-state")).toContain("Off.");
        expect(plugin.kept).toMatchObject({ on: false });
    });

    it("invites a visitor to sign in, and asks nothing of an account", async () => {
        const plugin = new FakePlugin("");
        await show(plugin);
        expect(said("get-signed-out")).toContain("Sign in to see your fuel");
        expect(find("fill")).toBeNull();
        expect(find("auto-fill")).toBeNull();
        for (const method of ["fuel", "fill", "auto_fill", "set_auto_fill"] as const) expect(plugin.made(method)).toEqual([]);
    });

    it("says there is nothing to get on a network that does not bill", async () => {
        const plugin = new FakePlugin("alice");
        plugin.billing = false;
        await show(plugin);
        expect(said("get-no-billing")).toContain("there is no fuel to buy");
        expect(find("fill")).toBeNull();
        expect(find("controls")).toBeNull();
    });

    it("is brought into view and takes the focus when the page is opened at /#get, and when the address becomes it", async () => {
        const seen: string[] = [];
        const was = Element.prototype.scrollIntoView;
        Element.prototype.scrollIntoView = function (this: Element) {
            seen.push(this.id);
        };
        try {
            window.location.hash = "#get";
            await show(new FakePlugin("alice").holds(), false);
            expect(seen.length).toBeGreaterThanOrEqual(1);
            expect(new Set(seen)).toEqual(new Set(["get"]));
            expect(document.activeElement?.id).toBe("get");
            (document.activeElement as HTMLElement).blur();
            // Another address of the page: nothing is scrolled to.
            window.location.hash = "";
            await act(async () => { window.dispatchEvent(new Event("hashchange")); });
            await settle();
            const before = seen.length;
            expect(document.activeElement?.id).not.toBe("get");
            // The address becomes it again (the dock names the route while the page is open).
            window.location.hash = "#get";
            await act(async () => { window.dispatchEvent(new Event("hashchange")); });
            expect(seen.length).toBeGreaterThan(before);
            expect(document.activeElement?.id).toBe("get");
        } finally {
            Element.prototype.scrollIntoView = was;
            window.location.hash = "";
        }
    });

    it("is not scrolled to at the page's plain address", async () => {
        const seen: string[] = [];
        const was = Element.prototype.scrollIntoView;
        Element.prototype.scrollIntoView = function (this: Element) {
            seen.push(this.id);
        };
        try {
            await show(new FakePlugin("alice").holds());
            expect(seen).toEqual([]);
        } finally {
            Element.prototype.scrollIntoView = was;
        }
    });
});
