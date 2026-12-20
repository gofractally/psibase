// @vitest-environment happy-dom
//
// THE PAGE ON LIVE QUERIES (gofractally/psibase#2583), over the plugin
// played at its API (test/fake-plugin.ts): what is changed elsewhere shows
// by itself; a plugin that cannot be started, and a read that failed, say
// why and offer the one press that tries again; another account's answer is
// shown to nobody; and nothing is read because time passed. Each test names
// the fault in the page's source that it was seen to fail under.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { letGoOfIdle } from "@/lib/live";
import { FakePlugin } from "@/test/fake-plugin";

import { App } from "./app";

// The account menu is the host's, not this app's.
vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: () => undefined }) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | undefined;
let shown: FakePlugin | undefined;

const settle = async () => {
    for (let i = 0; i < 20; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const show = async (plugin: FakePlugin, settled: () => Promise<void> = settle) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    shown = plugin;
    await act(async () => root!.render(<App plugin={plugin} />));
    await settled();
};
const find = <T extends HTMLElement = HTMLElement>(id: string) => document.querySelector<T>(`[data-testid="${id}"]`);
const said = (id: string) => (find(id)?.textContent ?? "").replace(/\s+/g, " ").trim();
const press = async (el: Element | null | undefined, settled: () => Promise<void> = settle) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settled();
};
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="history-row"]'), (row) => (row.textContent ?? "").replace(/\s+/g, " "));

beforeEach(() => {
    document.body.innerHTML = "";
});
afterEach(async () => {
    await act(async () => root?.unmount());
    root = undefined;
    // (What lingers is let go of: no timer of one test is left for the next.)
    if (shown) letGoOfIdle(shown);
    shown = undefined;
    vi.useRealTimers();
});

describe("what is changed elsewhere", () => {
    // THE FAULT THIS CATCHES: lib/live.ts taking only the first answer of a query (`onItem` returning once there is
    // data): the page would show the fuel, the disk and the prices as they were when it was opened, until a reload.
    it("shows on the open page with no press and nothing called: a transaction the account paid for, and a block's figures", async () => {
        const plugin = new FakePlugin("alice").holds();
        await show(plugin);
        const opened = plugin.opened.length;
        expect(said("fuel-balance")).toBe("4812.4000psi");
        expect(said("position-reserved")).toContain("109.8 MB");
        // From another page, another app: 9.8 MB stored from the reservation, and its transaction billed.
        await act(async () => plugin.stores(9_800_000));
        await settle();
        expect(said("fuel-balance")).toBe("4812.3900psi");
        expect(said("position-reserved")).toContain("100.0 MB");
        expect(said("position-in-use")).toContain("287.7 MB");
        expect(rows()[0]).toContain("-9.8 MB");
        // A block of everybody's: the price of disk moved.
        await act(async () => plugin.block({ spot: 17.5 }));
        await settle();
        expect(said("tile-spot")).toContain("17.5000");
        expect(said("again")).toBe("block 1796001 · read again");
        // The page asked nothing for any of it: no call, and no query opened.
        expect(plugin.calls).toEqual([]);
        expect(plugin.opened.length).toBe(opened);
    });
});

