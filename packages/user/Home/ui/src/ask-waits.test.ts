import { describe, expect, it } from "vitest";

import { isNetworksOwn, mayFrame } from "./arrive";
import { askWaits } from "./ask-waits";

type Request = { app: string; askerApp: string; request: string; channel: string };
type Standing = { there: boolean; producers: boolean };
/** An asking on its way: the test lands it, with the answer or with none (it could not be asked). */
type Flight<A> = { app: string; landed: boolean; land: (said: { answer: A } | undefined) => Promise<void> };

/** Where an account stands: the producers speak for it; or somebody else made it. */
const OURS: Standing = { there: true, producers: true };
const SOMEBODYS: Standing = { there: true, producers: false };

/** What waited for an answer has run: turns of the promise queue, and no clock. */
const turns = async () => {
    for (let turn = 0; turn < 12; turn++) await Promise.resolve();
};

/**
 * A SMALL DOCK: what main.ts keeps, as plain records, read by the real rules of arrive.ts. alice has `shop` in front
 * and `forum` installed too. `accounts` and `tokens` are in nobody's list, and no page of either was opened: the dock
 * has asked neither the store nor the chain about them. The store and the chain answer when the test says.
 */
const dock = () => {
    const d = {
        who: "alice" as string | null,
        inUse: "alice" as string | undefined,
        roleLeft: false,
        front: "shop" as string | undefined,
        frames: new Map<string, object>([["shop", { of: "shop" }]]),
        installed: new Set(["shop", "forum"]),
        blocked: new Set<string>(),
        /** An approval page, or a send in a role, is up. */
        windowUp: false,
        /** What the store has named to the dock, and what it was asked about by name. */
        named: new Set<string>(),
        storeAsked: new Set<string>(),
        offered: new Set<string>(),
        standings: new Map<string, Standing>(),
        askedAt: new Map<string, number>(),
        clock: 100_000,
        /** A keeper that keeps nothing of the store's answer (a fault elsewhere). */
        forgets: false,
        /** The askings, in the order they were put; and each on its way. */
        put: [] as string[],
        store: [] as Flight<boolean>[],
        chain: [] as Flight<Standing>[],
        /** What the dock did for the person and said to the supervisor, in order. */
        did: [] as string[],
    };
    const flight = <A>(into: Flight<A>[], app: string) =>
        new Promise<{ answer: A } | undefined>((go) => {
            const mine: Flight<A> = {
                app,
                landed: false,
                land: (said) => {
                    mine.landed = true;
                    go(said);
                    return turns();
                },
            };
            into.push(mine);
        });
    const mayShow = (app: string) => mayFrame({ app, inDock: d.installed.has(app), networksOwn: isNetworksOwn({ listed: d.installed.has(app) || d.named.has(app), offered: d.offered.has(app), standing: d.standings.get(app) }) });
    const asks = askWaits<Request, boolean, Standing>({
        state: () => ({
            asking: d.windowUp,
            active: d.front,
            loaded: (app) => d.frames.has(app),
            mayShow,
            mayAsk: (app) => !d.blocked.has(app),
            last: (app) => d.askedAt.get(app),
            at: d.clock,
            listRead: true,
            account: () => true,
            storeNamed: (app) => d.named.has(app),
            storeAsked: (app) => d.storeAsked.has(app),
            storeAsking: (app) => d.store.some((on) => on.app === app && !on.landed),
            offered: (app) => d.offered.has(app),
            standing: (app) => d.standings.get(app),
        }),
        where: (asked) => ({ who: d.who, inUse: d.inUse, frame: d.frames.get(asked.askerApp), front: d.front, roleLeft: d.roleLeft }),
        askStore: (app) => (d.put.push(`store ${app}`), flight(d.store, app)),
        keepStore: (app, lists) => {
            if (d.forgets) return;
            d.storeAsked.add(app);
            if (lists) d.named.add(app);
        },
        askChain: (app) => (d.put.push(`chain ${app}`), flight(d.chain, app)),
        keepChain: (app, standing) => void d.standings.set(app, standing),
        show: (asked) => {
            d.windowUp = true;
            d.did.push(`show ${asked.app}`);
        },
        refused: (asked, why) => void d.did.push(`bar ${why} ${asked.app}`),
        offer: (askerApp) => void d.did.push(`offer ${askerApp}`),
        noted: (askerApp, at) => void d.askedAt.set(askerApp, at),
        undecided: (asked) => void d.did.push(`undecided ${asked.request}`),
        draw: () => void d.did.push("draw"),
    });
    return { d, asks };
};
/** shop's page needs the answer of `app`: the supervisor's word. */
const req = (app = "accounts", request = "r1"): Request => ({ app, askerApp: "shop", request, channel: "c1" });

