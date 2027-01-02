// STORED ACTIONS THAT AN APP'S PAGE HAS SHOWN: HOME'S ROWS UNDER THAT PAGE. This file is the rule, with no document
// and no clock, so that it is tested without a page (show-rows.test.ts). It is put into a document by
// show-rows-mount.ts. THE DUMMY PAGE HAS THAT (show-rows-mock.ts); HOME'S OWN PAGE DOES NOT YET.
//
// WHAT IT IS FOR. An app that keeps other apps' actions for later cannot say what one of them does: the words would
// be the asking app's own, about an action that is another app's. So its plugin has them SHOWN, and the supervisor
// tells Home, for the page that asked, one packed record (packages/shared-ui/lib/show-record.ts): for each stored
// action a ticket, the app the action belongs to, and whether that app says what its stored actions are. Nothing of
// an action is in the record.
//
// THE RULE OF THE SHOW: A STORED ACTION IS SHOWN ONLY IN ITS OWN APP'S PAGE. Under the page that asked Home draws
// ROWS, one a stored action, in the record's order. A row says WHERE a page of the owning app opens: that app's
// picture and Home's own name for it. A press opens the owning app's own page in a frame in the row, and that page
// says what the action does. A ROW NEVER NAMES OR DESCRIBES ITS ACTION: its words are the fixed sentences below
// (`ROW_WORDS`) and what fills them or stands beside them, which is only the row's place among the rows and the
// owning app (its account's name and, where arrive.ts `namedApp` gives it, the name its listing gives).
//
// A FRAME ONLY BY HOME'S ONE RULE FOR FRAMING (arrive.ts `framing`, by what main.ts knows: `knowsOf`; it says "may"
// exactly where `mayFrame` says yes). The owning app's page is entered as the account like any page under the dock,
// so a stored action is no way around "only an app the person has added is framed": a row whose owner Home may not
// frame opens nothing, and says so.
//
// ONE OPEN AT A TIME, AND BY THE PERSON'S PRESS. A press on a closed row opens it, where Home may frame its owner AT
// THE PRESS (`rowPressed`), and closes the row of the page that was open; a press on the open row closes it. A LIST
// OF ONE IS OPEN FROM THE START, with no press, only where the page that asked is in front and Home drew no list for
// that app less than `ASK_AGAIN_MS` before (`showCame`). THAT IS A FLOOR BETWEEN TWO DRAWS FOR ONE ASKING APP, AND NO
// MORE: an app's page decides when it shows, and a list of one that it shows is open at each draw that keeps the
// floor, its owner's page loaded anew with no press.
//
// EACH EVENT IS "STATE IN, STATE OUT" (`showCame`, `rowPressed`, `pageGreeted`, `pageFailed`, `waitOver`,
// `showOver`, `pageGone`, `allGone`, `ruledAgain`). What is drawn, and which frames there are, is read from the
// state (`pictureOf`, `framesOf`): a frame is made and taken away only to match that list, and nothing else decides
// that one exists. What a frame's load and its page's words do is ruled here too (`frameLoaded`, `frameSaid`), and
// when a list is moved to a row (`bringsToSight`), and where the keyboard goes when a draw takes away what held it
// (`keysGoTo`).
import { accountName } from "../../../../shared-ui/lib/account-codec.ts";
import { appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { type Show, ticketOf } from "../../../../shared-ui/lib/show-record.ts";
import { ASK_AGAIN_MS, type AskedOf, type Framing, namedApp, nextAsking, waitsForList } from "./arrive";
import { type Slot, askPage, posts, slotAsked, slotHello, slotLoaded } from "./slot";
import { type Known, frameGoes, framingOf } from "./what-goes";

/**
 * THE MOST ROWS HOME DRAWS FOR ONE PAGE: the most stored actions the broker holds open for the shows of one asking
 * app (rust/psibase_broker/src/show.rs `MAX_OPEN_TICKETS_OF_ONE_APP`). A record of more is not the broker's.
 */
export const MOST_ROWS = 32;

/**
 * THE HEIGHT OF A ROW'S FRAME (px). The page in it is another app's, of another origin: Home cannot measure it, so
 * the page says how tall it is and the frame is made that tall, held between these two. A page taller than the most
 * scrolls inside its frame. (The form of the approval sheet's height: ask-sheet.ts.)
 */
export const ROW_FRAME = { least: 120, most: 480 } as const;

/** What a page said its height is, as the frame's: a finite number above nought, up to a whole pixel, within the bounds. Undefined: anything else, which leaves the frame as it is. */
export const frameHeight = (said: unknown): number | undefined =>
    typeof said === "number" && Number.isFinite(said) && said > 0 ? Math.min(Math.max(Math.ceil(said), ROW_FRAME.least), ROW_FRAME.most) : undefined;

/**
 * THE PATH OF THE OWNING APP'S PAGE THAT SHOWS ONE STORED ACTION, at that app's own origin. HOME'S OWN: a fixed page
 * and the ticket's number, every digit of it (a ticket is a whole number of 64 bits, more than a page's number holds
 * exactly). Nothing a page said is in it.
 */
export const showPath = (ticket: bigint): string => `/show.html?ticket=${ticket.toString(10)}`;

/**
 * THE SENTENCES OF A ROW, Home's own. `named`: the app as Home's sentences name it, the account first (arrive.ts
 * `namedApp`); `app`: its account alone.
 */
export const ROW_WORDS = {
    /** A row's place in a list of several. A list of one has none. */
    place: (i: number, n: number): string => `Action ${i} of ${n}`,
    /** Between the place and what follows it. */
    then: " · ",
    doesNotSay: (named: string): string => `${named} does not say what this does.`,
    notYours: (app: string): string => `@${app} is not one of your apps, so its page is not opened here.`,
    /** Home could not ask the store or the chain about the app: nothing is concluded, so "is not one of your apps" is not said. */
    unchecked: (app: string): string => `Home could not check @${app} just now, so its page is not opened here.`,
    noName: "This action belongs to an account Home cannot name. Nothing says what it does.",
    /** Under the label of an open row whose page never came up, or left. */
    failed: (app: string): string => `@${app} could not show this here.`,
    /** The frame's `title`: the frame's name, not drawn. */
    title: (app: string): string => `@${app}'s own page: what this action does`,
} as const;

/**
 * WHAT HOME KNOWS OF AN OWNER NOW: THE LIST'S WAIT, AND THEN THE TREE'S ONE THREE-STATE RULE FOR FRAMING (arrive.ts
 * `framing`, by what main.ts knows: what-goes.ts `Known`, `framingOf`). "may": it may frame a page of it. "may-not":
 * every reason to frame it is known not to hold. "not-known": none is known to hold, and one is not known: the
 * account's list is not read (nothing is concluded from this device's copy: arrive.ts `waitsForList`), the accounts
 * service has not answered for the account in use, the frame has not confirmed the stack in use, or the chain has not
 * said where the app's account stands. NOT KNOWN IS NOT "MAY": no frame is made.
 */
export type Knows = Framing;
export const knowsOf = (app: string, now: { listRead: boolean; known: Known }): Knows => (waitsForList(app, now.listRead) ? "not-known" : framingOf(app, now.known));

/** One stored action as the record says it: its ticket; its owner's account name, "" where the number spells none; whether the owner says what a stored action is. */
export type RowRead = { ticket: bigint; app: string; says: boolean };

/**
 * THE ROWS OF A RECORD, in its order. An owner is named through the tree's one codec, and only a name an app's
 * account can have is one (as everywhere an app is framed): any other number spells none. AN ACCOUNT WHOSE NAME'S
 * CODE DOES NOT FIT ITS NUMBER HAS A NUMBER THAT SPELLS NONE TOO: it is an account's all the same, not yet asked of
 * the accounts service, and its row says that Home cannot name the account.
 * UNDEFINED: THE RECORD IS NOT THE BROKER'S AND IS DROPPED WHOLE: it holds more rows than `MOST_ROWS`, or a number
 * that is no ticket (the record's own rule, `ticketOf`: a ticket is from 1 on), or one ticket twice (a broker gives
 * a number once in its host's run, so no record of its holds one twice; among the rows of one show a row is known by
 * it).
 */
export const rowsRead = (show: Pick<Show, "items">): RowRead[] | undefined => {
    if (show.items.length > MOST_ROWS || show.items.some((item) => ticketOf(item.ticket.toString(10)) === undefined)) return undefined;
    const rows = show.items.map((item) => {
        const name = accountName(item.app);
        return { ticket: item.ticket, app: appNamePattern.test(name) ? name : "", says: item.says };
    });
    return new Set(rows.map((row) => row.ticket)).size === rows.length ? rows : undefined;
};

/**
 * WHAT A ROW IS, decided in this order: the number spells no name; the owner does not say what its stored actions
 * are; Home may not frame the owner ("unchecked": and nothing is concluded, it could not ask); else IT OPENS.
 * Only a row that opens ever has a frame.
 */
export type RowIs = "no-name" | "does-not-say" | "not-yours" | "unchecked" | "opens";
const isOf = (row: RowRead, knows: (app: string) => Knows): RowIs => {
    if (!row.app) return "no-name";
    if (!row.says) return "does-not-say";
    const known = knows(row.app);
    return known === "may" ? "opens" : known === "not-known" ? "unchecked" : "not-yours";
};

/**
 * A row as Home keeps it. `open`: the row is open; none: it is closed (and a row that does not open never has one).
 * `load`: which opening it is, counted over every row: each opening is a load of its own, in a frame of its own.
 * `at`: its page has not said hello yet ("waiting": nothing of it is drawn), is shown, or "failed" (its wait ran out,
 * or it left: nothing of it is drawn again, and no frame is kept for it).
 */
export type Row = RowRead & { is: RowIs; open?: { load: number; at: "waiting" | "shown" | "failed" } };
/** One page's show: the page that asked (Home's number for it), its app, the channel the show came on, the rows. */
export type Shown = { page: number; app: string; channel: string; rows: Row[] };
/**
 * EVERYTHING HOME KEEPS OF SHOWS. `pages`: ONE SHOW FOR A PAGE, THE LATEST. `drew`: when Home last drew a list,
 * KEPT BY THE ASKING APP (a page that loads itself anew is a new page, and is the same app). `loads`: how many times
 * a row was opened.
 */
export type ShowRows = { pages: Shown[]; drew: Record<string, number>; loads: number };
export const noRows = (): ShowRows => ({ pages: [], drew: {}, loads: 0 });

const closed = (row: Row): Row => ({ ticket: row.ticket, app: row.app, says: row.says, is: row.is });

/** A show as it comes: the page that asked, its app, the channel, the rows as read (`rowsRead`). */
export type ShowCame = { page: number; app: string; channel: string; rows: RowRead[] };

/**
 * A SHOW COMES. The page's rows ARE these: what it had is gone. No rows: the page has none.
 * ONE ROW, AND IT OPENS: it is open from the start IF the page that asked is in front (`inFront`: a page the person
 * is not looking at has no other app's page loaded for it) AND Home drew no list for that APP less than
 * `ASK_AGAIN_MS` before. Otherwise every row is closed. Two times compared at the event; nothing runs on a clock.
 * THE TIME OF THIS DRAW IS KEPT wherever the list is not empty, also where its one row was drawn closed: a page that
 * shows every second never gets an open row.
 */
export const showCame = (state: ShowRows, show: ShowCame, now: { knows: (app: string) => Knows; at: number; inFront: boolean }): ShowRows => {
    const others = state.pages.filter((one) => one.page !== show.page);
    if (!show.rows.length) return { ...state, pages: others };
    const last = state.drew[show.app];
    const rows: Row[] = show.rows.map((row) => ({ ...row, is: isOf(row, now.knows) }));
    const byItself = rows.length === 1 && rows[0].is === "opens" && now.inFront && !(last !== undefined && now.at - last < ASK_AGAIN_MS);
    const loads = byItself ? state.loads + 1 : state.loads;
    if (byItself) rows[0] = { ...rows[0], open: { load: loads, at: "waiting" } };
    return { pages: [...others, { page: show.page, app: show.app, channel: show.channel, rows }], drew: { ...state.drew, [show.app]: now.at }, loads };
};

/**
 * A ROW IS PRESSED. `now`: what Home knows AT THE PRESS, as `knowsOf` is handed it. A PRESS OPENS BY THAT, not by
 * what the row was before: whether the press or `ruledAgain` came first decides nothing, FOR A ROW THAT WAS RULED
 * ONE THAT OPENS; a row ruled one that opens nothing takes no press, whatever Home knows now.
 * A row that does not open: nothing. The open row: closed. A closed row whose owner Home may frame now: it is open,
 * as a new load, AND THE ROW THAT WAS OPEN IS CLOSED. A closed row whose owner Home may not frame now, or does not
 * know: nothing opens, no frame is made, and no other row changes.
 * A ROW THAT THE PRESS LEAVES CLOSED (the row pressed, or the one closed for it) IS WHAT HOME KNOWS OF ITS OWNER NOW,
 * as a row that is not open is after `ruledAgain`.
 */
export const rowPressed = (state: ShowRows, page: number, ticket: bigint, now: { listRead: boolean; known: Known }): ShowRows => {
    const shown = state.pages.find((one) => one.page === page);
    const row = shown?.rows.find((one) => one.ticket === ticket);
    const knows = (app: string) => knowsOf(app, now);
    const shut = (one: Row): Row => ({ ...closed(one), is: isOf(one, knows) });
    if (!shown || !row || row.is !== "opens") return state;
    const opens = !row.open && isOf(row, knows) === "opens";
    const loads = opens ? state.loads + 1 : state.loads;
    const others = (one: Row): Row => (opens && one.open ? shut(one) : one);
    const rows = shown.rows.map((one): Row => (one !== row ? others(one) : opens ? { ...closed(one), open: { load: loads, at: "waiting" } } : shut(one)));
    return { ...state, loads, pages: state.pages.map((one) => (one === shown ? { ...shown, rows } : one)) };
};

/** Every row, with the one of that load changed. */
const withLoad = (state: ShowRows, load: number, change: (open: NonNullable<Row["open"]>) => NonNullable<Row["open"]>): ShowRows => ({
    ...state,
    pages: state.pages.map((shown) => ({ ...shown, rows: shown.rows.map((row) => (row.open?.load === load ? { ...row, open: change(row.open) } : row)) })),
});

/** THE OPEN ROW'S PAGE SAID HELLO (slot.ts decided that it did): it is shown. Only a page that waits is. */
export const pageGreeted = (state: ShowRows, load: number): ShowRows => withLoad(state, load, (open) => (open.at === "waiting" ? { ...open, at: "shown" } : open));

/** IT LEFT, OR ITS HELLO WAS REFUSED (`frameLoaded`, `frameSaid`): failed, also where it was shown before. The row stays open, and says so. */
export const pageFailed = (state: ShowRows, load: number): ShowRows => withLoad(state, load, (open) => ({ ...open, at: "failed" }));

/** THE WAIT FOR A LOAD'S HELLO RAN OUT: failed, where its page still waits. A page that is shown stays shown, and a load that is no row's any more is nothing. */
export const waitOver = (state: ShowRows, load: number): ShowRows => withLoad(state, load, (open) => (open.at === "waiting" ? { ...open, at: "failed" } : open));

/** THE SHOW IS OVER on a channel (the page closed it; its host is another): the page's rows go WHERE THEY ARE THAT CHANNEL'S. */
export const showOver = (state: ShowRows, page: number, channel: string): ShowRows => ({ ...state, pages: state.pages.filter((one) => !(one.page === page && one.channel === channel)) });

/** THE PAGE THAT ASKED IS GONE: it has no rows. */
export const pageGone = (state: ShowRows, page: number): ShowRows => ({ ...state, pages: state.pages.filter((one) => one.page !== page) });

/**
 * ANOTHER ACCOUNT, OR NOBODY: no rows, and no time kept of a draw. THE COUNT OF LOADS GOES ON: a load's number is
 * never another load's, so what comes late for a frame of before (its wait running out) finds no row.
 */
export const allGone = (state: ShowRows): ShowRows => ({ ...noRows(), loads: state.loads });

/**
 * WHAT HOME MAY FRAME CHANGED (the account's list was read again; an answer was kept; the stack in use is confirmed,
 * or is being confirmed again). `now`: what Home knows now, as `knowsOf` is handed it.
 * AN OPEN ROW IS CLOSED, AND ITS FRAME TAKEN, EXACTLY WHERE A LOADED FRAME OF ITS OWNER GOES (what-goes.ts
 * `frameGoes`: the one rule for when a loaded frame is taken away), and is what Home knows of its owner from then
 * on. Otherwise it is left as it is, its load and its page the same: also where its owner is not known just now, as
 * a service of the stack that is being confirmed again.
 * A ROW THAT IS NOT OPEN IS WHAT HOME KNOWS OF ITS OWNER NOW (`knowsOf`); one that opens now is closed until it is
 * pressed.
 */
export const ruledAgain = (state: ShowRows, now: { listRead: boolean; known: Known }): ShowRows => {
    const knows = (app: string) => knowsOf(app, now);
    return {
        ...state,
        pages: state.pages.map((shown) => ({
            ...shown,
            rows: shown.rows.map((row): Row => (row.open && !frameGoes(row.app, now.known) ? row : { ...closed(row), is: isOf(row, knows) })),
        })),
    };
};

/** A frame there is: for which opening, under which page, whose page it is, the ticket, the path Home starts and the frame's title. */
export type ShowFrame = { load: number; page: number; app: string; ticket: bigint; path: string; title: string };
/**
 * THE FRAMES THERE ARE: one for each open row whose page waits or is shown, and none else. A row whose page failed
 * has none: a document that never greeted, or left, is not kept running under a row.
 */
export const framesOf = (state: ShowRows): ShowFrame[] =>
    state.pages.flatMap((shown) =>
        shown.rows.flatMap((row) => (row.open && row.open.at !== "failed" ? [{ load: row.open.load, page: shown.page, app: row.app, ticket: row.ticket, path: showPath(row.ticket), title: ROW_WORDS.title(row.app) }] : [])),
    );

/**
 * WHAT HOME DOES ABOUT A FRAME after its load, or after what its page said. `slot`: the frame's slot from now on
 * (slot.ts). `word`: the word of its load is posted to it, for the owner's origin only. `tall`: its frame is made
 * that tall. `now`: its page is shown from now on ("greeted"), or could not show this ("failed"). `first`: this is
 * the hello by which its page is FIRST shown in this load (a hello said again is "greeted" and no first showing).
 */
export type FrameDid = { slot: Slot; word?: string; tall?: number; now?: "greeted" | "failed"; first?: true };

/**
 * WHETHER A PAGE'S LIST IS MOVED TO A ROW OF IT, so that the page under the row's line is in sight where the list
 * scrolls (each page's list scrolls by itself, and keeps its place while another page's is the one drawn): ONCE,
 * when that row's page is first shown, only where the rows of the page that asked (`page`) are the ones drawn
 * (`front`: the page in front; undefined: no app's page is), AND ONLY WHERE THE LIST STANDS WHERE IT STOOD WHEN THE
 * ROW WAS OPENED (`place`: how far the list was scrolled then, and is now). WHERE THE PERSON SCROLLED TO IS THEIRS:
 * whoever scrolled on while the page was waited for is left there, and a height, a hello said again, a page that
 * failed, and anything of a list that is not in front move nothing.
 * THE ONE MOVE BELONGS TO THE FIRST SHOWING, AND THAT IS A CHOICE: a row whose page is first shown while its list is
 * not the one drawn is NOT brought into sight when its page comes to the front later; where the person left that
 * list is theirs. WHAT IS COMPARED is how far the list is scrolled at two moments, not what the person did: a place
 * the browser changed between them reads as the person's, and the list is left; and a person who scrolled away and
 * back to where the list stood reads as one who did not scroll, and the list IS moved.
 */
export const bringsToSight = (did: FrameDid, page: number, front: number | undefined, place: { was: number; is: number }): boolean => did.first === true && page === front && place.was === place.is;

/**
 * A ROW'S FRAME LOADED. It is a slot of its own, as an approval page's frame is (slot.ts `slotMade`, with a fresh
 * word and the path Home starts, `showPath`): at its FIRST load the word of that load is posted; ANY LATER LOAD is
 * the page's own doing (it left, or loaded itself anew), and it failed.
 */
export const frameLoaded = (slot: Slot): FrameDid => {
    const next = slotLoaded(slot);
    const word = posts(next);
    return word === undefined ? { slot: next, now: "failed" } : { slot: next, word };
};

/**
 * THE PAGE IN A ROW'S FRAME SAID SOMETHING (`said`, from that frame's own window, by a document of `origin`; `own`
 * is the owner's origin). Only a document of the owner's origin is heard, and only these three:
 *   - `ask-word`: it is given the word of its load, by slot.ts's rule for who may still ask;
 *   - `hello`: taken only with the word of its load and the path Home started; then it is shown, and answered
 *     (each time it says so, as an approval page is). The word with another path is refused, also from a page
 *     that was shown: it failed;
 *   - `height`: how tall its frame is, within the bounds (`frameHeight`).
 * NOTHING ELSE IT SAYS IS ACTED ON: it has no place in the address, opens nothing and goes nowhere.
 */
export const frameSaid = (slot: Slot, origin: string, own: string, said: unknown): FrameDid => {
    const m = said as { dock?: unknown; type?: unknown; word?: unknown; path?: unknown; height?: unknown } | null;
    if (origin !== own || !m || m.dock !== 1) return { slot };
    if (m.type === "ask-word") {
        const word = slotAsked(slot, origin, own);
        return word === undefined ? { slot } : { slot, word };
    }
    if (m.type === "height") {
        const tall = frameHeight(m.height);
        return tall === undefined ? { slot } : { slot, tall };
    }
    if (m.type !== "hello") return { slot };
    const next = slotHello(slot, origin, own, m.word, m.path);
    // (A hello that is nothing leaves the slot the one it was: slot.ts hands that very slot back.)
    if (next === slot) return { slot };
    if (askPage(next) !== "shown") return { slot: next, now: "failed" };
    return slot.greeted ? { slot: next, now: "greeted" } : { slot: next, now: "greeted", first: true };
};

/**
 * A ROW AS IT IS DRAWN. `app`: the owner, for its picture as Home draws an app; "" where Home cannot name it.
 * `line`: the row's ONE line: its place in a list of several, then the app as Home names it (a row that opens) or the
 * sentence that says why nothing opens; a list of one has no place. `at`: a row that opens is "closed", or open with
 * its page waiting, shown or failed; none: the row opens nothing, is no button, and is drawn as not offered.
 * `under`: what stands under the line of an open row whose page failed. `load`: the open row's frame (`framesOf`).
 */
export type RowPicture = { ticket: bigint; app: string; line: string; at?: "closed" | "waiting" | "shown" | "failed"; under?: string; load?: number };
/** THE ROWS OF ONE PAGE, as drawn. `name`: what the app's listing calls it, as Home knows it ("": it knows none). */
export const pictureOf = (state: ShowRows, page: number, name: (app: string) => string): RowPicture[] => {
    const rows = state.pages.find((one) => one.page === page)?.rows ?? [];
    return rows.map((row, i) => {
        const place = rows.length > 1 ? `${ROW_WORDS.place(i + 1, rows.length)}${ROW_WORDS.then}` : "";
        if (row.is === "no-name") return { ticket: row.ticket, app: "", line: `${place}${ROW_WORDS.noName}` };
        if (row.is === "does-not-say") return { ticket: row.ticket, app: row.app, line: `${place}${ROW_WORDS.doesNotSay(namedApp(row.app, name(row.app)))}` };
        if (row.is === "not-yours") return { ticket: row.ticket, app: row.app, line: `${place}${ROW_WORDS.notYours(row.app)}` };
        if (row.is === "unchecked") return { ticket: row.ticket, app: row.app, line: `${place}${ROW_WORDS.unchecked(row.app)}` };
        const line = `${place}${namedApp(row.app, name(row.app))}`;
        if (!row.open) return { ticket: row.ticket, app: row.app, line, at: "closed" };
        if (row.open.at === "failed") return { ticket: row.ticket, app: row.app, line, at: "failed", under: ROW_WORDS.failed(row.app) };
        return { ticket: row.ticket, app: row.app, line, at: row.open.at, load: row.open.load };
    });
};

/**
 * WHICH ELEMENT A DRAWN ROW IS, as a word: the same word, the same element. What is made once with a row's element is
 * in it: the ticket its frame is started for, its owner (the owner's picture), and ITS KIND: a row that opens is a
 * button, and one that opens nothing is none, so a row whose kind is another is made again. ITS TURN IS NOT IN IT: a
 * row that opens is one element whether it is closed or open, its page waited for, shown or failed, so its frame
 * stays in the element it was put into (a frame that is moved in the document loads again). A ROW WHOSE KIND IS
 * ANOTHER HAS NO FRAME JUST THEN: only a row that opens has one; where it stops opening the rule has closed it
 * (`ruledAgain`) or it is a new show's (`showCame`), and where it opens now its frame is yet to be made.
 */
export const elementOf = (row: RowPicture): string => `${row.ticket}:${row.app}:${row.at ? "opens" : "opens nothing"}`;

/**
 * WHERE THE KEYBOARD GOES WHEN A DRAW TAKES AWAY WHAT HELD IT. `rows`: the page's rows as they are drawn now. `at`:
 * the place in them, from 0, where the row that held it stood. `held`: that row's button ("line": the row's element
 * was made again, `elementOf`, or is gone), or the owner's page under its line ("page": its frame was taken).
 * `ticket`: the ticket of the row that held it.
 * A BUTTON HELD IT: the button at that place now, WHICHEVER ROW STANDS THERE; where the row there is no button, THE
 * NEXT ROW THAT IS A BUTTON.
 * AN OWNER'S PAGE HELD IT: the button at that place ONLY WHERE THE ROW THERE IS THAT PAGE'S OWN ROW, the row of the
 * same ticket, and a button.
 * Else NOTHING (undefined): the keyboard is left where the browser puts it. A row that opens nothing is never made
 * to take the keyboard, and no row before that place takes it.
 * A LIMIT: FROM AN OWNER'S PAGE THE RULE LOOKS AT THAT ONE PLACE. Where the page's own row stands at another place
 * now, it takes nothing: no row is handed the keyboard, though that row, where it is a button, is the one whose
 * press would open the page of the same stored action again.
 * WHY THE TWO DIFFER. Space and Enter press the button that holds the keyboard, and a press of a row's button opens
 * that row's page where the row is closed and Home may frame its owner at the press, and closes the row where it is
 * open (`rowPressed`). AT ONE HAND-OVER the keyboard therefore goes from an owner's page to the button of the row
 * that has that page's ticket, where it stands at that place, or to no row. WITHIN ONE HOST'S SHOWS that row is the
 * page's own stored action's, a number being given once in a host's run: the keyboard does not go to the row of
 * another stored action, where the next Space or Enter could open a page nobody asked for. A button hands it on BY
 * ITS PLACE, and to no row before that place. To the button at that place: the keyboard stays at the place where it
 * was. Else to the next row that is a button: that is where the key that goes from one control to the next would
 * take it from that place, within these rows.
 * A LIMIT: A BUTTON THAT TOOK THE KEYBOARD FROM ITS ROW'S PAGE IS A BUTTON LIKE ANY OTHER at the next draw that
 * takes it away: it hands the keyboard on by its place. So two draws between which the person moves the keyboard
 * nowhere (one takes the page while its row stays a button at its place; the next is a show without that stored
 * action) can bring the keyboard to the button of another stored action's row, which the next Space or Enter then
 * presses.
 * A LIMIT: THE RULE COMPARES A TICKET'S NUMBER ALONE, AND A NUMBER IS ONE HOST'S. A broker gives a number once in
 * its host's run and every host numbers its tickets from 1; a show as this rule is handed it holds no host's number
 * (`ShowCame`, `Shown`, `ShowFrame`). So where another host's show is drawn over the rows of the host before it, the
 * row at that place can have the number of the page that held the keyboard and be another stored action's: the
 * keyboard can come to rest on the button of another stored action's row. It is to be settled before Home's page
 * draws rows (only the dummy page draws them, and its numbers are its own).
 * THE CASES ABOVE IN WHICH A ROW KEEPS ITS NUMBER FROM ONE SHOW TO THE NEXT ARE THE RULE'S AND THE DUMMY PAGE'S OWN:
 * one host's broker gives every show new numbers, so under its records a new show hands the keyboard from an
 * owner's page to no row, and from a button by its place.
 * WHY THE TICKET says which row it is: among the rows of one show a row is known by its ticket (`rowsRead`: no
 * ticket is in a record twice, and `rowPressed` finds a row by it), and an owner's page is started for one ticket
 * (`showPath`). `elementOf`'s word is not what is compared: it says which ELEMENT a row is, and the same row is
 * another element where its kind is another.
 */
export const keysGoTo = (rows: RowPicture[], at: number, held: "line" | "page", ticket: bigint): number | undefined => {
    if (rows[at]?.at && (held === "line" || rows[at].ticket === ticket)) return at;
    const next = held === "line" ? rows.findIndex((row, i) => i > at && !!row.at) : -1;
    return next < 0 ? undefined : next;
};

/** What `showWaits` is handed. `S`: the store's answer about one app; `C`: the chain's about one account. */
export type WaitDoings<S, C> = {
    /** Whether the account's own list is read since Home started as it (arrive.ts `waitsForList`). */
    listRead(): boolean;
    /** What Home knows NOW of the reasons a page may be framed by (main.ts `knownNow`). */
    known(): Known;
    /** What the store and the chain have said of an app, as kept NOW (arrive.ts `nextAsking`). */
    said(): AskedOf;
    /** THE STACK IN USE IS NOT CONFIRMED: `then` is called when the frame has confirmed it. The wait a page's arrival makes. */
    whenStack(then: () => void): void;
    /** THE ACCOUNTS SERVICE IS ASKED for the auth service of the account in use, and its answer kept: the one asking a page's arrival makes. True: it is answered; false: that account is no longer the one in use. */
    askAuth(): Promise<boolean>;
    /** THE STORE IS ASKED whether it lists `app`. `{ answer }`, which may be "it does not"; undefined: it could not be asked. The one asking a page's would be, whoever else wants it. */
    askStore(app: string): Promise<{ answer: S } | undefined>;
    /** The store's answer is kept, as a page's asking keeps it. */
    keepStore(app: string, answer: S): void;
    /** THE CHAIN IS ASKED where the account of `app` stands. Undefined: it could not be asked. */
    askChain(app: string): Promise<{ answer: C } | undefined>;
    keepChain(app: string, answer: C): void;
    /** An answer was kept: what waited for it is decided (main.ts `settle`). */
    settle(): void;
    /** THE SHOW WAITS: nothing of it is drawn yet, and the page's rows of before are taken away (the broker ended their tickets when this show came). */
    held(show: ShowCame): void;
    /** THE SHOW IS DRAWN, by what Home knows now (`showCame`). */
    draw(show: ShowCame): void;
};

/**
 * THE WAIT BEFORE A SHOW IS DRAWN. Whether a row opens rests on what Home may frame, and Home has some of the
 * answers that rests on only once somebody asked or waited for them. Drawn at once, a row would say "is not one of
 * your apps" of the account's own sign-in page, or of a page of the network's own, by the order of what the person
 * did before. So `take(show)` WAITS FOR WHAT THE RULE FOR FRAMING CALLS NOT KNOWN (`knowsOf`), for the DISTINCT
 * owners of the rows that say and have a name. THE WAITS AND THE ASKINGS ARE THE ONES A PAGE'S ARRIVAL MAKES (main.ts
 * `show`); THE LIST'S WAIT COMES FIRST HERE, and third in an arrival (after the stack and the accounts service):
 *
 *   - for the account's list to be read, as a frame does (`listRead()` says that it is);
 *   - then, where an owner is not known: for the frame to confirm the stack in use (`whenStack`); then, WHERE AN
 *     OWNER IS STILL NOT KNOWN AFTER THAT, for the accounts service's answer about the account in use (`askAuth`);
 *     then, about each owner that is still not known, the store and then the chain, the same two questions in the
 *     same order as for a page, each answer kept as for a page, and then what waited is settled;
 *   - and then has the show drawn. A SHOW WHOSE OWNERS ARE ALL KNOWN IS DRAWN AT THE EVENT, with no wait, and so is a
 *     show of nothing.
 *
 * WHILE IT WAITS nothing of the new show is drawn (`held`). A NEWER SHOW FOR THE PAGE, THE PAGE GONE, ITS SHOW OVER,
 * ANOTHER ACCOUNT: the waiting one draws nothing. An answer that comes for it is still kept (it is the network's
 * word about the account), except after `clear`: it is kept for nobody then.
 * THE ACCOUNTS SERVICE ANSWERED FOR AN ACCOUNT THAT IS NO LONGER THE ONE IN USE: the show is not that account's, and
 * draws nothing.
 * COULD NOT BE ASKED: nothing is kept and nothing concluded; the show is drawn by what is known, and the owner's row
 * says that Home could not check (`knowsOf`: it is still not known). Nothing asks again by itself: the page's next
 * show asks anew.
 */
export const showWaits = <S, C>(d: WaitDoings<S, C>) => {
    /** The show of each page that waits, the newest for the page. `forList`: it waits for the account's list to be read, and nobody is asked for it yet. */
    const waiting = new Map<number, { show: ShowCame; forList: boolean }>();
    /** The load of Home the askings are for: another after `clear`. */
    let load = 0;
    /** The owners whose page a row could open: of the rows that say and have a name, each once. */
    const owners = (show: ShowCame): string[] => [...new Set(show.rows.filter((row) => row.says && row.app).map((row) => row.app))];
    /** One question. Undefined: it could not be asked (an asking that fails is that), or the answer is for a load that is over. */
    const put = async <A>(mine: number, question: () => Promise<{ answer: A } | undefined>): Promise<{ answer: A } | undefined> => {
        let said: { answer: A } | undefined;
        try {
            said = await question();
        } catch {
            said = undefined;
        }
        return mine === load ? said : undefined;
    };
    /** The two questions about one owner. Whether anything was kept. */
    const ask = async (app: string, mine: number): Promise<boolean> => {
        let kept = false;
        // THE STORE, THEN THE CHAIN: at most the two questions. `next`: the one that is still open.
        for (let turn = 0; turn < 2; turn++) {
            const next = nextAsking(app, d.said());
            if (!next) break;
            if (next === "store") {
                const said = await put(mine, () => d.askStore(app));
                if (!said) break;
                d.keepStore(app, said.answer);
            } else {
                const said = await put(mine, () => d.askChain(app));
                if (!said) break;
                d.keepChain(app, said.answer);
            }
            kept = true;
        }
        return kept;
    };
    /** The list is read: the show is drawn, at once where every owner is known, else when what is not known was waited and asked for. */
    const go = (show: ShowCame): void => {
        /** The owners of which the rule for framing says "not known", as things are when this is asked. */
        const open = () => owners(show).filter((app) => framingOf(app, d.known()) === "not-known");
        /** The show waits no longer, and is drawn. */
        const drawn = (): void => {
            waiting.delete(show.page);
            d.draw(show);
        };
        if (!open().length) return drawn();
        // (A show that waited for the list is held already.)
        if (waiting.get(show.page)?.show !== show) d.held(show);
        waiting.set(show.page, { show, forList: false });
        const mine = load;
        /** The show is still the one its page waits with, in this load of Home. */
        const still = () => mine === load && waiting.get(show.page)?.show === show;
        /** THE STORE, THEN THE CHAIN, about each owner that is still not known; then the show is drawn. */
        const askOwners = (): void =>
            void Promise.all(open().map((app) => ask(app, mine))).then((kept) => {
                // (Nothing is settled for a load that is over: what was kept in it was kept before it ended.)
                if (mine !== load) return;
                if (kept.some((one) => one)) d.settle();
                if (waiting.get(show.page)?.show === show) drawn();
            });
        /**
         * THE ACCOUNTS SERVICE, where its answer for the account in use is not kept; then the owners. IT LOOKS AGAIN
         * FIRST: after the stack's confirmation every owner may be known, and then nobody is asked.
         */
        const askAuth = (): void => {
            if (!open().length) return drawn();
            if (d.known().sessionAuth) return askOwners();
            void put(mine, async () => ({ answer: await d.askAuth() })).then((said) => {
                if (!still()) return;
                // (Answered, for an account that is no longer the one in use: the show is not that account's.)
                if (said && !said.answer) return void waiting.delete(show.page);
                askOwners();
            });
        };
        // THE STACK IN USE, where the frame has not confirmed it: the show goes on at the confirmation.
        const stack = d.known().stack;
        if (stack.inUse && !stack.confirmed) return d.whenStack(() => void (still() && askAuth()));
        askAuth();
    };
    return {
        /** A show comes for a page: the one that waited for the page waits no longer, and draws nothing. */
        take: (show: ShowCame): void => {
            if (!owners(show).some((app) => waitsForList(app, d.listRead()))) return go(show);
            waiting.set(show.page, { show, forList: true });
            d.held(show);
        },
        /** The account's list is read: the shows that waited for it go on. */
        listRead: (): void => {
            for (const one of [...waiting.values()]) if (one.forList) go(one.show);
        },
        /** The page that asked is gone: its waiting show draws nothing. */
        gone: (page: number): void => void waiting.delete(page),
        /** The show is over on a channel: the page's waiting show draws nothing where it came on that channel. */
        over: (page: number, channel: string): void => {
            if (waiting.get(page)?.show.channel === channel) waiting.delete(page);
        },
        /** Another account, or nobody: nothing waits, and an answer that comes late is kept for nobody. */
        clear: (): void => {
            waiting.clear();
            load++;
        },
    };
};
