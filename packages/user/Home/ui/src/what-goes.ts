// WHAT THE DOCK TAKES AWAY, AND WHEN (gofractally/psibase#3428). One function, handed what the dock keeps and what
// it knows, so that it is tested without a page (what-goes.test.ts). The rule it goes by is arrive.ts `framing`.
//
// THE DOCK TAKES THINGS AWAY FOR AN APP IT MAY NOT FRAME: a block the person set on it ("a block does not outlive the
// app's removal"), the offer to block it and the bar's line about it, that it was open and the place kept in it, its
// frame, and what is on top of the stage for it. It used to ask `mayFrame` for that, which says "no" to what it does
// not know yet; so a block on a page of the network's own went at every load of the dock (the chain's answer about
// its account is never there when the store first says the list), and the same wherever the store's answer came
// before the accounts service's or while the stack of roles was being confirmed again.
//
//   NOTHING IS TAKEN ON "NOT KNOWN". Only "may-not" takes, and what was not known is decided when its answer is
//   kept: main.ts runs this again there (the accounts service answered; the stack is confirmed; an account's
//   standing is kept). No clock.
//   GIVING IS NOT HERE and has not changed: a frame is made, and a page put on top, only where `mayFrame` says yes.
//   A FRAME IS TAKEN WHERE THE REASON IT WAS MADE BY IS KNOWN TO BE GONE (`frameGoes`): a loaded page does not wait
//   for an answer it cannot owe its place to.
//   WHERE AN ACCOUNT STANDS IS ASKED BY NOBODY unless its page is opened; so for a BLOCKED app outside the list the
//   dock asks, once the store has said the list (`blockAsker`): the same two questions as for a page, once for an
//   app and a load. An account with no block outside its list causes no request. Nothing is asked for a place that
//   was kept: nobody sees it until the app is asked for, and then it is asked.
//
// WHAT THE PERSON ALLOWED AN APP GOES BY THE LIST ALONE (gofractally/psibase#3494): that it may reach the account
// while closed, and that it may use the camera and microphone (`allowed`). The dock's settings show those two switches
// only for an app of the account's list, so off the list an entry can be seen and turned off nowhere, also where the
// dock may still frame the app. Nothing is asked and nothing waits for an answer: once the store has said the list,
// an app that is not in it loses them. A BLOCK STAYS BY THE RULE ABOVE: an app the dock still frames can still ask.
import { type AskedOf, type Framing, framing, nextAsking } from "./arrive";

/** WHAT THE DOCK KNOWS NOW of the reasons a page may be framed by (arrive.ts `framing`), as main.ts hands it over. */
export type Known = {
    /** Whether the app is in the account's own list. */
    inDock(app: string): boolean;
    /** The auth service of the account in use, as the accounts service answered (`answer` undefined: it has none). Undefined: NOT KEPT. */
    sessionAuth: { answer: string | undefined } | undefined;
    /** The stack of roles: whether one is in use, whether the frame's confirmation of it stands NOW, and its auth services AS LAST CONFIRMED. */
    stack: { inUse: boolean; confirmed: boolean; auth: readonly string[] };
    /** Whether the app is one of the network's own pages (arrive.ts `networksOwnKnown`). Undefined: NOT KNOWN. */
    networksOwn(app: string): boolean | undefined;
};

/** WHAT THE DOCK KEEPS that the rule can take away. */
export type Holds = {
    /** The store has said the account's list since the dock started as it. False: the list is this device's copy of its last answer. */
    storeSaid: boolean;
    /** The apps whose requests the account blocked, as the blocks hold now. */
    blocked: readonly string[];
    /** The apps the account allowed something, or refused it: to reach it while closed, to use the camera and microphone. As the settings hold now. */
    allowed: readonly string[];
    /** The app the dock's bar offers to block. */
    offer: string | undefined;
    /** The bar's line that an approval was not asked for: the app whose page was needed, and the app that asked. */
    refused: { app: string; askerApp: string } | undefined;
    /** The apps the desk keeps open, and those it keeps a place in. */
    open: readonly string[];
    places: readonly string[];
    /** The apps the dock holds a frame of; the one in front; and the apps of what is on top of the stage (an approval page and its asker, a window of another network, a question). */
    loaded: readonly string[];
    front: string | undefined;
    onTop: readonly string[];
};

