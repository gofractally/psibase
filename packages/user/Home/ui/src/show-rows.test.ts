import fs from "fs";
import path from "path";
import { describe, expect, it } from "vitest";

import { fromHex } from "../../../../../external/psio/js/src/index";
import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { showOf } from "../../../../shared-ui/lib/show-record.ts";
import { ASK_AGAIN_MS, type AskedOf, isNetworksOwn, mayFrame } from "./arrive";
import { gridList } from "./grid";
import { OWNED_AUTH, SHARED_AUTH, menuOffers } from "./roles-hooks";
import {
    type FrameDid,
    type Knows,
    MOST_ROWS,
    ROW_FRAME,
    type RowRead,
    type ShowCame,
    type ShowRows,
    allGone,
    bringsToSight,
    frameHeight,
    frameLoaded,
    frameSaid,
    framesOf,
    knowsOf,
    noRows,
    pageFailed,
    pageGone,
    pageGreeted,
    pictureOf,
    rowPressed,
    rowsRead,
    ruledAgain,
    showCame,
    showOver,
    showPath,
    showWaits,
    waitOver,
} from "./show-rows";
import { askPage, slotMade } from "./slot";
import { STORE_APP } from "./store";

// (`proposals` is an app that keeps other apps' actions for later: its page 1 is the one that asks. `accounts` and
// `tokens` are apps Home may frame. `symbol` is an app that does not say what its stored actions are. `profiles` is
// one Home may not frame; of `shop` a question is still open.)
/** What Home knows, said outright: it may frame `may`; of `open` a question is still open; it may frame no other. */
const knows =
    (may: string[], open: string[] = []) =>
    (app: string): Knows =>
        may.includes(app) ? "may" : open.includes(app) ? "not-known" : "may-not";
const row = (ticket: number, app: string, says = true): RowRead => ({ ticket: BigInt(ticket), app, says });
const show = (rows: RowRead[], over: Partial<ShowCame> = {}): ShowCame => ({ page: 1, app: "proposals", channel: "proposals:1:main", rows, ...over });
/** Things as they are when a show is drawn: Home's clock says `at`, and the page that asked is in front. */
const now = (at: number, over: Partial<{ knows: (app: string) => Knows; inFront: boolean }> = {}) => ({ knows: knows(["accounts", "tokens"], ["shop"]), at, inFront: true, ...over });
const T = 100_000;
/** A page's open rows: each one's ticket and what its page is. */
const openOf = (state: ShowRows, page = 1) => (state.pages.find((one) => one.page === page)?.rows ?? []).flatMap((one) => (one.open ? [[Number(one.ticket), one.open.at]] : []));
/** The frames there are: under which page, whose page, for which ticket. */
const framed = (state: ShowRows) => framesOf(state).map((frame) => [frame.page, frame.app, Number(frame.ticket)]);
/** What each app's listing calls it. (`Accounts` says no more than the account does: Home names that app `@accounts` alone.) */
const NAMES: Record<string, string> = { accounts: "Accounts", tokens: "Wallet", symbol: "Symbols" };
const named = (app: string) => NAMES[app] ?? "";
const lines = (state: ShowRows, page = 1) => pictureOf(state, page, named).map((one) => one.line);
/** Two rows that open, on page 1. */
const two = () => showCame(noRows(), show([row(1, "accounts"), row(2, "tokens")]), now(T));

describe("ONE ROW OPEN AT A TIME, and by the person's press (rowPressed)", () => {
    it("row 1 pressed, then row 2: ONE row is open, row 2, and ONE frame is there, row 2's", () => {
        const state = rowPressed(rowPressed(two(), 1, 1n), 1, 2n);
        expect([openOf(state), framed(state)]).toEqual([[[2, "waiting"]], [[1, "tokens", 2]]]);
    });

    it("the open row pressed: it is closed, and no frame is there", () => {
        const state = rowPressed(rowPressed(two(), 1, 1n), 1, 1n);
        expect([openOf(state), framed(state)]).toEqual([[], []]);
    });

    it("EACH OPENING IS A LOAD OF ITS OWN: a row closed and opened again has another load, and so has the next row opened", () => {
        const first = rowPressed(two(), 1, 1n);
        const again = rowPressed(rowPressed(first, 1, 1n), 1, 1n);
        const other = rowPressed(again, 1, 2n);
        expect([framesOf(first), framesOf(again), framesOf(other)].map((frames) => frames.map((frame) => frame.load))).toEqual([[1], [2], [3]]);
    });

    it("a press for a page that has no rows, or for a ticket the page does not have, changes nothing", () => {
        const state = two();
        expect([rowPressed(state, 2, 1n), rowPressed(state, 1, 9n)].map((after) => [openOf(after), openOf(after, 2), framed(after)])).toEqual([
            [[], [], []],
            [[], [], []],
        ]);
    });
});

describe("A FRAME ONLY FOR AN APP HOME MAY FRAME, which says what its stored actions are", () => {
    it("a row whose owner Home may not frame, one of whose owner a question is still open, one that does not say, one Home cannot name: each pressed, none is open and no frame is there", () => {
        let state = showCame(noRows(), show([row(1, "profiles"), row(2, "shop"), row(3, "symbol", false), row(4, "")]), now(T));
        for (const ticket of [1n, 2n, 3n, 4n]) state = rowPressed(state, 1, ticket);
        expect([openOf(state), framed(state)]).toEqual([[], []]);
    });

    it("a list of one such row is not open from the start", () => {
        const lists = [row(1, "profiles"), row(2, "shop"), row(3, "symbol", false), row(4, "")].map((one) => showCame(noRows(), show([one]), now(T)));
        expect(lists.map((state) => [openOf(state), framed(state)])).toEqual(lists.map(() => [[], []]));
    });
});