describe("when it cannot be had", () => {
    // THE FAULT THIS CATCHES: app.tsx waiting for the plugin to say who is signed in before it looks at what the
    // first query said (`if (user === undefined || !network) return Reading`): with a plugin that cannot be
    // started the page would say "Reading the network…" for ever, with nothing to press.
    it("says why the plugin could not be started and offers Try again; one press, once it can be, shows the page", async () => {
        const plugin = new FakePlugin("alice").holds();
        plugin.unreachable = "the client plugin of vserver could not be loaded: 503";
        await show(plugin);
        expect(said("page-failed")).toContain("This could not be read: the client plugin of vserver could not be loaded: 503");
        const again = find("page-failed")?.querySelector('[data-testid="try-again"]');
        expect(again?.textContent).toBe("Try again");
        expect(document.body.textContent).not.toContain("Reading the network");
        expect(find("tiles")).toBeNull();
        // Nothing tries by itself.
        const opened = plugin.opened.length;
        await settle();
        expect(plugin.opened.length).toBe(opened);
        // The plugin can be had again: the person presses, once.
        plugin.unreachable = undefined;
        await press(again);
        expect(find("page-failed")).toBeNull();
        expect(said("tile-spot")).toContain("16.8200");
        expect(said("fuel-balance")).toBe("4812.4000psi");
        // (The press is the one intent the page sent: `read_again`. Nothing was read with a call.)
        expect(plugin.calls).toEqual([{ method: "read_again", args: {} }]);
    });

    // THE FAULT THIS CATCHES: the failure's "Try again" not wired to the page's queries (app.tsx `Positions` not
    // handing `onRetry` to `Unread`): the reason would be shown with nothing to press, or a button that does nothing.
    it("says why one part could not be read, beside the rest of the page, and its Try again opens the queries anew", async () => {
        const plugin = new FakePlugin("alice").holds();
        plugin.failing.holding = "the resource service: refused the query";
        await show(plugin);
        expect(said("positions")).toContain("This could not be read: the resource service: refused the query");
        // The rest is drawn.
        expect(said("tile-spot")).toContain("16.8200");
        expect(said("fuel-balance")).toBe("4812.4000psi");
        const again = find("positions")?.querySelector('[data-testid="try-again"]');
        expect(again?.textContent).toBe("Try again");
        const opened = plugin.asked("holding").length;
        delete plugin.failing.holding;
        // (Nothing tries by itself.)
        await settle();
        expect(plugin.asked("holding").length).toBe(opened);
        expect(said("positions")).toContain("This could not be read");
        await press(again);
        expect(plugin.asked("holding").length).toBeGreaterThan(opened);
        expect(said("position-reserved")).toContain("109.8 MB");
        expect(find("positions")?.querySelector('[data-testid="try-again"]')).toBeNull();
        // (The press is the one intent the page sent: `read_again`. Nothing was read with a call.)
        expect(plugin.calls).toEqual([{ method: "read_again", args: {} }]);
    });
});

describe("an answer that names another account", () => {
    // THE FAULT THIS CATCHES: lib/live.ts showing whatever a query was answered (the `named !== user` check left
    // out): a page drawn for alice would show the fuel of whoever the plugin then ran as.
    it("is shown to nobody", async () => {
        const plugin = new FakePlugin("alice").holds();
        plugin.fuel = 77.77;
        plugin.answersAs.fuel = "mallory";
        await show(plugin);
        expect(find("fuel-balance")).toBeNull();
        expect(document.body.textContent).not.toContain("77.77");
        // (The network's part is anybody's, and is drawn; the account's part waits for an answer that is alice's.)
        expect(said("tile-spot")).toContain("16.8200");
        expect(said("positions")).toContain("Reading your disk");
        // Answered as alice: it is shown, by itself.
        delete plugin.answersAs.fuel;
        await act(async () => plugin.tell());
        await settle();
        expect(said("fuel-balance")).toBe("77.7700psi");
        expect(said("position-reserved")).toContain("109.8 MB");
    });
});

describe("time", () => {
    // THE FAULT THIS CATCHES: a timer that reads (a `setInterval` that opens the page's queries anew, planted in
    // hooks/use-resources.ts): an open page would ask the plugin, and the plugin the node, on a clock.
    it("is no reason to read: ten minutes of an open page with nothing told open no query and call nothing", async () => {
        vi.useFakeTimers();
        const tick = async () => {
            for (let i = 0; i < 20; i++) await act(async () => { await vi.advanceTimersByTimeAsync(1); });
        };
        const plugin = new FakePlugin("alice").holds();
        await show(plugin, tick);
        expect(said("fuel-balance")).toBe("4812.4000psi");
        const opened = plugin.opened.length;
        const open = plugin.open().length;
        await act(async () => { await vi.advanceTimersByTimeAsync(10 * 60 * 1000); });
        await tick();
        expect(plugin.opened.length).toBe(opened);
        expect(plugin.open().length).toBe(open);
        expect(plugin.calls).toEqual([]);
        // (And what is told meanwhile is still shown: the queries are open, not asleep.)
        await act(async () => plugin.block({ spot: 18 }));
        await tick();
        expect(said("tile-spot")).toContain("18.0000");
    });
});
