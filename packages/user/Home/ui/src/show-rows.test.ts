import fs from "fs";
import path from "path";
import { describe, expect, it } from "vitest";

import { fromHex } from "../../../../../external/psio/js/src/index";
import { accountName, accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { showOf } from "../../../../shared-ui/lib/show-record.ts";
import { ASK_AGAIN_MS, type AskedOf, networksOwnKnown } from "./arrive";
import { gridList } from "./grid";
import { OWNED_AUTH, SHARED_AUTH, menuOffers } from "./roles-hooks";
import {
    type FrameDid,
    type Knows,
    MOST_ROWS,
    ROW_FRAME,
    type RowPicture,
    type RowRead,
    type ShowCame,
    type ShowRows,
    allGone,
    bringsToSight,
    elementOf,
    frameHeight,
    frameLoaded,
    frameSaid,
    framesOf,
    keysGoTo,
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
import { SAMPLE_CASTS } from "./show-rows-mock";
import { askPage, slotMade } from "./slot";
import { STORE_APP } from "./store";
import type { Known } from "./what-goes";

// (`proposals` is an app that keeps other apps' actions for later: its page 1 is the one that asks. `accounts` and
// `tokens` are apps Home may frame. `symbol` is an app that does not say what its stored actions are. `profiles` is
// one Home may not frame; of `shop` a question is still open.)
/** What Home knows, said outright: it may frame `may`; of `open` a question is still open; it may frame no other. */
const knows =
    (may: string[], open: string[] = []) =>
    (app: string): Knows =>
        may.includes(app) ? "may" : open.includes(app) ? "not-known" : "may-not";
/**
 * WHAT HOME KNOWS AS MAIN.TS HANDS IT OVER (what-goes.ts `Known`), with the facts written out. With nothing said: the
 * account's list is `accounts` and `tokens`; the accounts service answered that the account in use has no auth
 * service of its own; no role is in use; the store has named no app, and the chain has answered for no account.
 * `auth`: the accounts service's answer; "not-kept": it has not answered. `stack`: a role is in use: the services of
 * its stack as the frame last confirmed them, and whether that confirmation stands. `lists`: the apps the store has
 * named. `ours`, `others`: the accounts of which the chain said that the producers speak for them, or that they do
 * not. `none`: names no account can have.
 */
type Facts = { dock?: string[]; auth?: { answer: string | undefined } | "not-kept"; stack?: { confirmed: boolean; auth: string[] }; lists?: string[]; ours?: string[]; others?: string[]; none?: string[] };
const known = (facts: Facts = {}): Known => ({
    inDock: (app) => (facts.dock ?? ["accounts", "tokens"]).includes(app),
    sessionAuth: facts.auth === "not-kept" ? undefined : (facts.auth ?? { answer: undefined }),
    stack: facts.stack ? { inUse: true, ...facts.stack } : { inUse: false, confirmed: false, auth: [] },
    networksOwn: (app) =>
        networksOwnKnown({
            listed: !!facts.lists?.includes(app),
            offered: menuOffers(app),
            standing: facts.ours?.includes(app) ? { there: true, producers: true } : facts.others?.includes(app) ? { there: true, producers: false } : undefined,
            account: !facts.none?.includes(app),
        }),
});
/** What Home knows at a press, as `rowPressed` is handed it: the account's list is read (or not), and the facts. */
const knowing = (facts: Facts = {}, listRead = true) => ({ listRead, known: known(facts) });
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
        const state = rowPressed(rowPressed(two(), 1, 1n, knowing()), 1, 2n, knowing());
        expect([openOf(state), framed(state)]).toEqual([[[2, "waiting"]], [[1, "tokens", 2]]]);
    });

    it("the open row pressed: it is closed, and no frame is there", () => {
        const state = rowPressed(rowPressed(two(), 1, 1n, knowing()), 1, 1n, knowing());
        expect([openOf(state), framed(state)]).toEqual([[], []]);
    });

    it("EACH OPENING IS A LOAD OF ITS OWN: a row closed and opened again has another load, and so has the next row opened", () => {
        const first = rowPressed(two(), 1, 1n, knowing());
        const again = rowPressed(rowPressed(first, 1, 1n, knowing()), 1, 1n, knowing());
        const other = rowPressed(again, 1, 2n, knowing());
        expect([framesOf(first), framesOf(again), framesOf(other)].map((frames) => frames.map((frame) => frame.load))).toEqual([[1], [2], [3]]);
    });

    it("a press for a page that has no rows, or for a ticket the page does not have, changes nothing", () => {
        const state = two();
        expect([rowPressed(state, 2, 1n, knowing()), rowPressed(state, 1, 9n, knowing())].map((after) => [openOf(after), openOf(after, 2), framed(after)])).toEqual([
            [[], [], []],
            [[], [], []],
        ]);
    });
});