describe("A LIST OF ONE IS OPEN FROM THE START, unless its app showed a moment ago or its page is not in front (showCame)", () => {
    it("a list of one that opens is open from the start, its page waiting; a list of two that open has none open", () => {
        const one = showCame(noRows(), show([row(1, "accounts")]), now(T));
        expect([openOf(one), framed(one), openOf(two()), framed(two())]).toEqual([[[1, "waiting"]], [[1, "accounts", 1]], [], []]);
    });

    it("NOT WHERE THE PAGE THAT ASKED IS NOT IN FRONT: its one row is drawn closed, and a press opens it", () => {
        const state = showCame(noRows(), show([row(1, "accounts")]), now(T, { inFront: false }));
        expect([openOf(state), openOf(rowPressed(state, 1, 1n))]).toEqual([[], [[1, "waiting"]]]);
    });

    it("THE TWO-SECOND RULE: a list of one that replaces one drawn 1999 ms before is closed; drawn 2000 ms before, it is open", () => {
        const first = showCame(noRows(), show([row(1, "accounts")]), now(T));
        const soon = showCame(first, show([row(2, "accounts")]), now(T + ASK_AGAIN_MS - 1));
        const later = showCame(first, show([row(2, "accounts")]), now(T + ASK_AGAIN_MS));
        expect([ASK_AGAIN_MS, openOf(soon), openOf(later)]).toEqual([2000, [], [[2, "waiting"]]]);
    });

    it("THE TIME OF A CLOSED DRAW IS KEPT TOO: a list of one that replaces a closed one drawn under two seconds before is closed, so a page that shows every second never has an open row", () => {
        let state = showCame(noRows(), show([row(1, "accounts")]), now(T));
        const seen = [];
        for (let i = 1; i <= 4; i++) {
            state = showCame(state, show([row(1 + i, "accounts")]), now(T + i * 1000));
            seen.push(openOf(state));
        }
        expect(seen).toEqual([[], [], [], []]);
    });

    it("THE TIME IS KEPT BY THE ASKING APP, not by the page: another page of the same app a moment later is closed (a page that loads itself anew is a new page); a page of another app is open", () => {
        const first = showCame(noRows(), show([row(1, "accounts")]), now(T));
        const samePageAnew = showCame(first, show([row(2, "accounts")], { page: 2, channel: "proposals:2:main" }), now(T + 1));
        const otherApp = showCame(first, show([row(3, "accounts")], { page: 3, app: "board", channel: "board:3:main" }), now(T + 1));
        expect([openOf(samePageAnew, 2), openOf(otherApp, 3)]).toEqual([[], [[3, "waiting"]]]);
    });

    it("a list of several is a draw too: a list of one a moment after it is closed", () => {
        expect(openOf(showCame(two(), show([row(3, "accounts")]), now(T + 500)))).toEqual([]);
    });

    it("a show of nothing is no draw: a list of one a moment after it is open", () => {
        const nothing = showCame(noRows(), show([]), now(T));
        expect(openOf(showCame(nothing, show([row(1, "accounts")]), now(T + 1)))).toEqual([[1, "waiting"]]);
    });
});

describe("ONE SHOW FOR A PAGE, THE LATEST: a new show replaces; a show of nothing, the show over and the page gone leave no rows", () => {
    /** Page 1 with its row 1 open, and page 2 of another app with one row. */
    const both = () => showCame(rowPressed(two(), 1, 1n), show([row(7, "tokens")], { page: 2, app: "board", channel: "board:2:main" }), now(T, { inFront: false }));

    it("a new show for the page: its rows are the new ones, the row that was open has no frame, and another page's rows stay", () => {
        const state = showCame(both(), show([row(3, "tokens"), row(4, "accounts")]), now(T + 5000));
        expect([lines(state), framed(state), lines(state, 2)]).toEqual([['Action 1 of 2 · @tokens ("Wallet")', 'Action 2 of 2 · @accounts'], [], ['@tokens ("Wallet")']]);
    });

    it("a show of nothing: the page has no rows and no frame, and another page's rows stay", () => {
        const state = showCame(both(), show([]), now(T + 5000));
        expect([lines(state), framed(state), lines(state, 2)]).toEqual([[], [], ['@tokens ("Wallet")']]);
    });

    it("the show is over on its channel: the page has no rows and no frame", () => {
        const state = showOver(both(), 1, "proposals:1:main");
        expect([lines(state), framed(state), lines(state, 2)]).toEqual([[], [], ['@tokens ("Wallet")']]);
    });

    it("over on ANOTHER channel of the page (its show came on a later one): the rows stay", () => {
        const state = showOver(both(), 1, "proposals:1:other");
        expect([lines(state).length, framed(state)]).toEqual([2, [[1, "accounts", 1]]]);
    });

    it("the page that asked is gone: it has no rows and no frame, and another page's rows stay", () => {
        const state = pageGone(both(), 1);
        expect([lines(state), framed(state), lines(state, 2)]).toEqual([[], [], ['@tokens ("Wallet")']]);
    });
});