/** WHAT GOES NOW. `allowed`: what the account allowed or refused them goes. `desk`: the desk keeps nothing of them (not open, no place). `frames`: their frames are taken away. */
export type Goes = { blocks: string[]; allowed: string[]; offer: boolean; refused: boolean; desk: string[]; frames: string[]; front: boolean; onTop: string[] };

/**
 * The rule, for one app, by what the dock knows. WITH NO ROLE IN USE THERE IS NO STACK TO CONFIRM: its services are
 * known, and there are none (the frame's word is not waited for, so "not confirmed" would be "not known" for good).
 */
const framingOf = (app: string, known: Known): Framing =>
    framing({ app, inDock: known.inDock(app), sessionAuth: known.sessionAuth, stackAuth: !known.stack.inUse ? [] : known.stack.confirmed ? known.stack.auth : undefined, networksOwn: known.networksOwn(app) });

/**
 * A SERVICE OF THE STACK AS LAST CONFIRMED, WHILE THE STACK IN USE IS CONFIRMED AGAIN. ONE READING OF IT for the two
 * things that rest on it: a loaded frame of such a page is kept until the confirm (`frameGoes`), and what its page asks
 * of the supervisor meanwhile is answered and not carried (`carrying`). With no stack in use there is none to confirm.
 */
const ofStackConfirmedAgain = (app: string, known: Known): boolean => known.stack.inUse && !known.stack.confirmed && known.stack.auth.includes(app);

/**
 * WHETHER A FRAME OF `app` IS TAKEN AWAY. On "may-not", as everything is. ON "NOT KNOWN" TOO, EXCEPT ONE CASE: no
 * frame is made on "not known", so a loaded frame was made by a reason that held, and that reason is known to be
 * gone now. It cannot owe its place to the accounts service's answer (that answer is forgotten only with every frame
 * unloaded) nor to a standing that is not kept (a page framed as the network's own has its standing kept). THE ONE
 * THING A LOADED FRAME CAN WAIT FOR IS THE STACK BEING CONFIRMED AGAIN: a page of a service of the stack AS LAST
 * CONFIRMED was made by that confirmation, and is decided at the next one. (Otherwise the page of an app the person
 * removed would go on running for as long as the accounts service cannot be asked.)
 */
const frameGoes = (app: string, known: Known): boolean => {
    const now = framingOf(app, known);
    return now === "may-not" || (now === "not-known" && !ofStackConfirmedAgain(app, known));
};

/** What the dock does with what a page asks of the supervisor through it (carry.ts `from`). */
export type Carrying = "carried" | "answered" | "dropped";
/**
 * WHAT THE DOCK DOES WITH A REQUEST OF A PAGE OF `app` (gofractally/psibase#3431). `served`: whether the dock speaks
 * for the page (main.ts `serves`, the rule a frame is made by). THAT IS GIVING, it has not changed, and it alone has
 * anything carried.
 *
 *   "carried"   the dock speaks for the page: as before;
 *   "answered"  it does not speak for it NOW, and only because the stack is being confirmed again: a page of a service
 *               of the stack as last confirmed, whose frame is kept for that long (`frameGoes`). Each request that
 *               waits for an answer is told at once that there is none (carry.ts `notCarried`), and NOTHING goes to
 *               the supervisor. Who is signed in is said at the confirm, as to every page, and an `open` is kept
 *               until then. It used to be dropped in silence: the page's call never ended;
 *   "dropped"   any other page the dock does not speak for: told nothing, as before.
 */
export const carrying = (app: string, served: boolean, known: Known): Carrying => (served ? "carried" : ofStackConfirmedAgain(app, known) ? "answered" : "dropped");

/**
 * WHAT GOES, by what the dock knows now. A block, the offer and the bar's line go only once the store itself has said
 * the list (`storeSaid`: nothing of them is concluded from this device's copy, as before); the desk is held to the
 * copy too, as before. THE BAR'S LINE also goes where the app it was refused for MAY be framed now (the person added
 * it: there is nothing to say), and "not known" is not that either. WHAT AN APP WAS ALLOWED goes by the list alone,
 * and like a block only once the store itself has said it: the copy may be of before the person added the app.
 */