describe("an approval of one of the network's own accounts, no page of which was opened yet (gofractally/psibase#3417)", () => {
    it("THE STORE IS ASKED, THEN THE CHAIN, and with the answers the owning app's page goes up: no page had to be opened first", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        // (While it waits: neither shown nor answered. The supervisor holds the call as it does while a page is up.)
        expect(d.did).toEqual([]);
        await d.store[0]!.land({ answer: false });
        expect(d.put).toEqual(["store accounts", "chain accounts"]);
        await d.chain[0]!.land({ answer: OURS });
        expect(d.did).toEqual(["show accounts"]);
    });
    it("somebody else made the account (the producers do not speak for it): the dock's bar, and the call is answered; the chain's word is kept", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land({ answer: false });
        await d.chain[0]!.land({ answer: SOMEBODYS });
        expect(d.did).toEqual(["bar not-installed accounts", "draw", "undecided r1"]);
        // (Asked about once: its next request is ruled on at once.)
        asks.take(req("accounts", "r2"));
        expect(d.put).toEqual(["store accounts", "chain accounts"]);
    });
    it("THE STORE LISTS IT and the dock's menu does not offer it: the bar, and THE CHAIN IS NOT ASKED, whoever speaks for it", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land({ answer: true });
        expect(d.put).toEqual(["store accounts"]);
        expect(d.did).toEqual(["bar not-installed accounts", "draw", "undecided r1"]);
    });
});

describe("one request waits at a time", () => {
    it("the same request said again while it waits is the waiting one's: nothing is asked twice and nothing refused", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        expect(d.did).toEqual([]);
    });
    it("another request meanwhile, for a page that may be framed: busy, as if a window were up", () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        asks.take(req("forum", "r2"));
        expect(d.did).toEqual(["undecided r2"]);
    });
    it("another request meanwhile, for another account not asked about: refused silently, and NOTHING IS ASKED for it", () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        asks.take(req("tokens", "r2"));
        expect(d.put).toEqual(["store accounts"]);
        expect(d.did).toEqual(["undecided r2"]);
    });
    it("at most the two questions for one request, whatever is kept of the answers: then nothing is concluded", async () => {
        const { d, asks } = dock();
        d.forgets = true;
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land({ answer: false });
        await d.store[1]!.land({ answer: false });
        expect(d.did).toEqual(["bar unchecked accounts", "draw", "undecided r1"]);
    });
});

describe("the dock could not ask: nothing is concluded and nothing kept", () => {
    it("THE STORE could not be asked: the bar that says only that; the app's next request asks anew", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land(undefined);
        expect(d.did).toEqual(["bar unchecked accounts", "draw", "undecided r1"]);
        asks.take(req("accounts", "r2"));
        expect(d.put).toEqual(["store accounts", "store accounts"]);
    });
    it("THE CHAIN could not be asked: the same bar, and not 'is not one of your apps'", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land({ answer: false });
        await d.chain[0]!.land(undefined);
        expect(d.did).toEqual(["bar unchecked accounts", "draw", "undecided r1"]);
    });
});

describe("the answer comes and the person is no longer there: the call is answered, and nothing is raised over where they went", () => {
    it("a role was entered when the store's answer comes: the chain is not asked and no time is kept; the store's word is kept all the same", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        d.inUse = "carol";
        await d.store[0]!.land({ answer: false });
        expect(d.put).toEqual(["store accounts"]);
        expect(d.askedAt.has("shop")).toBe(false);
        expect(d.did).toEqual(["undecided r1"]);
        expect(d.storeAsked.has("accounts")).toBe(true);
    });
    it.each([
        ["another app is in front", (d: ReturnType<typeof dock>["d"]) => void (d.front = "forum")],
        ["a role was entered", (d: ReturnType<typeof dock>["d"]) => void (d.inUse = "carol")],
        ["a role was left and they were not told yet", (d: ReturnType<typeof dock>["d"]) => void (d.roleLeft = true)],
        ["the app's frame was made anew", (d: ReturnType<typeof dock>["d"]) => void d.frames.set("shop", { of: "shop" })],
    ])("%s when the chain's answer comes: no page goes up, though it now may, and no time is kept", async (_how, gone) => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land({ answer: false });
        gone(d);
        await d.chain[0]!.land({ answer: OURS });
        expect({ did: d.did, at: d.askedAt.get("shop") }).toEqual({ did: ["undecided r1"], at: undefined });
    });
    it("ANOTHER ACCOUNT, OR NOBODY, when the answer comes: it is kept for nobody, nothing is said, and nobody waits", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        d.who = "bob";
        await d.store[0]!.land({ answer: false });
        expect(d.storeAsked.has("accounts")).toBe(false);
        expect(d.did).toEqual([]);
        // (Nobody waits: the next request is ruled on as any.)
        asks.take(req("forum", "r2"));
        expect(d.did).toEqual(["show forum"]);
    });
    it("the dock starts as another account (`clear`): nobody waits, and the late answer is kept nowhere and asks nothing more", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        asks.clear();
        await d.store[0]!.land({ answer: false });
        expect({ did: d.did, kept: [...d.storeAsked], put: d.put }).toEqual({ did: [], kept: [], put: ["store accounts"] });
    });
});