describe("WHAT A ROW IS, AND ITS ONE LINE: Home's fixed sentences, and never a word of an action (pictureOf)", () => {
    const FIVE = [row(1, "accounts"), row(2, "symbol", false), row(3, "profiles"), row(4, "shop"), row(5, "")];

    it("several rows: each is its place, then the app as Home names it (a row that opens) or the one sentence that says why nothing opens", () => {
        expect(lines(showCame(noRows(), show(FIVE), now(T)))).toEqual([
            'Action 1 of 5 · @accounts',
            'Action 2 of 5 · @symbol ("Symbols") does not say what this does.',
            "Action 3 of 5 · @profiles is not one of your apps, so its page is not opened here.",
            "Action 4 of 5 · Home could not check @shop just now, so its page is not opened here.",
            "Action 5 of 5 · This action belongs to an account Home cannot name. Nothing says what it does.",
        ]);
    });

    it("a list of one: the app as Home names it, or the sentence, alone", () => {
        expect(FIVE.map((one) => lines(showCame(noRows(), show([one]), now(T))))).toEqual([
            ['@accounts'],
            ['@symbol ("Symbols") does not say what this does.'],
            ["@profiles is not one of your apps, so its page is not opened here."],
            ["Home could not check @shop just now, so its page is not opened here."],
            ["This action belongs to an account Home cannot name. Nothing says what it does."],
        ]);
    });

    it("only a row that opens is a button; the others are drawn as not offered. Each has its owner for the owner's picture, but the one Home cannot name", () => {
        const picture = pictureOf(showCame(noRows(), show(FIVE), now(T)), 1, named);
        expect(picture.map((one) => [one.app, one.at])).toEqual([["accounts", "closed"], ["symbol", undefined], ["profiles", undefined], ["shop", undefined], ["", undefined]]);
    });

    it("THE ORDER: a number that spells no name is that, whether or not its owner is said to say; an owner that does not say is that, whatever Home knows of it", () => {
        const state = showCame(noRows(), show([row(1, "", true), row(2, "", false), row(3, "accounts", false), row(4, "profiles", false), row(5, "shop", false)]), now(T));
        expect(state.pages[0].rows.map((one) => one.is)).toEqual(["no-name", "no-name", "does-not-say", "does-not-say", "does-not-say"]);
    });

    it("an open row: while its page waits, and once it is shown, the row's load and nothing under its line; failed: Home's sentence under the line, and no load", () => {
        const waits = showCame(noRows(), show([row(1, "accounts")]), now(T));
        const of = (state: ShowRows) => pictureOf(state, 1, named).map((one) => [one.line, one.at, one.under, one.load]);
        expect([of(waits), of(pageGreeted(waits, 1)), of(pageFailed(waits, 1))]).toEqual([
            [['@accounts', "waiting", undefined, 1]],
            [['@accounts', "shown", undefined, 1]],
            [['@accounts', "failed", "@accounts could not show this here.", undefined]],
        ]);
    });

    it("a frame's title, read out and not drawn, is Home's: whose own page it is", () => {
        expect(framesOf(showCame(noRows(), show([row(1, "accounts")]), now(T))).map((frame) => frame.title)).toEqual(["@accounts's own page: what this action does"]);
    });
});

describe("THE OPEN ROW'S PAGE: it said hello, its wait ran out, it left (pageGreeted, waitOver, pageFailed)", () => {
    /** Page 1 and page 2 (another app's), each with its one row open: loads 1 and 2. */
    const both = () => showCame(showCame(noRows(), show([row(1, "accounts")]), now(T)), show([row(7, "tokens")], { page: 2, app: "board", channel: "board:2:main" }), now(T));

    it("it said hello: it is shown. The row of another load is as it was", () => {
        const state = pageGreeted(both(), 1);
        expect([openOf(state), openOf(state, 2)]).toEqual([[[1, "shown"]], [[7, "waiting"]]]);
    });

    it("it left: failed. The row stays open, and NO FRAME IS KEPT FOR IT", () => {
        const state = pageFailed(both(), 1);
        expect([openOf(state), framed(state)]).toEqual([[[1, "failed"]], [[2, "tokens", 7]]]);
    });

    it("the wait for its hello ran out while it waits: failed, and no frame is kept for it. The row of another load is as it was", () => {
        const state = waitOver(both(), 1);
        expect([openOf(state), openOf(state, 2), framed(state)]).toEqual([[[1, "failed"]], [[7, "waiting"]], [[2, "tokens", 7]]]);
    });

    it("the wait ran out once its page is shown: it stays shown, with its frame", () => {
        const state = waitOver(pageGreeted(both(), 1), 1);
        expect([openOf(state), framed(state)]).toEqual([[[1, "shown"]], [[1, "accounts", 1], [2, "tokens", 7]]]);
    });

    it("ANOTHER ACCOUNT, OR NOBODY (allGone): no rows, no frame, and no time kept of a draw, so the next list of one is open from the start", () => {
        const gone = allGone(both());
        const next = showCame(gone, show([row(1, "accounts")]), now(T + 1));
        expect([gone.pages, framed(gone), openOf(next)]).toEqual([[], [], [[1, "waiting"]]]);
    });

    it("and the count of loads goes on: the wait of a frame of before, running out late, fails no row of after", () => {
        const next = showCame(allGone(both()), show([row(1, "accounts")]), now(T + 1));
        expect([framesOf(next).map((frame) => frame.load), openOf(waitOver(waitOver(next, 1), 2))]).toEqual([[3], [[1, "waiting"]]]);
    });

    it("it left after it was shown: failed too", () => {
        expect(openOf(pageFailed(pageGreeted(both(), 1), 1))).toEqual([[1, "failed"]]);
    });

    it("a hello that comes after it failed shows nothing", () => {
        expect(openOf(pageGreeted(pageFailed(both(), 1), 1))).toEqual([[1, "failed"]]);
    });

    it("the failed row pressed: closed. Pressed again: open, as a new load, its page waiting", () => {
        const shut = rowPressed(pageFailed(both(), 1), 1, 1n);
        const again = rowPressed(shut, 1, 1n);
        expect([openOf(shut), openOf(again), framesOf(again).map((frame) => [frame.page, frame.load])]).toEqual([[], [[1, "waiting"]], [[1, 3], [2, 2]]]);
    });
});

describe("WHAT HOME MAY FRAME CHANGED: each row is what it is now (ruledAgain)", () => {
    it("the owner leaves the account's list while its row is open: the row is closed, no frame is there, and it says that the app is not one of the person's", () => {
        const state = ruledAgain(rowPressed(two(), 1, 1n), knows(["tokens"]));
        expect([openOf(state), framed(state), lines(state)]).toEqual([[], [], ["Action 1 of 2 · @accounts is not one of your apps, so its page is not opened here.", 'Action 2 of 2 · @tokens ("Wallet")']]);
    });

    it("a row Home could not check, once the answer is kept: it opens, closed until it is pressed; or it is not one of the person's apps", () => {
        const state = showCame(noRows(), show([row(1, "shop")]), now(T));
        const yes = ruledAgain(state, knows(["shop"]));
        const no = ruledAgain(state, knows([]));
        expect([lines(yes), openOf(yes), openOf(rowPressed(yes, 1, 1n)), lines(no)]).toEqual([["@shop"], [], [[1, "waiting"]], ["@shop is not one of your apps, so its page is not opened here."]]);
    });

    it("an open row that still opens stays open: the same load, its page as it was", () => {
        const before = pageGreeted(rowPressed(two(), 1, 2n), 1);
        const state = ruledAgain(before, knows(["accounts", "tokens", "shop"]));
        expect([openOf(state), framesOf(state).map((frame) => frame.load)]).toEqual([[[2, "shown"]], [1]]);
    });
});