export const whatGoes = (holds: Holds, known: Known): Goes => {
    const gone = (app: string) => framingOf(app, known) === "may-not";
    const frameGone = (app: string) => frameGoes(app, known);
    return {
        blocks: holds.storeSaid ? holds.blocked.filter(gone) : [],
        allowed: holds.storeSaid ? holds.allowed.filter((app) => !known.inDock(app)) : [],
        offer: holds.storeSaid && holds.offer !== undefined && gone(holds.offer),
        refused: holds.storeSaid && !!holds.refused && (framingOf(holds.refused.app, known) === "may" || gone(holds.refused.askerApp)),
        desk: [...new Set([...holds.open, ...holds.places])].filter(gone),
        frames: [...new Set(holds.loaded)].filter(frameGone),
        front: holds.front !== undefined && frameGone(holds.front),
        onTop: [...new Set(holds.onTop)].filter(frameGone),
    };
};

/**
 * WHICH BLOCKED APPS THE NETWORK IS ASKED ABOUT: those of which it is NOT KNOWN WHERE THE ACCOUNT STANDS, where that
 * is what the block waits for, and which were not asked about since the dock started as the account (`asked`). Not
 * one that may be framed for another reason; not one that waits only for the accounts service or the stack (those
 * are asked anyway). AN ACCOUNT WITH NO BLOCK OUTSIDE ITS LIST CAUSES NO REQUEST.
 */
export const blockedToAsk = (blocked: readonly string[], known: Known, asked: (app: string) => boolean): string[] =>
    blocked.filter((app) => !asked(app) && known.networksOwn(app) === undefined && framingOf(app, known) === "not-known");

/** What `blockAsker` is handed. `S`: the store's answer about one app; `C`: the chain's about one account. */
export type BlockDoings<S, C> = {
    /** What the dock knows NOW. */
    known(): Known;
    /** What the store and the chain have said of an app, as kept NOW (arrive.ts `nextAsking`). */
    said(): AskedOf;
    /** THE STORE IS ASKED whether it lists `app`. `{ answer }`, which may be "it does not"; undefined: it could not be asked. The one asking a page's would be (arrive.ts `sharedAsking`), with its time limit. */
    askStore(app: string): Promise<{ answer: S } | undefined>;
    /** The store's answer is kept, as a page's asking keeps it. */
    keepStore(app: string, answer: S): void;
    /** THE CHAIN IS ASKED where the account of `app` stands. Undefined: it could not be asked. */
    askChain(app: string): Promise<{ answer: C } | undefined>;
    keepChain(app: string, answer: C): void;
    /** An answer was kept: what waited for it is decided (main.ts `settle`). */
    settle(): void;
};

/**
 * THE ASKING FOR THE BLOCKS OUTSIDE THE LIST. `run(blocked)`: the store has said the account's list (its first answer
 * and every later one). Each app `blockedToAsk` names is asked about ONCE FOR A LOAD OF THE DOCK AS THE ACCOUNT,
 * whatever comes of it: the store first, then the chain, each answer kept as a page's asking keeps it, and then what
 * waited is settled. COULD NOT BE ASKED: nothing is kept and nothing concluded; the block stays, and the next load
 * asks again. `clear()`: another account, or nobody: an answer that comes late is kept for nobody.
 */
export const blockAsker = <S, C>(d: BlockDoings<S, C>) => {
    const asked = new Set<string>();
    /** The load of the dock the askings are for: another after `clear`. */
    let load = 0;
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
    const ask = async (app: string, mine: number): Promise<void> => {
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
        // (Nothing is settled for a load that is over: what was kept in it was kept before it ended.)
        if (kept && mine === load) d.settle();
    };
    return {
        run: (blocked: readonly string[]): Promise<void> => {
            const mine = load;
            const now = blockedToAsk(blocked, d.known(), (app) => asked.has(app));
            for (const app of now) asked.add(app);
            return Promise.all(now.map((app) => ask(app, mine))).then(() => undefined);
        },
        clear: (): void => {
            asked.clear();
            load++;
        },
    };
};