describe("the owning app's plugin says the request is decided while it waits (`dock-dismiss`)", () => {
    it("NOBODY WAITS: the page of a request that is over does not go up when the answer comes, and nothing is said", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land({ answer: false });
        asks.dismissed("accounts", "r1");
        await d.chain[0]!.land({ answer: OURS });
        expect(d.did).toEqual([]);
    });
    it("another request's, or another app's: the waiting one waits on", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land({ answer: false });
        asks.dismissed("accounts", "r9");
        asks.dismissed("forum", "r1");
        await d.chain[0]!.land({ answer: OURS });
        expect(d.did).toEqual(["show accounts"]);
    });
});

describe("a request that waited counts for the offer to block WHEN IT ENDS, whichever way", () => {
    it("a page that names one account after another: the second that ends under two seconds after the first brings the offer", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        await d.store[0]!.land({ answer: false });
        d.clock = 100_400;
        await d.chain[0]!.land({ answer: SOMEBODYS });
        // (Refused, and its time is kept all the same: the dock asked the network for it.)
        expect(d.askedAt.get("shop")).toBe(100_400);
        d.clock = 100_500;
        asks.take(req("tokens", "r2"));
        // (No time is kept when it comes.)
        expect(d.askedAt.get("shop")).toBe(100_400);
        await d.store[1]!.land({ answer: false });
        d.clock = 102_399;
        await d.chain[1]!.land({ answer: SOMEBODYS });
        expect(d.did.slice(3)).toEqual(["offer shop", "bar not-installed tokens", "draw", "undecided r2"]);
    });
    it("the asker was blocked meanwhile: the call is answered, nothing is said and no time kept", async () => {
        const { d, asks } = dock();
        asks.take(req());
        expect(d.put).toEqual(["store accounts"]);
        d.blocked.add("shop");
        await d.store[0]!.land({ answer: false });
        expect({ did: d.did, at: d.askedAt.get("shop") }).toEqual({ did: ["undecided r1"], at: undefined });
    });
});

describe("a request that need not wait is ruled on at once, as it always was", () => {
    it("the owning app is installed: its page goes up, and the time is kept", () => {
        const { d, asks } = dock();
        asks.take(req("forum"));
        expect(d.did).toEqual(["show forum"]);
        expect(d.askedAt.get("shop")).toBe(100_000);
    });
    it("a window is up: busy; its time is kept, and asked again at once the block is offered", () => {
        const { d, asks } = dock();
        d.windowUp = true;
        d.askedAt.set("shop", d.clock - 5);
        asks.take(req("forum"));
        expect(d.did).toEqual(["offer shop", "draw", "undecided r1"]);
        expect(d.askedAt.get("shop")).toBe(100_000);
    });
    it("an app the store lists that the account has not added: the bar; nothing is offered and no time kept", () => {
        const { d, asks } = dock();
        d.named.add("tokens");
        d.askedAt.set("shop", d.clock - 5);
        asks.take(req("tokens"));
        expect(d.did).toEqual(["bar not-installed tokens", "draw", "undecided r1"]);
        expect(d.askedAt.get("shop")).toBe(d.clock - 5);
    });
    it("the asker is not in front: refused silently", () => {
        const { d, asks } = dock();
        d.front = "forum";
        asks.take(req("forum"));
        expect(d.did).toEqual(["undecided r1"]);
    });
    it("the account blocked the asker's requests: answered, nothing shown, no time kept", () => {
        const { d, asks } = dock();
        d.blocked.add("shop");
        asks.take(req("forum"));
        expect(d.did).toEqual(["undecided r1"]);
        expect(d.askedAt.has("shop")).toBe(false);
    });
});