describe("what Home knows of an owner now: it may frame it, it may not, or it is not known (knowsOf)", () => {
    /** What the store and the chain have said: the store lists `lists`, was asked by name about `asked`; the chain answered for `stands`. */
    const said = (of: { lists?: string[]; asked?: string[]; stands?: string[]; account?: boolean } = {}): AskedOf => ({
        account: () => of.account ?? true,
        storeNamed: (app) => (of.lists ?? []).includes(app),
        storeAsked: (app) => (of.asked ?? []).includes(app),
        storeAsking: () => false,
        offered: () => false,
        standing: (app) => ((of.stands ?? []).includes(app) ? { there: true, producers: false } : undefined),
    });
    const yes = () => true;
    const no = () => false;

    it("WHILE THE ACCOUNT'S LIST IS NOT READ nothing is known of an app, though this device's copy has it: no frame is made from the copy. Home's own two wait for no list", () => {
        expect([knowsOf("accounts", { listRead: false, mayShow: yes, said: said() }), knowsOf(STORE_APP, { listRead: false, mayShow: yes, said: said() })]).toEqual(["not-known", "may"]);
    });

    it("the list is read and Home may frame the app: it may", () => {
        expect(knowsOf("accounts", { listRead: true, mayShow: yes, said: said() })).toBe("may");
    });

    it("Home may not frame it, and a question is still open (the store has not said; or it said that it does not list it, and the chain has not said where the account stands): NOT KNOWN, which is not \"may not\"", () => {
        expect([knowsOf("shop", { listRead: true, mayShow: no, said: said() }), knowsOf("shop", { listRead: true, mayShow: no, said: said({ asked: ["shop"] }) })]).toEqual(["not-known", "not-known"]);
    });

    it("Home may not frame it, and nothing is left to ask (the store lists it; the chain has answered; the name can be no account's): it may not", () => {
        expect([
            knowsOf("shop", { listRead: true, mayShow: no, said: said({ lists: ["shop"] }) }),
            knowsOf("shop", { listRead: true, mayShow: no, said: said({ asked: ["shop"], stands: ["shop"] }) }),
            knowsOf("Not An App", { listRead: true, mayShow: no, said: said({ account: false }) }),
        ]).toEqual(["may-not", "may-not", "may-not"]);
    });
});