describe("A FRAME ONLY FOR AN APP HOME MAY FRAME, which says what its stored actions are", () => {
    it("a row whose owner Home may not frame, one of whose owner a question is still open, one that does not say, one Home cannot name: each pressed, none is open and no frame is there", () => {
        let state = showCame(noRows(), show([row(1, "profiles"), row(2, "shop"), row(3, "symbol", false), row(4, "")]), now(T));
        for (const ticket of [1n, 2n, 3n, 4n]) state = rowPressed(state, 1, ticket, knowing());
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
        expect([openOf(state), openOf(rowPressed(state, 1, 1n, knowing()))]).toEqual([[], [[1, "waiting"]]]);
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
    const both = () => showCame(rowPressed(two(), 1, 1n, knowing()), show([row(7, "tokens")], { page: 2, app: "board", channel: "board:2:main" }), now(T, { inFront: false }));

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

    it("a frame's `title`, the frame's name and not drawn, is Home's: whose own page it is", () => {
        expect(framesOf(showCame(noRows(), show([row(1, "accounts")]), now(T))).map((frame) => frame.title)).toEqual(["@accounts's own page: what this action does"]);
    });
});

describe("WHICH ELEMENT A DRAWN ROW IS: one through every turn of the row, and another where its ticket, its owner or its kind is another (elementOf)", () => {
    const of = (state: ShowRows) => pictureOf(state, 1, named).map(elementOf);

    it("A ROW THAT OPENS IS ONE ELEMENT THROUGH EVERY TURN: closed, open with its page waited for, shown, failed, closed again (its frame is put into that element, and a frame that is moved loads again)", () => {
        const waits = rowPressed(two(), 1, 1n, knowing());
        const turns = [two(), waits, pageGreeted(waits, 1), pageFailed(waits, 1), rowPressed(waits, 1, 1n, knowing())];
        expect([pictureOf(pageFailed(waits, 1), 1, named)[0].at, new Set(turns.map((state) => of(state)[0])).size]).toEqual(["failed", 1]);
    });

    it("ITS KIND IS ANOTHER, ITS ELEMENT IS ANOTHER (a row that opens is a button, one that opens nothing is none): a row that stops opening and one that opens now are made again, and a row whose kind is the same keeps its element", () => {
        const before = showCame(noRows(), show([row(1, "accounts"), row(2, "tokens"), row(3, "shop")]), now(T));
        // (`accounts` leaves the account's list, and the chain says that the producers speak for `shop`.)
        const after = ruledAgain(before, { listRead: true, known: known({ dock: ["tokens"], lists: ["accounts"], ours: ["shop"] }) });
        expect([pictureOf(before, 1, named).map((one) => one.at), pictureOf(after, 1, named).map((one) => one.at), of(before).map((was, i) => was === of(after)[i])]).toEqual([
            ["closed", "closed", undefined],
            [undefined, "closed", "closed"],
            [false, true, false],
        ]);
    });

    it("another ticket, and another owner for a ticket, are other elements (its owner's picture is made with the element, and its frame is started for its ticket)", () => {
        const ones = [show([row(1, "accounts")]), show([row(2, "accounts")]), show([row(1, "tokens")])].map((came) => of(showCame(noRows(), came, now(T)))[0]);
        expect(new Set(ones).size).toBe(3);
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
        const shut = rowPressed(pageFailed(both(), 1), 1, 1n, knowing());
        const again = rowPressed(shut, 1, 1n, knowing());
        expect([openOf(shut), openOf(again), framesOf(again).map((frame) => [frame.page, frame.load])]).toEqual([[], [[1, "waiting"]], [[1, 3], [2, 2]]]);
    });
});

describe("WHAT HOME MAY FRAME CHANGED: an open row goes where a loaded frame of its owner goes, and any other row is what Home knows now (ruledAgain)", () => {
    const again = (state: ShowRows, facts: Facts, listRead = true) => ruledAgain(state, { listRead, known: known(facts) });
    /** One row, of `auth-sig`, open from the start, its page shown: Home may frame that app as the show comes. */
    const shownOne = () => pageGreeted(showCame(noRows(), show([row(1, "auth-sig")]), now(T, { knows: knows(["auth-sig"]) })), 1);
    const COULD_NOT = "Home could not check @auth-sig just now, so its page is not opened here.";

    it("the owner leaves the account's list while its row is open: the row is closed, no frame is there, and it says that the app is not one of the person's", () => {
        const state = again(rowPressed(two(), 1, 1n, knowing()), { dock: ["tokens"], lists: ["accounts"] });
        expect([openOf(state), framed(state), lines(state)]).toEqual([[], [], ["Action 1 of 2 · @accounts is not one of your apps, so its page is not opened here.", 'Action 2 of 2 · @tokens ("Wallet")']]);
    });

    it("a row Home could not check, once the answer is kept: it opens, closed until it is pressed; or it is not one of the person's apps", () => {
        const state = showCame(noRows(), show([row(1, "shop")]), now(T));
        const yes = again(state, { ours: ["shop"] });
        const no = again(state, { lists: ["shop"] });
        expect([lines(yes), openOf(yes), openOf(rowPressed(yes, 1, 1n, knowing({ ours: ["shop"] }))), lines(no)]).toEqual([["@shop"], [], [[1, "waiting"]], ["@shop is not one of your apps, so its page is not opened here."]]);
    });

    it("an open row that still opens stays open: the same load, its page as it was", () => {
        const before = pageGreeted(rowPressed(two(), 1, 2n, knowing()), 1);
        const state = again(before, {});
        expect([openOf(state), framesOf(state).map((frame) => frame.load)]).toEqual([[[2, "shown"]], [1]]);
    });

    it("AN OPEN ROW WHOSE OWNER IS A SERVICE OF THE STACK AS LAST CONFIRMED, WHILE THE STACK IS CONFIRMED AGAIN: not known, and it STAYS OPEN, the same load, its page as it was (a loaded frame waits for that confirmation, and for nothing else)", () => {
        const state = again(shownOne(), { lists: ["auth-sig"], stack: { confirmed: false, auth: ["auth-sig"] } });
        expect([openOf(state), framesOf(state).map((frame) => frame.load), lines(state)]).toEqual([[[1, "shown"]], [1], ["@auth-sig"]]);
    });

    it("NOT KNOWN ANY OTHER WAY, AN OPEN ROW IS CLOSED AND ITS FRAME TAKEN, and it says that Home could not check: the accounts service's answer is not kept; the stack is confirmed again and the owner was none of its services", () => {
        const states = [again(shownOne(), { lists: ["auth-sig"], auth: "not-kept" }), again(shownOne(), { lists: ["auth-sig"], stack: { confirmed: false, auth: [OWNED_AUTH] } })];
        expect(states.map((state) => [openOf(state), framed(state), lines(state)])).toEqual([
            [[], [], [COULD_NOT]],
            [[], [], [COULD_NOT]],
        ]);
    });

    it("A ROW THAT IS NOT OPEN IS WHAT HOME KNOWS OF ITS OWNER NOW, a service of the stack that is confirmed again too: it says that Home could not check, and a press opens nothing. So too while the account's list is not read", () => {
        const shut = rowPressed(shownOne(), 1, 1n, knowing({ dock: ["auth-sig"] }));
        const then: [Facts, boolean][] = [
            [{ lists: ["auth-sig"], stack: { confirmed: false, auth: ["auth-sig"] } }, true],
            [{ dock: ["auth-sig"] }, false],
        ];
        expect(then.map(([facts, listRead]) => again(shut, facts, listRead)).map((state, i) => [lines(state), openOf(rowPressed(state, 1, 1n, knowing(...then[i])))])).toEqual([
            [[COULD_NOT], []],
            [[COULD_NOT], []],
        ]);
    });
});

describe("A PRESS OPENS BY WHAT HOME KNOWS AT THE PRESS, not by what the row was before: whether the press or the change of what Home may frame came first decides nothing, FOR A ROW THAT WAS RULED ONE THAT OPENS (rowPressed)", () => {
    const again = (state: ShowRows, facts: Facts) => ruledAgain(state, knowing(facts));
    /** One row, of `auth-sig`, open from the start, its page shown: Home may frame that app as the show comes. */
    const shownOne = () => pageGreeted(showCame(noRows(), show([row(1, "auth-sig")]), now(T, { knows: knows(["auth-sig"]) })), 1);
    const COULD_NOT = "Home could not check @auth-sig just now, so its page is not opened here.";
    /** A role is in use; `auth-sig` is a service of its stack as last confirmed, and the stack is being confirmed again: it is not known. */
    const AGAIN: Facts = { lists: ["auth-sig"], stack: { confirmed: false, auth: ["auth-sig"] } };

    it("RULED AGAIN WHILE OPEN AND LEFT OPEN (its owner is not known: a service of the stack that is confirmed again), THEN CLOSED BY A PRESS, THEN PRESSED: no frame is made, and the row says what a closed row of an owner that is not known says. Closed first and ruled again then, it ends the same", () => {
        const kept = again(shownOne(), AGAIN);
        const shut = rowPressed(kept, 1, 1n, knowing(AGAIN));
        const pressed = rowPressed(shut, 1, 1n, knowing(AGAIN));
        const other = again(rowPressed(shownOne(), 1, 1n, knowing({ dock: ["auth-sig"] })), AGAIN);
        expect([openOf(kept), [openOf(shut), framed(shut), lines(shut)], [openOf(pressed), framed(pressed), lines(pressed)], shut, pressed]).toEqual([[[1, "shown"]], [[], [], [COULD_NOT]], [[], [], [COULD_NOT]], other, other]);
    });

    it("the same for an open row whose page failed: left open when the rows are ruled again, closed by a press, pressed: no frame is made", () => {
        const kept = again(pageFailed(shownOne(), 1), AGAIN);
        const pressed = rowPressed(rowPressed(kept, 1, 1n, knowing(AGAIN)), 1, 1n, knowing(AGAIN));
        expect([openOf(kept), openOf(pressed), framed(pressed), lines(pressed)]).toEqual([[[1, "failed"]], [], [], [COULD_NOT]]);
    });

    it("THE ROWS WERE NOT RULED AGAIN BETWEEN: a closed row that opened as it was drawn, pressed when Home may no longer frame its owner, opens nothing and says why; the row that was open stays open, its load the same", () => {
        const before = pageGreeted(rowPressed(two(), 1, 2n, knowing()), 1);
        // (`accounts` has left the account's list, and the store lists it: it is not one of the person's apps.)
        const pressed = rowPressed(before, 1, 1n, knowing({ dock: ["tokens"], lists: ["accounts"] }));
        expect([openOf(pressed), framesOf(pressed).map((frame) => frame.load), lines(pressed)]).toEqual([[[2, "shown"]], [1], ["Action 1 of 2 · @accounts is not one of your apps, so its page is not opened here.", 'Action 2 of 2 · @tokens ("Wallet")']]);
    });

    it("A ROW THAT A PRESS ON ANOTHER ROW CLOSES IS WHAT HOME KNOWS OF ITS OWNER NOW: left open when the rows were ruled again, its owner not known, it says that Home could not check once the other row is opened", () => {
        const drawn = showCame(noRows(), show([row(1, "auth-sig"), row(2, "accounts")]), now(T, { knows: knows(["auth-sig", "accounts"]) }));
        const kept = again(pageGreeted(rowPressed(drawn, 1, 1n, knowing({ dock: ["auth-sig", "accounts"] })), 1), AGAIN);
        const pressed = rowPressed(kept, 1, 2n, knowing(AGAIN));
        expect([openOf(kept), openOf(pressed), framed(pressed), lines(pressed)]).toEqual([[[1, "shown"]], [[2, "waiting"]], [[1, "accounts", 2]], [`Action 1 of 2 · ${COULD_NOT}`, "Action 2 of 2 · @accounts"]]);
    });
});

describe("what Home knows of an owner now: the list's wait, and then the tree's one rule for framing with its third state (knowsOf)", () => {
    const of = (app: string, facts: Facts = {}, listRead = true) => knowsOf(app, { listRead, known: known(facts) });

    it("WHILE THE ACCOUNT'S LIST IS NOT READ nothing is known of an app, though this device's copy has it: no frame is made from the copy. Home's own two wait for no list", () => {
        expect([of("accounts", {}, false), of(STORE_APP, {}, false)]).toEqual(["not-known", "may"]);
    });

    it("the list is read and Home may frame the app: it may", () => {
        expect(of("accounts")).toBe("may");
    });

    it("Home may not frame it as things are, and the chain has not said where its account stands: NOT KNOWN, which is not \"may not\"", () => {
        expect(of("shop")).toBe("not-known");
    });

    it("every reason is known not to hold (the store lists it; the chain has answered that the producers do not speak for its account; the name can be no account's): it may not", () => {
        expect([of("shop", { lists: ["shop"] }), of("shop", { others: ["shop"] }), of("Not An App", { none: ["Not An App"] })]).toEqual(["may-not", "may-not", "may-not"]);
    });

    it("THE ACCOUNT'S OWN AUTH SERVICE BEFORE THE ACCOUNTS SERVICE HAS ANSWERED FOR THE ACCOUNT IN USE IS NOT KNOWN, though nothing is left to ask of the store or the chain; once it has answered, that app may be framed, and another may not", () => {
        const facts = (auth: Facts["auth"]): Facts => ({ lists: ["auth-sig"], auth });
        expect([of("auth-sig", facts("not-kept")), of("auth-sig", facts({ answer: "auth-sig" })), of("auth-sig", facts({ answer: "auth-any" }))]).toEqual(["not-known", "may", "may-not"]);
    });

    it("A STACK OF ROLES THE FRAME HAS NOT CONFIRMED, the same: nothing is known of an app Home may not frame otherwise; confirmed, a service of the stack may be framed and another app may not. With no role in use there is no stack to wait for", () => {
        const facts = (confirmed: boolean): Facts => ({ lists: ["auth-sig", "polls"], stack: { confirmed, auth: ["auth-sig"] } });
        expect([of("auth-sig", facts(false)), of("polls", facts(false)), of("auth-sig", facts(true)), of("polls", facts(true)), of("auth-sig", { lists: ["auth-sig"] })]).toEqual(["not-known", "not-known", "may", "may-not", "may-not"]);
    });
});

describe("THE WAIT BEFORE A SHOW IS DRAWN: the account's list first, then the stack's confirmation, the accounts service, the store, then the chain, and no row before (showWaits)", () => {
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
     * A Home that keeps what it is answered, knows what main.ts would (the account's list is `accounts` and `tokens`),
     * draws by this file's events, and says what it was asked to do, in order. `lists`: the apps the store has named
     * from the start. `authIs`: the auth service of the account in use, as the accounts service says it (none: it has
     * none); `unanswered`: it has not said so yet, and `auth` is what asking it comes to (with none: it answers).
     * `stack`: a role is in use and the frame has not confirmed its stack: the stack's services, as it will.
     */
    const home = (
        answers: {
            store?: (app: string) => Promise<{ answer: string | null } | undefined>;
            chain?: (app: string) => Promise<{ answer: Standing } | undefined>;
            listRead?: boolean;
            lists?: string[];
            authIs?: string;
            unanswered?: boolean;
            auth?: () => Promise<boolean>;
            stack?: string[];
        } = {},
    ) => {
        const did: string[] = [];
        const storeLists = new Set<string>(answers.lists);
        const askedOf = new Set<string>();
        const standings = new Map<string, Standing>();
        let listRead = answers.listRead ?? true;
        let authKept = !answers.unanswered;
        let confirmed = false;
        const confirms: (() => void)[] = [];
        let state = noRows();
        const known = (): Known => ({
            inDock: (app) => ["accounts", "tokens"].includes(app),
            sessionAuth: authKept ? { answer: answers.authIs } : undefined,
            stack: { inUse: !!answers.stack, confirmed, auth: confirmed ? (answers.stack ?? []) : [] },
            networksOwn: (app) => networksOwnKnown({ listed: storeLists.has(app), offered: menuOffers(app), standing: standings.get(app) }),
        });
        const said = (): AskedOf => ({ account: () => true, storeNamed: (app) => storeLists.has(app), storeAsked: (app) => askedOf.has(app), storeAsking: () => false, offered: menuOffers, standing: (app) => standings.get(app) });
        const now = () => ({ listRead, known: known() });
        const waits = showWaits<string | null, Standing>({
            listRead: () => listRead,
            known,
            said,
            whenStack: (then) => {
                did.push("stack");
                confirms.push(then);
            },
            askAuth: () => {
                did.push("auth");
                return (answers.auth ?? (() => Promise.resolve(true)))().then((is) => {
                    // (As main.ts: the answer is kept before whoever asked goes on.)
                    if (is) authKept = true;
                    return is;
                });
            },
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
                state = ruledAgain(state, now());
            },
            held: (came) => {
                did.push(`held ${tag(came)}`);
                state = pageGone(state, came.page);
            },
            draw: (came) => {
                did.push(`draw ${tag(came)}`);
                state = showCame(state, came, { knows: (app) => knowsOf(app, now()), at: T, inFront: true });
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
            /** The frame confirms the stack in use. */
            confirm: () => {
                confirmed = true;
                for (const then of confirms.splice(0)) then();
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

    // (`auth-sig` is an app the store lists and no row of Home's menu offers: nothing is asked of the store or the
    // chain about it. Home may frame it only as the auth service of the account in use, or of an account on the stack.)

    it("THE ACCOUNT'S OWN AUTH SERVICE BEFORE THE ACCOUNTS SERVICE HAS ANSWERED FOR THE ACCOUNT IN USE: the show waits, the accounts service is asked as a page's arrival asks it, and NO ROW IS DRAWN BEFORE; when it has answered the row opens", async () => {
        const { did, waits, lines, open } = home({ lists: ["auth-sig"], authIs: "auth-sig", unanswered: true });
        waits.take(show([row(1, "auth-sig")]));
        const before = [[...did], lines()];
        await turn();
        expect([before, did, lines(), open()]).toEqual([[["held auth-sig", "auth"], []], ["held auth-sig", "auth", "draw auth-sig"], ["@auth-sig"], [[1, "waiting"]]]);
    });

    it("the accounts service answers for an account that is no longer the one in use: nothing of the show is drawn, and nobody else is asked", async () => {
        const { did, waits } = home({ unanswered: true, auth: () => Promise.resolve(false) });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        expect(did).toEqual([`held ${SHARED_AUTH}`, "auth"]);
    });

    it("the accounts service could not be asked (its asking fails): nothing is concluded; the show is drawn by what is known, and the row says that Home could not check", async () => {
        const { did, waits, lines } = home({ lists: ["auth-sig"], authIs: "auth-sig", unanswered: true, auth: () => Promise.reject(new Error("the accounts service did not answer")) });
        waits.take(show([row(1, "auth-sig")]));
        await turn();
        expect([did, lines()]).toEqual([["held auth-sig", "auth", "draw auth-sig"], ["Home could not check @auth-sig just now, so its page is not opened here."]]);
    });

    it("A STACK OF ROLES THE FRAME HAS NOT CONFIRMED: the show waits for the confirmation, and nobody is asked meanwhile; at the confirmation the row of the stack's service opens, and nobody is asked about an owner that is known by then", async () => {
        const { did, waits, lines, open, confirm } = home({ stack: [SHARED_AUTH] });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        const before = [[...did], lines()];
        confirm();
        await turn();
        expect([before, did, lines(), open()]).toEqual([[[`held ${SHARED_AUTH}`, "stack"], []], [`held ${SHARED_AUTH}`, "stack", `draw ${SHARED_AUTH}`], [`@${SHARED_AUTH}`], [[1, "waiting"]]]);
    });

    it("THE STACK'S ONE OWNER IS KNOWN AT THE CONFIRMATION, THE ACCOUNTS SERVICE NOT ANSWERED: the show is drawn at the confirmation, and the accounts service is not asked for it", async () => {
        const { did, waits, lines, open, confirm } = home({ stack: [SHARED_AUTH], unanswered: true, auth: () => deferred<boolean>().promise });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        confirm();
        await turn();
        expect([did, lines(), open()]).toEqual([[`held ${SHARED_AUTH}`, "stack", `draw ${SHARED_AUTH}`], [`@${SHARED_AUTH}`], [[1, "waiting"]]]);
    });

    it("THE ORDER ONCE THE LIST IS READ, WHICH IS A PAGE'S ARRIVAL'S FOR THESE: the stack's confirmation, then the accounts service, then the store and the chain about an owner that is still not known", async () => {
        const { did, waits, confirm } = home({ stack: [], unanswered: true });
        waits.take(show([row(1, SHARED_AUTH)]));
        await turn();
        const first = [...did];
        confirm();
        await turn();
        expect([first, did.slice(first.length)]).toEqual([[`held ${SHARED_AUTH}`, "stack"], ["auth", `store ${SHARED_AUTH}`, `keep store ${SHARED_AUTH}`, `chain ${SHARED_AUTH}`, `keep chain ${SHARED_AUTH}`, "settle", `draw ${SHARED_AUTH}`]]);
    });

    it("A SHOW WHOSE OWNERS HOME MAY FRAME AS THINGS ARE WAITS FOR NEITHER: drawn at the event, with the stack not confirmed and the accounts service not answered", () => {
        const { did, waits } = home({ stack: [], unanswered: true });
        waits.take(show([row(1, "accounts"), row(2, "symbol", false), row(3, "")]));
        expect(did).toEqual(["draw accounts,symbol,"]);
    });

    it("ANOTHER ACCOUNT (`clear`) while a show waits for the confirmation, or for the accounts service: what comes late draws nothing, and nobody is asked", async () => {
        const stack = home({ lists: ["auth-sig"], stack: ["auth-sig"], unanswered: true });
        stack.waits.take(show([row(1, "auth-sig")]));
        stack.waits.clear();
        stack.confirm();
        const auth = deferred<boolean>();
        const asked = home({ unanswered: true, auth: () => auth.promise });
        asked.waits.take(show([row(1, SHARED_AUTH)]));
        asked.waits.clear();
        auth.done(true);
        await turn();
        expect([stack.did, asked.did]).toEqual([["held auth-sig", "stack"], [`held ${SHARED_AUTH}`, "auth"]]);
    });

    it("a newer show for the page while the older waits for the confirmation, or for the accounts service: the older draws nothing, and nobody is asked for it", async () => {
        const stack = home({ lists: ["auth-sig"], stack: ["auth-sig"], unanswered: true });
        stack.waits.take(show([row(1, "auth-sig")]));
        stack.waits.take(show([row(2, "accounts")]));
        stack.confirm();
        const auth = deferred<boolean>();
        const asked = home({ unanswered: true, auth: () => auth.promise });
        asked.waits.take(show([row(1, SHARED_AUTH)]));
        asked.waits.take(show([row(2, "accounts")]));
        auth.done(true);
        await turn();
        expect([stack.did, asked.did]).toEqual([["held auth-sig", "stack", "draw accounts"], [`held ${SHARED_AUTH}`, "auth", "draw accounts"]]);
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

    /** The list stands where it stood when the row was opened. */
    const STILL = { was: 40, is: 40 };

    it("A PAGE'S LIST IS MOVED TO A ROW OF IT when that row's page is first shown, AND ONLY WHERE THAT PAGE IS IN FRONT: not for a page that is not in front, nor while no app's page is", () => {
        const first = frameSaid(loaded(), OWN, OWN, hello());
        expect([bringsToSight(first, 1, 1, STILL), bringsToSight(first, 1, 2, STILL), bringsToSight(first, 1, undefined, STILL)]).toEqual([true, false, false]);
    });

    it("WHERE THE PERSON SCROLLED TO IS THEIRS: a hello said again, a height, a page that left, a hello that is refused move nothing, under the page in front too", () => {
        expect(later().map((did) => bringsToSight(did, 1, 1, STILL))).toEqual([false, false, false, false]);
    });

    it("THE PERSON SCROLLED ON WHILE THE PAGE WAS WAITED FOR: the list no longer stands where it stood when the row was opened, further on or back at its top, and the page's first showing moves nothing; a list that stands there still is moved, at its top too", () => {
        const first = frameSaid(loaded(), OWN, OWN, hello());
        expect([bringsToSight(first, 1, 1, { was: 40, is: 41 }), bringsToSight(first, 1, 1, { was: 40, is: 0 }), bringsToSight(first, 1, 1, { was: 0, is: 0 })]).toEqual([false, false, true]);
    });
});

describe("WHERE THE KEYBOARD GOES when a draw takes away what held it (keysGoTo)", () => {
    /** A page's rows as they are drawn, with the tickets 1, 2, 3 and so on, in that order: each one's turn; undefined: the row opens nothing, and is no button. */
    const drawn = (...turns: RowPicture["at"][]): RowPicture[] => turns.map((at, i) => ({ ticket: BigInt(i + 1), app: "accounts", line: `row ${i + 1}`, ...(at ? { at } : {}) }));
    /** A page's rows as they are drawn, each a closed button: the ticket of each, in their order. */
    const buttons = (...tickets: number[]): RowPicture[] => tickets.map((ticket, i) => ({ ticket: BigInt(ticket), app: "accounts", line: `row ${i + 1}`, at: "closed" }));

    it("A ROW'S BUTTON HELD IT, AND THE SAME ROW STANDS AT ITS PLACE, A BUTTON AGAIN: the button at that place takes it, whatever its turn", () => {
        expect([keysGoTo(drawn("closed", "closed"), 0, "line", 1n), keysGoTo(drawn("closed", "shown", "closed"), 1, "line", 2n), keysGoTo(drawn("failed"), 0, "line", 1n)]).toEqual([0, 1, 0]);
    });

    it("A ROW'S BUTTON HELD IT, AND ANOTHER ROW STANDS AT ITS PLACE NOW, A BUTTON: the button at that place takes it all the same (a button hands the keyboard on by its place, whichever row is there)", () => {
        expect([keysGoTo(buttons(1, 3), 1, "line", 2n), keysGoTo(buttons(2, 3), 0, "line", 1n)]).toEqual([1, 0]);
    });

    it("A ROW'S BUTTON HELD IT, AND THE ROW AT ITS PLACE OPENS NOTHING NOW: the next row that is a button takes it, and no row before it", () => {
        expect([keysGoTo(drawn(undefined, "shown", undefined, "closed"), 0, "line", 1n), keysGoTo(drawn("closed", undefined, undefined, "closed"), 1, "line", 2n)]).toEqual([1, 3]);
    });

    it("and no row after it is a button: nothing takes it, though a row before it is one", () => {
        expect([keysGoTo(drawn("closed", undefined, undefined), 1, "line", 2n), keysGoTo(drawn("closed", undefined), 1, "line", 2n)]).toEqual([undefined, undefined]);
    });

    it("THE OWNER'S PAGE UNDER A ROW'S LINE HELD IT, ITS FRAME WAS TAKEN, AND ITS OWN ROW STANDS AT THAT PLACE STILL, A BUTTON: its own row's button takes it, whatever its turn", () => {
        expect([keysGoTo(drawn("closed"), 0, "page", 1n), keysGoTo(drawn("closed", "failed", "closed"), 1, "page", 2n)]).toEqual([0, 1]);
    });

    it("AN OWNER'S PAGE HELD IT, AND ANOTHER ROW STANDS AT ITS PLACE NOW, A BUTTON (the page that asked shows again without the action that page was for): NOTHING takes it, not that button and not the next", () => {
        expect([keysGoTo(buttons(1, 3), 1, "page", 2n), keysGoTo(buttons(2, 3), 0, "page", 1n)]).toEqual([undefined, undefined]);
    });

    it("AN OWNER'S PAGE HELD IT, AND ITS OWN ROW STANDS AT ANOTHER PLACE NOW (a row before it is gone, or one came before it): nothing takes it either, the rule looks at that one place", () => {
        expect([keysGoTo(buttons(2, 3), 1, "page", 2n), keysGoTo(buttons(1, 9, 2), 1, "page", 2n)]).toEqual([undefined, undefined]);
    });

    it("and its own row, at that place still, opens nothing now: nothing takes it, though the row after it is a button", () => {
        expect(keysGoTo(drawn(undefined, "closed"), 0, "page", 1n)).toBeUndefined();
    });

    it("THE PLACE THAT HELD IT HAS NO ROW NOW (the page shows fewer): nothing takes it", () => {
        expect([keysGoTo(drawn("closed"), 3, "line", 4n), keysGoTo(drawn("closed"), 3, "page", 4n), keysGoTo([], 0, "line", 1n)]).toEqual([undefined, undefined, undefined]);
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

    it("a record with the ticket 0 is not the broker's either (a ticket is a number from 1 on, by the record's own rule), and is dropped whole; the greatest ticket is read", () => {
        const nought = [...items(2), { ticket: 0n, app: accountNumber("tokens"), says: true }];
        const greatest = [{ ticket: 18446744073709551615n, app: accountNumber("tokens"), says: true }];
        expect([rowsRead({ items: nought }), rowsRead({ items: greatest })?.map((one) => one.ticket)]).toEqual([undefined, [18446744073709551615n]]);
    });

    it("an owner is named by the tree's one codec, and only a name an app's account can have is one: any other number spells none", () => {
        const none = [0n, accountNumber("accounts") + 1n, accountNumber("7up"), 17047781856039680768n, 18446744073709551615n];
        const read = rowsRead({ items: [accountNumber("accounts"), accountNumber(SHARED_AUTH), ...none].map((app, i) => ({ ticket: BigInt(i + 1), app, says: true })) });
        expect(read?.map((one) => one.app)).toEqual(["accounts", SHARED_AUTH, "", "", "", "", ""]);
    });

    it("THE DUMMY PAGE'S SAMPLE OWNERS, of its short states and of its long ones, are owners a record can name: each goes through the tree's codec and comes back itself (a number spells only a name whose code fits it)", () => {
        const owners = SAMPLE_CASTS.flatMap((cast) => [cast.first, cast.second, cast.quiet, cast.other, cast.unchecked]);
        const read = rowsRead({ items: owners.map((name, i) => ({ ticket: BigInt(i + 1), app: accountNumber(name), says: true })) });
        expect([owners.length, read?.map((one) => one.app)]).toEqual([10, owners]);
    });

    it("AN OWNER WHOSE NAME'S CODE DOES NOT FIT ITS NUMBER is an account Home cannot name, as things are: the name is one an app's account can have, and its number spells no such name back (nobody is asked for it)", () => {
        const long = "community-workshop-desk2";
        const number = accountNumber(long);
        const read = rowsRead({ items: [{ ticket: 1n, app: number, says: true }] });
        expect([appNamePattern.test(long), accountName(number) === long, read?.map((one) => one.app)]).toEqual([true, false, [""]]);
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

describe("THE OWNERS OF ACCOUNT AND SIGN-IN ACTIONS (accounts, auth-sig, profiles, and the two auth services a row of Home's menu offers), by Home's one rule for framing with the facts written out (arrive.ts `framing`, `networksOwnKnown`; grid.ts `gridList`; the menu's rows)", () => {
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
        // (As main.ts composes what it knows, `knownNow`: no role is in use, and the accounts service answered that the account has no auth service of its own.)
        const home: Known = { inDock: (app) => list.has(app), sessionAuth: { answer: undefined }, stack: { inUse: false, confirmed: false, auth: [] }, networksOwn: (app) => networksOwnKnown({ listed: listed(app), offered: menuOffers(app), standing: standing(app) }) };
        const state = showCame(noRows(), show(owners.map((app, i) => row(i + 1, app))), { knows: (app) => knowsOf(app, { listRead: true, known: home }), at: T, inFront: true });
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
