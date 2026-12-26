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

describe("an app the store does not list (gofractally/psibase#3172)", () => {
    const card = (app: string) => document.querySelector(`[data-testid="app-card"][data-app="${app}"]`);
    /** Where the page is, the line that names an app the store does not list (null: none), and the cards shown. */
    const now = () => ({ at: window.location.pathname, line: find("not-in-store") ? said("not-in-store") : null, cards: cards() });
    const FRONT = ["chat", "todo", "tokens"];
    /** Why an app's page could not be read, as the page says it ("": it says no such thing). */
    const why = () => (find("page-error")?.querySelector("span")?.textContent ?? "").replace(/\s+/g, " ").trim();

    // THE FAULTS THIS CATCHES: the page of such an app left as a dead end (one sentence and nothing to use: the
    // dock opens the store where it was, so a person came back to it at every opening); the address left saying
    // the app's page; a step of the history added and not replaced (Back would come to the dead end again); the
    // line not naming what was asked for, or naming it in an element of its own.
    it("has no page: the front page is shown at its own address, one line names the account, and no step is added", async () => {
        const steps = window.history.length;
        await show(store(), "/app/minewasm");
        expect(window.location.pathname).toBe("/");
        expect(window.history.length).toBe(steps);
        expect(cards()).toEqual(FRONT);
        expect(find("not-in-store")?.textContent).toBe("minewasm is not in the store.");
        expect(find("not-in-store")?.childElementCount).toBe(0);
    });

    // THE FAULT THIS CATCHES: the terms' page of such an app left out (`route.terms` asked first).
    it("has no page of terms either", async () => {
        await show(store(), "/app/minewasm/terms");
        expect(now()).toEqual({ at: "/", line: "minewasm is not in the store.", cards: FRONT });
    });

    // THE FAULT THIS CATCHES: only the first answer looked at: an app that leaves the store while its page is open
    // would leave the person on a page that reads "Reading…" for ever.
    it("that leaves the store while its page is open: the front page, and the line", async () => {
        const plugin = store();
        await show(plugin, "/app/todo");
        expect(said("add-app")).toBe("Add app");
        plugin.cards = plugin.cards.filter((one) => one.account !== "todo");
        await act(async () => plugin.tell());
        await settle();
        expect(now()).toEqual({ at: "/", line: "todo is not in the store.", cards: ["chat", "tokens"] });
    });

    // THE FAULTS THIS CATCHES: the line kept once said: it would stand over the page of an app that is there, or
    // over the list again after the person had gone to such an app and come back.
    it("is said until the person opens an app's page, and not again after", async () => {
        await show(store(), "/app/minewasm");
        expect(find("not-in-store")).not.toBeNull();
        await press(card("chat"));
        expect(now()).toEqual({ at: "/app/chat", line: null, cards: [] });
        await press(find("back"));
        expect(now()).toEqual({ at: "/", line: null, cards: FRONT });
    });

    // THE FAULT THIS CATCHES: the answer about ONE app read as the answer about the NEXT (the last answer kept
    // while the next is on its way): after an app the store does not list, an app that IS listed would be said
    // not to be, and the person taken off its page.
    it("is not what the answer about another app says: a listed app opened next is shown, while its answer is on its way and after", async () => {
        const plugin = store();
        await show(plugin, "/app/minewasm");
        expect(now().line).toBe("minewasm is not in the store.");
        plugin.hold = true;
        await press(card("chat"));
        expect({ ...now(), reading: document.body.textContent?.includes("Reading") }).toEqual({ at: "/app/chat", line: null, cards: [], reading: true });
        plugin.hold = false;
        await act(async () => plugin.tell());
        await settle();
        expect({ ...now(), page: said("add-app") }).toEqual({ at: "/app/chat", line: null, cards: [], page: "Add app" });
    });

    // THE FAULT THIS CATCHES: the same, between two apps the store does not list: the second named before the
    // store had answered about it, or the line left naming the first.
    it("names the app asked for last: a second unlisted app is named once the store has answered about it", async () => {
        const plugin = store();
        await show(plugin, "/app/minewasm");
        plugin.hold = true;
        // (Asked for by its address: a link, or Back and Forward.)
        await act(async () => {
            window.history.pushState(null, "", "/app/oldgame");
            window.dispatchEvent(new PopStateEvent("popstate"));
        });
        await settle();
        expect({ ...now(), reading: document.body.textContent?.includes("Reading") }).toEqual({ at: "/app/oldgame", line: null, cards: [], reading: true });
        plugin.hold = false;
        await act(async () => plugin.tell());
        await settle();
        expect(now()).toEqual({ at: "/", line: "oldgame is not in the store.", cards: FRONT });
    });

    // THE FAULT THIS CATCHES: a read the store REFUSED taken for "not listed" (the answer's `app: null` read
    // without its error): an app that is in the store would be said not to be, and the person taken off its page.
    it("is not what a refused read says: the person stays at the app's page, with the reason", async () => {
        const plugin = store();
        plugin.failing.app = "the app store refused: the node is not answering";
        await show(plugin, "/app/todo");
        expect({ ...now(), why: why() }).toEqual({ at: "/app/todo", line: null, cards: [], why: "This app could not be read: the app store refused: the node is not answering" });
    });

    // THE FAULT THIS CATCHES: a read that FAILED taken for "not listed" (a plugin that could not be started): every
    // app's page would turn into the front page, which then could not be read either.
    it("is not what a read that failed says", async () => {
        const plugin = store();
        plugin.unreachable = "the client plugin of appstore could not be loaded: 503";
        await show(plugin, "/app/todo");
        expect({ ...now(), why: why() }).toEqual({ at: "/app/todo", line: null, cards: [], why: "This app could not be read: the client plugin of appstore could not be loaded: 503" });
    });

    // THE FAULT THIS CATCHES: "no answer yet" taken for "not listed": every app's page would turn into the front
    // page before the store had said anything.
    it("is not what an answer still on its way says", async () => {
        const plugin = store();
        plugin.hold = true;
        await show(plugin, "/app/todo");
        expect({ ...now(), reading: document.body.textContent?.includes("Reading") }).toEqual({ at: "/app/todo", line: null, cards: [], reading: true });
    });

    // THE FAULT THIS CATCHES: the line drawn from whatever text the address carries (a link is something a stranger
    // can hand a person): text taken from the address unread by `routeOf`, or drawn as markup, would let a link put
    // words or an element of its maker's on the store's page.
    it("is named only by an account's name: an address that carries anything else is the front page, with no line and nothing of it drawn", async () => {
        const plugin = store();
        const tried = ["/app/%3Cimg%20id%3D%22planted%22%3E", "/app/free%20psi%20at%20evil.example", "/app/Todo", "/app/a.b", `/app/${"a".repeat(25)}`];
        const seen = [];
        for (const address of tried) {
            await show(plugin, address);
            seen.push({ address, line: now().line, planted: !!document.getElementById("planted"), words: !!document.body.textContent?.includes("evil.example"), cards: cards(), asked: plugin.asked("app").length });
            await act(async () => root?.unmount());
            root = undefined;
            document.body.innerHTML = "";
        }
        expect(seen).toEqual(tried.map((address) => ({ address, line: null, planted: false, words: false, cards: FRONT, asked: 0 })));
    });
});

