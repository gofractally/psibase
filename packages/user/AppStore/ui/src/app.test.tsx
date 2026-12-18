// @vitest-environment happy-dom
//
// THE PAGE ON LIVE QUERIES (gofractally/psibase#2583), over the plugin
// played at its API (test/fake-plugin.ts): what is changed elsewhere shows
// by itself; a plugin that cannot be started, and a read that failed, say
// why and offer the one press that tries again; another account's answer is
// shown to nobody; and nothing is read by a call or because time passed.
// Each test names the fault in the page's source that it was seen to fail
// under.
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { letGoOfIdle } from "@/lib/live";
import { FakePlugin, card } from "@/test/fake-plugin";

import { App } from "./app";

// The account menu is the host's, not this app's.
vi.mock("@shared/components/account-menu", () => ({ AccountMenu: () => null }));
vi.mock("@shared/hooks/use-connect-account", () => ({ useConnectAccount: () => ({ mutate: () => undefined }) }));
vi.mock("@shared/shadcn/ui/sonner", () => ({ toast: { success: () => undefined, error: () => undefined } }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | undefined;
let shown: FakePlugin | undefined;

const settle = async () => {
    for (let i = 0; i < 20; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const show = async (plugin: FakePlugin, path = "/") => {
    window.history.replaceState(null, "", path);
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    shown = plugin;
    await act(async () => root!.render(<App plugin={plugin} />));
    await settle();
};
const find = <T extends HTMLElement = HTMLElement>(id: string) => document.querySelector<T>(`[data-testid="${id}"]`);
const said = (id: string) => (find(id)?.textContent ?? "").replace(/\s+/g, " ").trim();
const cards = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="app-card"]'), (el) => el.dataset.app);
const press = async (el: Element | null | undefined) => {
    expect(el).toBeTruthy();
    await act(async () => { (el as HTMLElement).click(); });
    await settle();
};

const store = (user = "alice") => new FakePlugin(user).lists(card("todo", "To do", { added: 2 }), card("chat", "Chat"), card("tokens", "Wallet", { pre_added: true }));

beforeEach(() => {
    document.body.innerHTML = "";
    window.scrollTo = () => undefined;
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
    // data): an app added in the dock or on another device would show as not added until the page is loaded again.
    it("shows on the open page of an app with no press and nothing called: an add made elsewhere, and somebody's review", async () => {
        const plugin = store();
        await show(plugin, "/app/todo");
        expect(said("add-app")).toBe("Add app");
        expect(said("page-added")).toContain("Added by 2");
        const opened = plugin.opened.length;
        await act(async () => plugin.addedElsewhere("todo"));
        await settle();
        expect(find("in-dock")).not.toBeNull();
        expect(find("add-app")).toBeNull();
        expect(said("page-added")).toContain("Added by 3");
        await act(async () => plugin.reviewed("todo", { account: "bob", name: "", stars: 4, time: 1796947200, text: "Does what it says." }));
        await settle();
        expect(said("rating-average")).toBe("4.0");
        expect(said("reviews")).toContain("Does what it says.");
        // The page asked nothing for any of it: no call, and no query opened.
        expect(plugin.calls).toEqual([]);
        expect(plugin.opened.length).toBe(opened);
    });

    // THE FAULT THIS CATCHES: the list drawn from what a command returned or from a copy made when the page opened
    // (`cards` kept in state and never replaced): a card's count would stay as it was first read.
    it("shows on the open front page: the count of a card after the account's own add made elsewhere", async () => {
        const plugin = store();
        await show(plugin);
        expect(cards()).toEqual(["chat", "todo", "tokens"]);
        expect(document.querySelector('[data-testid="app-card"][data-app="todo"]')?.textContent).toContain("Added by 2");
        await act(async () => plugin.addedElsewhere("todo"));
        await settle();
        expect(document.querySelector('[data-testid="app-card"][data-app="todo"]')?.textContent).toContain("Added by 3");
        expect(plugin.calls).toEqual([]);
    });
});

describe("what the page asks", () => {
    // THE FAULT THIS CATCHES: a read by a call left in the page (`plugin.call("app")` after a command, or on the
    // plugin's `changed`): the walk's count of reads would not be zero, and the page would ask twice for what the
    // plugin already says.
    it("sends Add as its one call, and shows what it did from the live answer", async () => {
        const plugin = store();
        await show(plugin, "/app/chat");
        await press(find("add-app"));
        expect(find("in-dock")).not.toBeNull();
        expect(said("page-added")).toContain("Added by 1");
        expect(plugin.calls).toEqual([{ method: "add", args: { account: "chat" } }]);
        await press(find("remove-app"));
        expect(said("add-app")).toBe("Add app");
        expect(plugin.calls.map((call) => call.method)).toEqual(["add", "remove"]);
    });

    // THE FAULT THIS CATCHES: "Show more" not asking for more (`cardsShown` not in the query's variables), or
    // dropping the cards shown while the larger answer is on its way (the list would blink empty).
    it("shows 24 cards, and 24 more of the same query at each Show more, never by a call", async () => {
        const plugin = new FakePlugin("alice");
        for (let i = 0; i < 30; i++) plugin.lists(card(`app${String(i).padStart(2, "0")}`, `App ${String(i).padStart(2, "0")}`));
        await show(plugin);
        expect(cards()).toHaveLength(24);
        // (The larger answer is on its way: the cards shown are still shown.)
        plugin.hold = true;
        await press(find("more"));
        expect(cards()).toHaveLength(24);
        expect(document.body.textContent).not.toContain("Reading the apps");
        plugin.hold = false;
        await act(async () => plugin.tell());
        await settle();
        expect(cards()).toHaveLength(30);
        expect(find("more")).toBeNull();
        expect(plugin.asked("apps").map((query) => query.variables.first)).toEqual([24, 48]);
        expect(plugin.calls).toEqual([]);
    });

    // THE FAULT THIS CATCHES: the cards taken away while the list of another category is on its way (the cards kept
    // only for the list they are of): the page would blink "Reading the apps…" at every press of a category, and a
    // walk that waits for a card to go would look at an empty page.
    it("keeps the cards shown until the list of another category has come", async () => {
        const plugin = store().lists(card("ledger", "Ledger", { category: "money" }));
        await show(plugin);
        expect(cards()).toEqual(["chat", "ledger", "todo", "tokens"]);
        plugin.hold = true;
        await press(document.querySelector('[data-category="money"]'));
        expect(cards()).toEqual(["chat", "ledger", "todo", "tokens"]);
        expect(document.body.textContent).not.toContain("Reading the apps");
        plugin.hold = false;
        await act(async () => plugin.tell());
        await settle();
        expect(cards()).toEqual(["ledger"]);
        expect(plugin.calls).toEqual([]);
    });

    // THE FAULT THIS CATCHES: a timer that reads (a retry loop, a refresh on an interval): queries opened, or
    // calls made, because time passed.
    it("asks nothing because time passes", async () => {
        vi.useFakeTimers();
        const tick = async () => {
            for (let i = 0; i < 20; i++) await act(async () => { await vi.advanceTimersByTimeAsync(1); });
        };
        const plugin = store();
        window.history.replaceState(null, "", "/app/todo");
        const host = document.createElement("div");
        document.body.append(host);
        root = createRoot(host);
        shown = plugin;
        await act(async () => root!.render(<App plugin={plugin} />));
        await tick();
        expect(said("add-app")).toBe("Add app");
        const opened = plugin.opened.length;
        // (Ten minutes: longer than a query nobody watches lingers, and nothing is opened or called.)
        await act(async () => { await vi.advanceTimersByTimeAsync(10 * 60 * 1000); });
        await tick();
        expect(plugin.opened.length).toBe(opened);
        expect(plugin.calls).toEqual([]);
        // (And what is told meanwhile is still shown: the queries are open, not asleep.)
        await act(async () => plugin.addedElsewhere("todo"));
        await tick();
        expect(find("in-dock")).not.toBeNull();
    });
});

describe("when it cannot be had", () => {
    // THE FAULT THIS CATCHES: app.tsx waiting for the plugin to say who is signed in before it opens a query (the
    // old `if (!ready) return`): with a plugin that cannot be started the page would say "Reading the apps…" for
    // ever, with nothing to press.
    it("says why the plugin could not be started and offers Try again; one press, once it can be, shows the store", async () => {
        const plugin = store();
        plugin.unreachable = "the client plugin of appstore could not be loaded: 503";
        await show(plugin);
        expect(said("front-error")).toContain("The apps could not be read: the client plugin of appstore could not be loaded: 503");
        const again = find("front-error")?.querySelector('[data-testid="try-again"]');
        expect(again?.textContent).toBe("Try again");
        expect(document.body.textContent).not.toContain("Reading the apps");
        // Nothing tries by itself.
        const opened = plugin.opened.length;
        await settle();
        expect(plugin.opened.length).toBe(opened);
        plugin.unreachable = undefined;
        await press(again);
        expect(find("front-error")).toBeNull();
        expect(cards()).toEqual(["chat", "todo", "tokens"]);
        expect(plugin.calls).toEqual([]);
    });

    // THE FAULT THIS CATCHES: the failure's "Try again" not wired to the page's query (`onRetry` not handed on):
    // the reason would be shown with nothing to press, or a button that does nothing.
    it("says why an app's page could not be read, and its Try again opens the query anew", async () => {
        const plugin = store();
        plugin.failing.app = "the app store refused: the node is not answering";
        await show(plugin, "/app/todo");
        expect(said("page-error")).toContain("This app could not be read: the app store refused: the node is not answering");
        const opened = plugin.asked("app").length;
        delete plugin.failing.app;
        // (Nothing tries by itself.)
        await settle();
        expect(plugin.asked("app").length).toBe(opened);
        expect(said("page-error")).toContain("could not be read");
        await press(find("page-error")?.querySelector('[data-testid="try-again"]'));
        expect(plugin.asked("app").length).toBeGreaterThan(opened);
        expect(find("page-error")).toBeNull();
        expect(said("add-app")).toBe("Add app");
        expect(plugin.calls).toEqual([]);
    });
});

describe("an answer that names another account", () => {
    // THE FAULT THIS CATCHES: lib/live.ts showing whatever answer comes (the check of `user` taken out): after
    // another account signed in at the same client, the page would show the account before's "In your dock".
    it("is shown to nobody", async () => {
        const plugin = store();
        plugin.mine.add("todo");
        plugin.answersAs = "mallory";
        await show(plugin, "/app/todo");
        expect(find("in-dock")).toBeNull();
        expect(find("app-page")).toBeNull();
        expect(document.body.textContent).toContain("Reading");
        // The plugin's answer for who is signed in: shown.
        plugin.answersAs = undefined;
        await act(async () => plugin.tell());
        await settle();
        expect(find("in-dock")).not.toBeNull();
    });
});

describe("a visitor", () => {
    // THE FAULT THIS CATCHES: something opened for a visitor that the front page does not show (an app's page, its
    // reviews, the account's apps warmed for nobody).
    it("is shown the catalogue from the three queries of the front page, and nothing else is opened", async () => {
        const plugin = store("");
        plugin.featured = ["todo"];
        await show(plugin);
        expect(cards()).toEqual(["chat", "todo", "tokens"]);
        expect(find("header-sign-in")).not.toBeNull();
        expect([...new Set(plugin.opened.map((query) => query.name))].sort()).toEqual(["apps", "categories", "featured"]);
        expect(plugin.opened).toHaveLength(3);
        expect(plugin.calls).toEqual([]);
    });
});