describe("THE WAIT BEFORE A SHOW IS DRAWN: the store, then the chain, and no row before (showWaits)", () => {
    type Standing = { there: boolean; producers: boolean };
    const deferred = <A>() => {
        let done!: (value: A) => void;
        const promise = new Promise<A>((resolve) => (done = resolve));
        return { promise, done };
    };
    const turn = () => new Promise<void>((done) => setTimeout(done, 0));
    /** A show by the owners of its rows. */
    const tag = (came: ShowCame) => came.rows.map((one) => one.app).join(",") || "nothing";
    /**
     * A Home that keeps what it is answered, frames by its own rule (the account's list is `accounts` and `tokens`),
     * draws by this file's events, and says what it was asked to do, in order.
     */
    const home = (answers: { store?: (app: string) => Promise<{ answer: string | null } | undefined>; chain?: (app: string) => Promise<{ answer: Standing } | undefined>; listRead?: boolean } = {}) => {
        const did: string[] = [];
        const storeLists = new Set<string>();
        const askedOf = new Set<string>();
        const standings = new Map<string, Standing>();
        let listRead = answers.listRead ?? true;
        let state = noRows();
        const mayShow = (app: string) => mayFrame({ app, inDock: ["accounts", "tokens"].includes(app), stackAuth: [], networksOwn: isNetworksOwn({ listed: storeLists.has(app), offered: menuOffers(app), standing: standings.get(app) }) });
        const said = (): AskedOf => ({ account: () => true, storeNamed: (app) => storeLists.has(app), storeAsked: (app) => askedOf.has(app), storeAsking: () => false, offered: menuOffers, standing: (app) => standings.get(app) });
        const known = (app: string) => knowsOf(app, { listRead, mayShow, said: said() });
        const waits = showWaits<string | null, Standing>({
            listRead: () => listRead,
            mayShow,
            said,
            askStore: (app) => (did.push(`store ${app}`), (answers.store ?? (() => Promise.resolve({ answer: null })))(app)),
            keepStore: (app, answer) => {
                did.push(`keep store ${app}`);
                askedOf.add(app);
                if (answer) storeLists.add(app);
            },
            askChain: (app) => (did.push(`chain ${app}`), (answers.chain ?? (() => Promise.resolve({ answer: { there: true, producers: true } })))(app)),
            keepChain: (app, answer) => {
                did.push(`keep chain ${app}`);
                standings.set(app, answer);
            },
            settle: () => {
                did.push("settle");
                state = ruledAgain(state, known);
            },
            held: (came) => {
                did.push(`held ${tag(came)}`);
                state = pageGone(state, came.page);
            },
            draw: (came) => {
                did.push(`draw ${tag(came)}`);
                state = showCame(state, came, { knows: known, at: T, inFront: true });
            },
        });
        return {
            did,
            waits,
            lines: () => lines(state),
            open: () => openOf(state),
            readList: () => {
                listRead = true;
                waits.listRead();
            },
        };
    };
    // (`auth-multi` is a page of the network's own that a row of Home's menu offers: in no list, and Home may frame it
    // once the chain has said that the producers speak for its account.)

    it("A SHOW FOR AN APP OUTSIDE THE LIST OF WHICH NOTHING IS KEPT: the store is asked, then the chain, each answer kept, what waited settled; NO ROW IS DRAWN BEFORE; then its row opens", async () => {
        const { did, waits, lines, open } = home();
        waits.take(show([row(1, SHARED_AUTH)]));
        const before = [[...did], lines()];
        await turn();
        expect([before, did, lines(), open()]).toEqual([
            [[`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`], []],
            [`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, `keep store ${SHARED_AUTH}`, `chain ${SHARED_AUTH}`, `keep chain ${SHARED_AUTH}`, "settle", `draw ${SHARED_AUTH}`],
            [`@${SHARED_AUTH}`],
            [[1, "waiting"]],
        ]);
    });

    it("WHILE IT WAITS THE PAGE'S ROWS OF BEFORE ARE GONE: their tickets ended when the new show came", async () => {
        const { waits, lines } = home();
        waits.take(show([row(1, "accounts")]));
        const had = lines();
        waits.take(show([row(2, SHARED_AUTH)]));
        expect([had, lines()]).toEqual([['@accounts'], []]);
        await turn();
    });

    it("two rows of one owner ask about it once", async () => {
        const { did, waits } = home();
        waits.take(show([row(1, SHARED_AUTH), row(2, SHARED_AUTH)]));
        await turn();
        expect(did.filter((one) => one.startsWith("store ") || one.startsWith("chain "))).toEqual([`store ${SHARED_AUTH}`, `chain ${SHARED_AUTH}`]);
    });

    it("A SHOW WHOSE OWNERS ARE ALL KNOWN IS DRAWN AT THE EVENT, and nobody is asked: an owner Home may frame; one that does not say; one Home cannot name", () => {
        const { did, waits } = home();
        waits.take(show([row(1, "accounts"), row(2, "symbol", false), row(3, "")]));
        expect(did).toEqual(["draw accounts,symbol,"]);
    });

    it("nor is anybody asked about an owner of which nothing is left to ask: the show is drawn at the event", async () => {
        const { did, waits } = home({ store: () => Promise.resolve({ answer: "listed" }) });
        waits.take(show([row(1, "shop")]));
        await turn();
        const asked = did.length;
        waits.take(show([row(2, "shop")]));
        expect([did.slice(0, asked), did.slice(asked)]).toEqual([["held shop", "store shop", "keep store shop", "settle", "draw shop"], ["draw shop"]]);
    });

    it("THE STORE COULD NOT BE ASKED: nothing is kept, the chain is not asked, nothing is settled; the show is drawn by what is known, and the row says that Home could not check", async () => {
        const { did, waits, lines, open } = home({ store: () => Promise.resolve(undefined) });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        expect([did, lines(), open()]).toEqual([[`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, `draw ${SHARED_AUTH}`], [`Home could not check @${SHARED_AUTH} just now, so its page is not opened here.`], []]);
    });

    it("an asking that fails is one that could not be asked", async () => {
        const { did, waits, lines } = home({ store: () => Promise.reject(new Error("the store did not answer")) });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        expect([did, lines()]).toEqual([[`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, `draw ${SHARED_AUTH}`], [`Home could not check @${SHARED_AUTH} just now, so its page is not opened here.`]]);
    });

    it("the chain could not be asked: the store's answer is kept and settled, and the row says that Home could not check", async () => {
        const { did, waits, lines } = home({ chain: () => Promise.resolve(undefined) });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        expect([did, lines()]).toEqual([
            [`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, `keep store ${SHARED_AUTH}`, `chain ${SHARED_AUTH}`, "settle", `draw ${SHARED_AUTH}`],
            [`Home could not check @${SHARED_AUTH} just now, so its page is not opened here.`],
        ]);
    });

    it("NOTHING ASKS AGAIN BY ITSELF, AND THE PAGE'S NEXT SHOW ASKS ANEW where it could not be asked", async () => {
        const { did, waits } = home({ store: () => Promise.resolve(undefined) });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        const first = did.length;
        waits.take(show([row(2, SHARED_AUTH)]));
        await turn();
        expect([first, did.slice(first)]).toEqual([3, [`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, `draw ${SHARED_AUTH}`]]);
    });

    it("A NEWER SHOW FOR THE PAGE WHILE ONE WAITS: the older draws nothing; the answer that comes for it is kept", async () => {
        const store = deferred<{ answer: string | null }>();
        const { did, waits, lines } = home({ store: () => store.promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        waits.take(show([row(2, "accounts")]));
        store.done({ answer: null });
        await turn();
        expect([did, lines()]).toEqual([[`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, "draw accounts", `keep store ${SHARED_AUTH}`, `chain ${SHARED_AUTH}`, `keep chain ${SHARED_AUTH}`, "settle"], ['@accounts']]);
    });

    it("a show of nothing is drawn at the event, and the show that waited for the page draws nothing after it", async () => {
        const store = deferred<{ answer: string | null }>();
        const { did, waits, lines } = home({ store: () => store.promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        waits.take(show([]));
        const atOnce = [...did];
        store.done({ answer: null });
        await turn();
        expect([atOnce, did.filter((one) => one.startsWith("draw ")), lines()]).toEqual([[`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, "draw nothing"], ["draw nothing"], []]);
    });

    it("THE PAGE IS GONE while its show waits: nothing is drawn", async () => {
        const store = deferred<{ answer: string | null }>();
        const { did, waits } = home({ store: () => store.promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        waits.gone(1);
        store.done({ answer: null });
        await turn();
        expect(did.filter((one) => one.startsWith("draw "))).toEqual([]);
    });

    it("its show is over on the channel it came on: nothing is drawn", async () => {
        const store = deferred<{ answer: string | null }>();
        const { did, waits } = home({ store: () => store.promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        waits.over(1, "proposals:1:main");
        store.done({ answer: null });
        await turn();
        expect(did.filter((one) => one.startsWith("draw "))).toEqual([]);
    });

    it("over on another channel of the page: the waiting show is drawn", async () => {
        const store = deferred<{ answer: string | null }>();
        const { did, waits } = home({ store: () => store.promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        waits.over(1, "proposals:1:other");
        store.done({ answer: null });
        await turn();
        expect(did.filter((one) => one.startsWith("draw "))).toEqual([`draw ${SHARED_AUTH}`]);
    });

    it("ANOTHER ACCOUNT, OR NOBODY (`clear`), while it waits: the answer that comes late is kept for nobody, nothing is settled and nothing is drawn", async () => {
        const store = deferred<{ answer: string | null }>();
        const { did, waits } = home({ store: () => store.promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        waits.clear();
        store.done({ answer: null });
        await turn();
        expect(did).toEqual([`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`]);
    });

    it("another account once the store's answer was kept, while the chain is asked: what was kept stays kept, the chain's answer is kept for nobody, and NOTHING IS SETTLED for the account that is gone", async () => {
        const chain = deferred<{ answer: Standing }>();
        const { did, waits } = home({ chain: () => chain.promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        waits.clear();
        chain.done({ answer: { there: true, producers: true } });
        await turn();
        expect(did).toEqual([`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, `keep store ${SHARED_AUTH}`, `chain ${SHARED_AUTH}`]);
    });

    it("THE ACCOUNT'S LIST IS NOT READ: the show waits, with nobody asked and nothing drawn from this device's copy; when the list is read it goes on", async () => {
        const { did, waits, readList } = home({ listRead: false });
        waits.take(show([row(1, "accounts"), row(2, SHARED_AUTH)]));
        await turn();
        const before = [...did];
        readList();
        await turn();
        expect([before, did.slice(1)]).toEqual([[`held accounts,${SHARED_AUTH}`], [`store ${SHARED_AUTH}`, `keep store ${SHARED_AUTH}`, `chain ${SHARED_AUTH}`, `keep chain ${SHARED_AUTH}`, "settle", `draw accounts,${SHARED_AUTH}`]]);
    });

    it("a newer show while the older waits for the list: when the list is read the newer alone is drawn", async () => {
        const { did, waits, readList } = home({ listRead: false });
        waits.take(show([row(1, "accounts")]));
        waits.take(show([row(2, "tokens")]));
        readList();
        await turn();
        expect(did).toEqual(["held accounts", "held tokens", "draw tokens"]);
    });

    it("another account while a show waits for the list: when that account's list is read, nobody is asked for the show and nothing of it is drawn", async () => {
        const { did, waits, readList } = home({ listRead: false });
        waits.take(show([row(1, "accounts"), row(2, SHARED_AUTH)]));
        waits.clear();
        readList();
        await turn();
        expect(did).toEqual([`held accounts,${SHARED_AUTH}`]);
    });

    it("the list is read again while a show waits for its answers: nobody is asked a second time, and the show is drawn once", async () => {
        const store = deferred<{ answer: string | null }>();
        const { did, waits, readList } = home({ store: () => store.promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        readList();
        store.done({ answer: null });
        await turn();
        expect(did).toEqual([`held ${SHARED_AUTH}`, `store ${SHARED_AUTH}`, `keep store ${SHARED_AUTH}`, `chain ${SHARED_AUTH}`, `keep chain ${SHARED_AUTH}`, "settle", `draw ${SHARED_AUTH}`]);
    });
});

describe("THE ADDRESS OF A ROW'S PAGE IS HOME'S (showPath)", () => {
    it("the fixed page and the ticket's own digits; the greatest ticket keeps every digit, in the path and in the frame's", () => {
        const most = 18446744073709551615n;
        const state = showCame(noRows(), show([{ ticket: most, app: "accounts", says: true }]), now(T));
        expect([showPath(7n), showPath(most), framesOf(state).map((frame) => frame.path)]).toEqual(["/show.html?ticket=7", "/show.html?ticket=18446744073709551615", ["/show.html?ticket=18446744073709551615"]]);
    });
});

describe("A ROW'S FRAME: the word of its one load, its page's hello and height, and nothing else it says (frameLoaded, frameSaid)", () => {
    const OWN = "https://accounts.network.example";
    const OTHER = "https://tokens.network.example";
    const WORD = "a1".repeat(24);
    const PATH = showPath(7n);
    /** The frame as Home makes it; after its first load; and once its page's hello was taken. */
    const made = () => slotMade(WORD, PATH);
    const loaded = () => frameLoaded(made()).slot;
    const shown = () => frameSaid(loaded(), OWN, OWN, { dock: 1, type: "hello", word: WORD, path: PATH }).slot;
    const hello = (over: Record<string, unknown> = {}) => ({ dock: 1, type: "hello", word: WORD, path: PATH, ...over });
    /** What came of it: what the frame's page is now, the word posted, how tall the frame is made, and what the row is told. */
    const came = (did: FrameDid) => [askPage(did.slot), did.word, did.tall, did.now];
    const NOTHING = ["wait", undefined, undefined, undefined];

    it("at its first load the word of that load is posted, and nothing is shown yet", () => {
        expect(came(frameLoaded(made()))).toEqual(["wait", WORD, undefined, undefined]);
    });

    it("ANY LATER LOAD is the page's own doing: it failed, and no word is posted; so too once it was shown", () => {
        expect([loaded(), shown()].map((slot) => came(frameLoaded(slot)))).toEqual([["gone", undefined, undefined, "failed"], ["gone", undefined, undefined, "failed"]]);
    });

    it("its hello with the word of its load and the path Home started: it is shown", () => {
        expect(came(frameSaid(loaded(), OWN, OWN, hello()))).toEqual(["shown", undefined, undefined, "greeted"]);
    });

    it("said again by the page that is shown: it is answered again", () => {
        expect(came(frameSaid(shown(), OWN, OWN, hello()))).toEqual(["shown", undefined, undefined, "greeted"]);
    });

    it("a hello with no word, or with another: nothing, and the page still waits", () => {
        expect([hello({ word: undefined }), hello({ word: "b2".repeat(24) })].map((said) => came(frameSaid(loaded(), OWN, OWN, said)))).toEqual([NOTHING, NOTHING]);
    });

    it("THE WORD WITH ANOTHER PATH IS REFUSED: it failed; so too from a page that was shown", () => {
        const other = hello({ path: showPath(8n) });
        expect([loaded(), shown()].map((slot) => came(frameSaid(slot, OWN, OWN, other)))).toEqual([["gone", undefined, undefined, "failed"], ["gone", undefined, undefined, "failed"]]);
    });

    it("ONLY A DOCUMENT OF THE OWNER'S ORIGIN IS HEARD: a hello with the word, an asking for the word, a height, each from another origin, are nothing", () => {
        const said = [hello(), { dock: 1, type: "ask-word" }, { dock: 1, type: "height", height: 300 }];
        expect(said.map((one) => came(frameSaid(loaded(), OTHER, OWN, one)))).toEqual([NOTHING, NOTHING, NOTHING]);
    });

    it("it asks for the word of its load before its hello: it is given it; once it has greeted, whoever asks is given nothing", () => {
        expect([loaded(), shown()].map((slot) => came(frameSaid(slot, OWN, OWN, { dock: 1, type: "ask-word" })))).toEqual([["wait", WORD, undefined, undefined], ["shown", undefined, undefined, undefined]]);
    });

    it("it says how tall it is: its frame is made that tall, within the bounds; what is no height is nothing", () => {
        const tall = (height: unknown) => came(frameSaid(shown(), OWN, OWN, { dock: 1, type: "height", height }));
        expect([tall(300), tall(9999), tall("300")]).toEqual([["shown", undefined, 300, undefined], ["shown", undefined, ROW_FRAME.most, undefined], ["shown", undefined, undefined, undefined]]);
    });

    it("NOTHING ELSE IT SAYS IS ACTED ON: the word and the path in a message that is no hello; a hello that is not the dock's kind of message; what is no message at all", () => {
        const said = [hello({ type: "go" }), hello({ dock: undefined }), null];
        expect(said.map((one) => came(frameSaid(loaded(), OWN, OWN, one)))).toEqual([NOTHING, NOTHING, NOTHING]);
    });

    /** What a frame can do once its page is shown that is no first showing: its hello said again, a height, a later load, its hello with another path. */
    const later = () => [frameSaid(shown(), OWN, OWN, hello()), frameSaid(shown(), OWN, OWN, { dock: 1, type: "height", height: 300 }), frameLoaded(shown()), frameSaid(shown(), OWN, OWN, hello({ path: showPath(8n) }))];

    it("ITS PAGE IS FIRST SHOWN at the hello that is taken, ONCE: said again it is answered and is no first showing; nor is a height, a later load, a hello that is refused", () => {
        expect([frameSaid(loaded(), OWN, OWN, hello()), ...later()].map((did) => did.first)).toEqual([true, undefined, undefined, undefined, undefined]);
    });

    it("THE ROWS' PLACE IS MOVED TO A ROW when its page is first shown, AND ONLY UNDER THE PAGE IN FRONT: not for a page that is not in front, nor while no app's page is", () => {
        const first = frameSaid(loaded(), OWN, OWN, hello());
        expect([bringsToSight(first, 1, 1), bringsToSight(first, 1, 2), bringsToSight(first, 1, undefined)]).toEqual([true, false, false]);
    });

    it("WHERE THE PERSON SCROLLED TO IS THEIRS: a hello said again, a height, a page that left, a hello that is refused move nothing, under the page in front too", () => {
        expect(later().map((did) => bringsToSight(did, 1, 1))).toEqual([false, false, false, false]);
    });
});

describe("THE BOUNDS: the rows of one record, and the height of a row's frame", () => {
    const items = (n: number) => [...Array(n).keys()].map((i) => ({ ticket: BigInt(i + 1), app: accountNumber("accounts"), says: true }));

    it("a record of the most rows is read, each row", () => {
        expect([MOST_ROWS, rowsRead({ items: items(MOST_ROWS) })?.length]).toEqual([32, 32]);
    });

    it("a record of one row more is not the broker's and is DROPPED WHOLE: no row of it is read", () => {
        expect(rowsRead({ items: items(MOST_ROWS + 1) })).toBeUndefined();
    });

    it("a record that names one ticket twice is not the broker's either, and is dropped whole", () => {
        const twice = [...items(3), { ticket: 2n, app: accountNumber("tokens"), says: true }];
        expect([rowsRead({ items: twice }), rowsRead({ items: items(3) })?.length]).toEqual([undefined, 3]);
    });

    it("an owner is named by the tree's one codec, and only a name an app's account can have is one: any other number spells none", () => {
        const none = [0n, accountNumber("accounts") + 1n, accountNumber("7up"), 17047781856039680768n, 18446744073709551615n];
        const read = rowsRead({ items: [accountNumber("accounts"), accountNumber(SHARED_AUTH), ...none].map((app, i) => ({ ticket: BigInt(i + 1), app, says: true })) });
        expect(read?.map((one) => one.app)).toEqual(["accounts", SHARED_AUTH, "", "", "", "", ""]);
    });

    it("a frame is as tall as its page says, up to a whole pixel, and never less than the least", () => {
        expect([ROW_FRAME.least, frameHeight(1), frameHeight(ROW_FRAME.least + 0.2), frameHeight(300)]).toEqual([120, 120, 121, 300]);
    });

    it("and never more than the most: a taller page scrolls inside its frame", () => {
        expect([ROW_FRAME.most, frameHeight(ROW_FRAME.most + 1), frameHeight(1e9)]).toEqual([480, 480, 480]);
    });

    it("what is no height leaves the frame as it is: nought, less, no number, no finite number", () => {
        expect([0, -5, "300", null, undefined, Number.NaN, Number.POSITIVE_INFINITY].map((said) => frameHeight(said))).toEqual([undefined, undefined, undefined, undefined, undefined, undefined, undefined]);
    });
});

describe("THE OWNERS OF ACCOUNT AND SIGN-IN ACTIONS (accounts, auth-sig, profiles, and the two auth services a row of Home's menu offers), by Home's one rule for framing with the facts written out (arrive.ts `mayFrame`, `isNetworksOwn`; grid.ts `gridList`; the menu's rows)", () => {
    type Standing = { there: boolean; producers: boolean };
    const SPOKEN_FOR: Standing = { there: true, producers: true };
    /** The apps the chain says the producers speak for, of the names Home asks about: the network's starting grid. */
    const GRID = ["tokens", "bridge", "relay", "ipfs", "profiles", "accounts", "auth-sig", "producers"];
    /**
     * The rows drawn for a show of `owners`, one stored action each, on an account and a network as stated. `own`: the
     * account's own list (none: it never added or removed an app, and has the starting grid). `store`: the apps the
     * store has named. `standings`: where the chain said an account stands, as kept.
     */
    const rowsFor = (owners: string[], facts: { own?: string[]; grid?: string[]; store?: string[]; standings?: Record<string, Standing> }) => {
        const list = gridList({ chosen: () => facts.own, kept: () => undefined, keep: () => undefined, changed: () => undefined });
        list.started(facts.grid ?? GRID);
        const listed = (app: string) => list.has(app) || (facts.store ?? []).includes(app) || app === STORE_APP;
        const standing = (app: string) => facts.standings?.[app];
        // (As main.ts composes `mayShow`; no role is in use and the accounts service named no auth service.)
        const mayShow = (app: string) => mayFrame({ app, inDock: list.has(app), sessionAuth: undefined, stackAuth: [], networksOwn: isNetworksOwn({ listed: listed(app), offered: menuOffers(app), standing: standing(app) }) });
        const said: AskedOf = { account: () => true, storeNamed: listed, storeAsked: () => true, storeAsking: () => false, offered: menuOffers, standing };
        const state = showCame(noRows(), show(owners.map((app, i) => row(i + 1, app))), { knows: (app) => knowsOf(app, { listRead: true, mayShow, said }), at: T, inFront: true });
        return state.pages[0].rows.map((one) => one.is);
    };

    it("an account that added nothing, the starting grid answered: Accounts, Sign-in & security and Profile open, whether the store lists them or not, with nothing kept of where their accounts stand", () => {
        const three = ["accounts", "auth-sig", "profiles"];
        expect([rowsFor(three, {}), rowsFor(three, { store: three })]).toEqual([
            ["opens", "opens", "opens"],
            ["opens", "opens", "opens"],
        ]);
    });

    it("the two auth services a row of Home's menu offers, in no list: they open where the chain's answer is kept and says the producers speak for them, whether the store lists them or not", () => {
        const two = [OWNED_AUTH, SHARED_AUTH];
        const standings = { [OWNED_AUTH]: SPOKEN_FOR, [SHARED_AUTH]: SPOKEN_FOR };
        expect([rowsFor(two, { standings }), rowsFor(two, { standings, store: two })]).toEqual([
            ["opens", "opens"],
            ["opens", "opens"],
        ]);
    });

    it("with no answer of the chain kept they do not open: nothing is concluded", () => {
        expect(rowsFor([OWNED_AUTH, SHARED_AUTH], {})).toEqual(["unchecked", "unchecked"]);
    });

    it("an account with a list of its own that does not hold them, where the store lists them: Accounts, Sign-in & security and Profile are refused, though the producers speak for their accounts", () => {
        const three = ["accounts", "auth-sig", "profiles"];
        expect(rowsFor(three, { own: ["tokens"], store: three, standings: { accounts: SPOKEN_FOR, "auth-sig": SPOKEN_FOR, profiles: SPOKEN_FOR } })).toEqual(["not-yours", "not-yours", "not-yours"]);
    });

    it("the same account where the store does not list them: they open as the network's own", () => {
        const three = ["accounts", "auth-sig", "profiles"];
        expect(rowsFor(three, { own: ["tokens"], standings: { accounts: SPOKEN_FOR, "auth-sig": SPOKEN_FOR, profiles: SPOKEN_FOR } })).toEqual(["opens", "opens", "opens"]);
    });

    it("a network whose producers do not speak for an account of that name: each of the five is refused", () => {
        const five = ["accounts", "auth-sig", "profiles", OWNED_AUTH, SHARED_AUTH];
        const others: Standing = { there: true, producers: false };
        expect(rowsFor(five, { grid: ["tokens"], standings: Object.fromEntries(five.map((app) => [app, others])) })).toEqual(["not-yours", "not-yours", "not-yours", "not-yours", "not-yours"]);
    });
});

describe("THE BROKER'S OWN RECORDS (rust/psibase_broker/tests/data/packed-show-record.json, read at run time), through the shared reader into Home's rows", () => {
    type Kept = { name: string; packed: string };
    const KEPT = (JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../../../../rust/psibase_broker/tests/data/packed-show-record.json"), "utf8")) as { shows: Kept[] }).shows;

    it("every record of the file: the rows Home draws for it, and the frame of a list of one", () => {
        const drawn = KEPT.map((kept) => {
            const rows = rowsRead(showOf(fromHex(kept.packed)));
            const state = rows ? showCame(noRows(), show(rows), now(T)) : noRows();
            return [kept.name, lines(state), framesOf(state).map((frame) => [frame.app, frame.path])];
        });
        expect(drawn).toEqual([
            ["nothing", [], []],
            ["one-that-its-app-says", ['@tokens ("Wallet")'], [["tokens", "/show.html?ticket=1"]]],
            ["three-of-which-one-is-said", ['Action 1 of 3 · @accounts', 'Action 2 of 3 · @symbol ("Symbols") does not say what this does.',"Action 3 of 3 · This action belongs to an account Home cannot name. Nothing says what it does."], []],
            ["the-greatest-numbers", ["This action belongs to an account Home cannot name. Nothing says what it does."], []],
        ]);
    });
});