// The downloaded files stop at the public release reader. No application
// script, markdown link or external repository is ever opened automatically.
const developerCid = "bafybei" + "a".repeat(52);
const historicCid = "bafybei" + "c".repeat(51) + "a";
vi.mock("../../../PsiDE/ide/store-read.mjs", () => ({
    readDeveloper: async (_network: string, account: string, revision?: string) => {
        if (account !== "todo") throw Error("Unexpected account");
        const data = new TextEncoder();
        const docs = revision === historicCid ? "Previous release" : "## Getting started\n\n**Welcome** <img src=x onerror=alert(1)>";
        return {
            cid: revision || developerCid,
            latest: developerCid,
            history: [{ version: historicCid, label: "January", source: "appstore" }],
            files: new Map([
                ["source/README.md", data.encode(docs)],
                ["source/main.ts", data.encode('throw Error("must never run")')],
                ["schema/actions.json", data.encode('{"action":"example"}')],
                ["schema/client-api.json", data.encode(JSON.stringify({methods: [
                    {interface: "todo", name: "addTask", args:[{name:"title",type:"String"}], result: "Receipt", description: "Add a task."},
                    {interface: "todo", name: "removeTask", args:[], result: "()", description: "Remove a task."},
                ],types:[{name:"Receipt",signature:"{ task: u32 }"}]}))],
                ["appstore/developer.json", data.encode(JSON.stringify({ format: 1, repository: { commit: "a".repeat(40) } }))],
            ]),
        };
    },
}));

describe("Developer tab", () => {
    it("pins the selected revision, treats source as text and leaves the live listing unchanged", async () => {
        const plugin = new FakePlugin("alice").lists(card("todo", "To do", { icon: "/listing/todo/icon?v=" + developerCid }));
        await show(plugin, "/app/todo");
        expect(find("developer-panel")).toBeNull();
        await press(document.getElementById("app-tab-1"));
        await settle();
        const link = () => new URL(find<HTMLAnchorElement>("open-pside")!.href);
        expect(link().hostname.split(".")[0]).toBe("pside");
        expect(link().searchParams.get("explore")).toBe("todo");
        expect(link().searchParams.get("revision")).toBe(developerCid);
        expect(find("developer-panel")?.querySelector("article strong")?.textContent).toBe("Welcome");
        expect(said("developer-panel")).toContain("<img src=x onerror=alert(1)>");
        expect(find("developer-panel")?.querySelector("img")).toBeNull();
        await press(find("dev-1"));
        expect(said("developer-panel")).toContain("addTask");
        expect(said("developer-panel")).toContain("title");
        expect(said("developer-panel")).toContain("Add a task.");
        expect(said("developer-panel")).toContain("Raw schemas");
        await press(find("dev-3"));
        expect(said("developer-panel")).toContain("a".repeat(40));
        expect(said("developer-panel")).toContain("main.ts");
        await press(find("dev-2"));
        await press(find("release-1"));
        await settle();
        expect(link().searchParams.get("revision")).toBe(historicCid);
        expect(said("developer-panel")).toContain("Previous release");
        await press(document.getElementById("app-tab-0"));
        expect(find("developer-panel")).toBeNull();
        expect(said("add-app")).toBe("Add app");
        expect(plugin.calls).toEqual([]);
    });
});
