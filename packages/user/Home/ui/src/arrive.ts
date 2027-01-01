// ONLY AN APP THE PERSON HAS INSTALLED IS OPENED IN THE DOCK: an outside
// link opens an installed app or sends the person to the app store, and
// after the install the place the link named is opened. Nothing here
// touches the page, so that it is tested without a browser. Who calls it:
// main.ts, `show` and "carried".
//
// WHY. Opening an app in the dock lets it run as the person (decision 2;
// Supervisor `seedFromDock`): its page is framed at once, entered as the
// dock's account with no round, its own service's actions are signed
// unasked, and a record on the device then enters it at its own address
// too. An ADDRESS is not the person's word: any page on the web can send a
// browser to `home.<network>/@<app>/<path>?<query>#<fragment>` by a link, a
// redirect or a window it opens, and anybody may list an app in the store.
// Installing an app (adding it in the store; the network's pre-added apps
// are installed for everybody) IS the person's word. So:
//
//   - an app in the account's own list opens at the place asked for, as
//     before, with no press;
//   - an app the store lists that is NOT in the account's list is not
//     framed, not entered and told nothing. The dock shows THAT APP'S PAGE
//     IN THE APP STORE, and keeps where the person was going (`Carried`)
//     in its own memory, saying it as text in a line of its own over the
//     store's page. If the person adds the app there, the dock reads the
//     account's list again from the chain and, finding the app it was
//     keeping the place for, goes on to it. Nothing the store's page says
//     names the destination: the dock compares its own record with the
//     account's list;
//   - an account the store does not list gets the dock's plain line, as
//     before.
//
// The same for every way an app is asked for: the tab's address, Back and
// Forward, a row of the dock's own, and another app's page (`dock.open`, a
// link). There is no "try before adding".
import { KeyRowsChanged, KeyRowsHoldStands, KeyRowsNotKnown, KeyRowsRefusedUnread, KeyRowsUnanswered } from "./carry";
import { KEYS_APP } from "./desk";
import { STORE_APP, storePage } from "./store";

/** The dock's own two: the store and "Account & keys". They are in nobody's list and need no installing. */
export const isOwn = (app: string): boolean => app === STORE_APP || app === KEYS_APP;

/**
 * Whether the dock may make a frame for `app`: it is in the account's own list (`inDock`: grid.ts), it
 * is one of the dock's own two, or IT IS THE AUTH SERVICE OF THE ACCOUNT IN USE (`sessionAuth`: the person's, or the
 * role's while in a role, as the accounts service says it). That last is where the account's own "Sign-in &
 * security" page lives; it is in no list and named nowhere in the dock. ONLY THAT ONE: not another account's auth
 * service, and not known until the accounts service has answered for THIS account. OR IT IS ONE OF THE NETWORK'S OWN
 * PAGES (`networksOwn`: `isNetworksOwn`, below).
 *
 * AND THE AUTH SERVICE OF EVERY ACCOUNT ON THE STACK IN USE, the person's own included (`stackAuth`: as the
 * supervisor's frame read them FROM THE CHAIN when it confirmed the stack). Each is asked in turn when something is
 * sent in a role (its ask page, its plugin), and each has its account's page. The chain names an account's auth
 * service, and the chain is the authority: whether the store lists it, or the person has it in their list, is not
 * asked. Still not: the auth service of an account that is not on the stack.
 */
export const mayFrame = (app: { app: string; inDock: boolean; sessionAuth?: string | undefined; stackAuth?: readonly string[]; networksOwn?: boolean }): boolean =>
    app.inDock || isOwn(app.app) || (!!app.sessionAuth && app.app === app.sessionAuth) || !!app.stackAuth?.includes(app.app) || app.networksOwn === true;

/**
 * THE NETWORK'S OWN PAGES (`networksOwn`, above; the owner, 2026-12-13: "If the producer account has authority to RW
 * the app... you trust the app to the same extent you trust the producers"). An account THE STORE DOES NOT LIST is
 * framed where the chain says that the producers speak for it: its account is owned, one owner above another, by an
 * account of the producers' own (roles-hooks.ts `standingOf`). The accounts service's page is one such ("Account
 * settings"): it is in nobody's list and needs no adding. No name decides it, and an account somebody else made, of
 * whatever name, has another owner and gets the dock's plain line.
 *
 * ONLY FOR WHAT THE STORE DOES NOT LIST: an app the store lists is the person's to add or not, whoever speaks for it,
 * and this changes nothing for it. `standing`: the chain's answer about the account, as kept
 * for the account the dock is open as; undefined: not asked, or it could not be asked, which is never "it is".
 *
 * EXCEPT AN APP A ROW OF THE DOCK'S OWN MENU OFFERS A PAGE OF (`offered`: roles-hooks.ts `menuOffers`). The store's
 * list does not count for it: it is framed where the producers speak for its account, listed or not, as the accounts
 * service's page is. WHY: the owner's rule has no test of the store's list. Holding a listed app to "add it first"
 * is the dock's own narrowing, made so that a link to any app of the network still asks the person; a row the dock
 * itself offers is no such link, and held to it the row led to the store's page and one transaction before the page
 * it had offered. THE ROW ALONE FRAMES NOTHING: an account of that name the producers do not speak for is treated
 * as any listed app, or any other account, is.
 *
 * BY APP, NOT BY THE PRESS AND NOT BY THE PAGE THE ROW NAMES. A frame is an app's, not a path's: the page moves on
 * inside its frame once it is there, so a rule for one path cannot be kept once the frame exists. And the address
 * of that page must come up again on a reload, from a bookmark, or for whoever it is sent to (README, "An address
 * that loads"), where nobody pressed anything: a rule for the press alone would break the reload. The owner's
 * sentence puts an app the producers speak for at the producers' trust, whichever page of it is asked for.
 *
 * AND ONLY A PAGE THAT COMES UP IN THE DOCK'S FRAME (`silent`: a frame was made for it and its page never announced
 * itself; its site does not let the dock frame it). Such a site is not one of the dock's pages: its frame is taken
 * away and the address gets what it had before this rule (main.ts `slotIs`): the dock's plain line, or, for an app
 * the store lists, its page in the store (with the line that it is not one of the person's apps: `Carried`, "silent").
 */
export const isNetworksOwn = (app: { listed: boolean; offered?: boolean; standing: { there: boolean; producers: boolean } | undefined; silent?: boolean }): boolean =>
    (!app.listed || app.offered === true) && !app.silent && app.standing?.there === true && app.standing.producers === true;

/**
 * "NOT KNOWN YET" IS NOT "NO" (gofractally/psibase#3428). `mayFrame` answers yes or no from what the dock holds at
 * that moment, and three of the things it is handed can be NOT KNOWN YET: the auth service of the account in use (the
 * accounts service has not answered), the services of the stack in use (the frame has not confirmed the stack, or
 * confirms it again), and whether the app is one of the network's own (the chain has not said where its account
 * stands). For GIVING, "no" is the right reading of all three and stays (`mayFrame`: no frame is made, no page is put
 * on top, and main.ts `show` waits for the answer). For TAKING AWAY it is not: a block the person set, a place that was
 * kept and a page that is loaded went on it, before the answer was there. So what takes away asks this instead:
 *
 *   "may"        a reason is KNOWN TO HOLD: exactly where `mayFrame` says yes;
 *   "may-not"    EVERY reason is known not to hold;
 *   "not-known"  none is known to hold, and at least one is not known.
 *
 * `sessionAuth`: `{ answer }` as the accounts service said it for the account in use (`answer` undefined: it has
 * none); undefined: NOT KEPT. `stackAuth`: the services of the stack in use as the frame confirmed them (none with no
 * role in use); undefined: NOT CONFIRMED. `networksOwn`: `networksOwnKnown`, below; undefined: NOT KNOWN.
 * Only "may-not" takes anything away (what-goes.ts), and what was not known is decided when its answer is kept.
 */
export type Framing = "may" | "may-not" | "not-known";
export const framing = (app: { app: string; inDock: boolean; sessionAuth: { answer: string | undefined } | undefined; stackAuth: readonly string[] | undefined; networksOwn: boolean | undefined }): Framing =>
    mayFrame({ app: app.app, inDock: app.inDock, sessionAuth: app.sessionAuth?.answer, stackAuth: app.stackAuth ?? [], networksOwn: app.networksOwn === true })
        ? "may"
        : app.sessionAuth === undefined || app.stackAuth === undefined || app.networksOwn === undefined
          ? "not-known"
          : "may-not";

/**
 * WHETHER AN APP IS ONE OF THE NETWORK'S OWN PAGES, AS FAR AS THE DOCK KNOWS (`isNetworksOwn`, with its third state).
 * KNOWN "NO" without the chain's answer: an app the store has named to the dock that no row of the dock's own menu
 * offers a page of (it is the person's to add, whoever speaks for it); a page that did not come up in the dock's
 * frame (`silent`); a name no account can have (`account` false: `mayBeAccount`). KNOWN BY THE CHAIN'S ANSWER where
 * it is kept (`standing`): yes or no, as `isNetworksOwn` says. Otherwise UNDEFINED: not known, which `isNetworksOwn`
 * reads as "no" and this does not.
 */
export const networksOwnKnown = (app: { listed: boolean; offered?: boolean; standing: { there: boolean; producers: boolean } | undefined; silent?: boolean; account?: boolean }): boolean | undefined =>
    (app.listed && app.offered !== true) || app.silent === true || app.account === false ? false : app.standing === undefined ? undefined : isNetworksOwn(app);

/**
 * WHETHER THE CHAIN IS ASKED WHERE AN ACCOUNT STANDS BEFORE ANYTHING IS SHOWN FOR IT (main.ts `show`: an app the dock
 * may not frame as things are, once the store has said whether it lists it). `standing`: the chain's answer as kept;
 * undefined while there is none. AN ACCOUNT THE STORE DOES NOT LIST: yes, as before (whether it is one of the
 * network's own pages, and what the dock's line says of it, rest on the answer). AN APP THE STORE LISTS: only one a
 * row of the dock's own menu offers a page of (`offered`), which is framed where the producers speak for it
 * (`isNetworksOwn`). For any other listed app nothing is asked, and its page in the store is shown at once.
 */
export const asksStandingFirst = (app: { listed: boolean; offered: boolean; standing: { there: boolean; producers: boolean } | undefined }): boolean =>
    app.standing === undefined && (!app.listed || app.offered);

/**
 * WHAT AN ACCOUNT GETS THAT THE CHAIN WAS JUST ASKED ABOUT AND THAT THE DOCK STILL MAY NOT FRAME (main.ts `show`).
 * `answer`: what the chain said; undefined: it could not be asked. ANSWERED, AND THE STORE LISTS IT (an app the
 * dock's menu offers, and the producers do not speak for its account: somebody else's account of that name on
 * another network, or no account): "store", its page in the store with the dock's line, exactly as for any listed
 * app the person has not added. NOT LISTED: the dock's plain line, by what the answer says there is (`strayKindOf`).
 * COULD NOT BE ASKED CONCLUDES NOTHING, listed or not: "unread", the line that says only that, whose one press asks
 * again. Not the store's page: that would ask the person to add, with a transaction, what may need no adding. And
 * never a frame (`isNetworksOwn`: no answer is never "it is").
 */
export const unframedGets = (app: { listed: boolean }, answer: { there: boolean } | undefined): "store" | StrayKind =>
    answer && app.listed ? "store" : strayKindOf(answer?.there);

/**
 * WHETHER AN APP'S FRAME WAITS FOR THE ACCOUNT'S LIST TO BE READ (main.ts `show`). On a visit after the first the
 * dock draws its list from THIS DEVICE'S COPY, so that the first picture is not held up. It used to frame from the
 * copy too: an app the person had removed on another device was loaded, entered as the account and asked of its
 * host before the answer took the frame away again (review 3; the walk counted one request). A frame is the one
 * thing that cannot be taken back, so NO APP IS FRAMED UNTIL THE LIST IS READ for this account (`listRead`: grid.ts,
 * the reading of the account's settings file has ended, whatever it found). The dock's own two wait for nothing:
 * they are in nobody's list.
 */
export const waitsForList = (app: string, listRead: boolean): boolean => !listRead && !isOwn(app);

/**
 * WHETHER ANOTHER APP'S APPROVAL PAGE IS PUT ON TOP of the app in front (main.ts `ask`; the supervisor said that
 * `app`'s plugin needs the person's decision for a call of `askerApp`'s page). One at a time, only for the app in
 * front whose page is loaded, and ONLY A PAGE OF AN APP THE DOCK MAY FRAME (`mayFrame`): the approval page is a frame
 * of that app directly under the dock, entered as the account like any other, so the same rule holds for it. An app
 * the store lists that the person has NOT added gets no page here whichever installed app asks for it: the call is
 * answered with that app's own refusal (review 3, "the approval page is a door around the gate").
 */
export const mayPutOnTop = (
    asked: { app: string; askerApp: string },
    now: { asking: boolean; active: string | undefined; loaded: (app: string) => boolean; mayShow: (app: string) => boolean },
): boolean => !now.asking && asked.askerApp === now.active && now.loaded(asked.askerApp) && now.mayShow(asked.app);

/**
 * WHY NO APPROVAL PAGE WAS PUT UP, where the person should be told: the app in front asked, nothing else was in the
 * way, and the one reason is that the app whose answer is needed is NOT INSTALLED. (A second request while one is up,
 * or one from an app that is not in front, is refused silently as before: nothing the person did is left hanging.)
 */
export const refusedForNotInstalled = (
    asked: { app: string; askerApp: string },
    now: { asking: boolean; active: string | undefined; loaded: (app: string) => boolean; mayShow: (app: string) => boolean },
): boolean => !now.mayShow(asked.app) && mayPutOnTop(asked, { ...now, mayShow: () => true });

/**
 * AN APP THAT ASKS AGAIN AT ONCE (the owner, 2026-12-13: "approval page should be one at a time, and if a request
 * comes immediately after the first request (less than 2 seconds) the home can add a small bar... block this app
 * from making requests, you can re-enable in settings"). The time is a constant of the dock's, not a setting.
 */
export const ASK_AGAIN_MS = 2000;

/**
 * WHAT THE DOCK DOES WITH ONE REQUEST FOR AN APPROVAL (the supervisor's `dock-present`), and whether it offers to
 * block the app whose page caused it. THE APP IN QUESTION IS ALWAYS THE ASKER (`askerApp`: the app of the page whose
 * call needs the answer, known from the dock's own frame), never the app whose page would answer it.
 *
 *   "blocked"  the account blocked the asker's requests (desk.ts `mayAsk`): answered `undecided`, NOTHING is shown,
 *              and nothing is offered (the person already said it).
 *   "show"     the owning app's page goes up in the dock's window (`mayPutOnTop`).
 *   "busy"     a window is up and this would otherwise have been shown: ONE AT A TIME, so it is neither stacked nor
 *              kept for later; answered `undecided` at once.
 *   "no"       refused for any other reason, silently as before (the asker is not in front, or the owner is not installed).
 *
 * `offer`: the request was shown or refused as busy, and it came less than `ASK_AGAIN_MS` after the asker's previous
 * one was put up or ended (decided, closed, or refused as busy). `last`: that time, by the dock's own clock;
 * undefined: the asker has asked for nothing since this page was loaded.
 */
export const askRuling = (
    asked: { app: string; askerApp: string },
    now: { asking: boolean; active: string | undefined; loaded: (app: string) => boolean; mayShow: (app: string) => boolean; mayAsk: (app: string) => boolean; last: number | undefined; at: number },
): { does: "blocked" | "show" | "busy" | "no"; offer: boolean } => {
    if (!now.mayAsk(asked.askerApp)) return { does: "blocked", offer: false };
    const does = mayPutOnTop(asked, now) ? "show" : now.asking && mayPutOnTop(asked, { ...now, asking: false }) ? "busy" : "no";
    return { does, offer: does !== "no" && now.last !== undefined && now.at - now.last < ASK_AGAIN_MS };
};

/**
 * WHAT THE RULES OF AN APPROVAL REQUEST READ (ask-waits.ts `askWaits`; main.ts hands it over as things are at that
 * moment). `last`: when each app's page last had an approval put up, ended or refused (`askRuling`). `listRead`: the
 * account's own list is read since the dock started as it (`waitsForList`). `account`: the name can
 * be an account's (`mayBeAccount`). WHAT THE STORE HAS SAID OF AN APP: `storeNamed`, it has named it to the dock (it
 * lists it); `storeAsked`, it was asked about it by name; `storeAsking`, an asking about it is on its way.
 * `offered`: a row of the dock's own menu offers a page of it. `standing`: the chain's answer where its account
 * stands, as kept; undefined while there is none.
 */
export type AskState = {
    asking: boolean;
    active: string | undefined;
    loaded: (app: string) => boolean;
    mayShow: (app: string) => boolean;
    mayAsk: (app: string) => boolean;
    last: (app: string) => number | undefined;
    at: number;
    listRead: boolean;
    account: (app: string) => boolean;
    storeNamed: (app: string) => boolean;
    storeAsked: (app: string) => boolean;
    storeAsking: (app: string) => boolean;
    offered: (app: string) => boolean;
    standing: (app: string) => { there: boolean; producers: boolean } | undefined;
};

/**
 * WHAT THE DOCK ASKS FIRST, BEFORE IT RULES ON A REQUEST FOR AN APPROVAL (gofractally/psibase#3417). An approval page
 * is a frame of the owning app, so `mayShow` decides it; and whether one of the network's own pages may be framed
 * rests on two answers the dock used to get only when the person opened a page of that account (main.ts `show`):
 * the store's, whether it lists the app, and the chain's, where its account stands (`isNetworksOwn`). So a question
 * from the accounts service was refused, with "is not one of your apps", unless its page had been opened first: the
 * order of what the person did decided it. Where THE ONE REASON for not putting the page up is that the dock has
 * not asked yet, it asks, and rules on the request again with the answer.
 *
 * THE SAME TWO QUESTIONS, IN THE SAME ORDER AS FOR A PAGE, and that order is the rule:
 *   "store"  the store has not said whether it lists the owning app. NOT YET SAID IS NOT "NOT LISTED": the dock
 *            knows of the store's list only what the store has named to it since it started (a page of the list
 *            that was read, the featured ones, an app asked about by name). The chain
 *            asked alone would frame an app the store lists, which the person has not added, wherever the
 *            producers speak for its account: the door around the gate (`mayPutOnTop`). Also while an asking about
 *            it is on its way (`storeAsking`): that is not "it does not list it" either.
 *   "chain"  the store has said, and the chain is asked where the account stands before anything is shown for it
 *            (`asksStandingFirst`: an account the store does not list, or one a row of the dock's menu offers).
 *   undefined  nothing is asked, and the request is ruled on as things are (`askRuling`), exactly as before: the
 *            page may be framed already; an app the store lists that the menu does not offer (refused, with the
 *            dock's bar); the chain has answered, whatever it said.
 *
 * AND NOTHING IS ASKED where something else is in the way or would be: the asker is blocked; a request waits
 * already (`waiting`: one question at a time); a window is up, the asker is not in front, or its page is not loaded
 * (`refusedForNotInstalled`: not installed is the ONE reason); the account's own list is not read yet
 * (`waitsForList`: nothing is concluded from this device's copy, as for a frame); the name can be no account's.
 */
export const approvalAsksFirst = (
    asked: { app: string; askerApp: string },
    now: Omit<AskState, "last" | "at"> & { waiting: boolean },
): "store" | "chain" | undefined => {
    if (!now.mayAsk(asked.askerApp) || now.waiting || !refusedForNotInstalled(asked, now)) return undefined;
    if (waitsForList(asked.app, now.listRead)) return undefined;
    return nextAsking(asked.app, now);
};

/** What the store and the chain have said of an app, as the dock keeps it (`AskState`): what `nextAsking` reads. */
export type AskedOf = Pick<AskState, "account" | "storeNamed" | "storeAsked" | "storeAsking" | "offered" | "standing">;
/**
 * THE TWO QUESTIONS ABOUT AN APP THAT IS NOT IN THE ACCOUNT'S LIST, IN THEIR ORDER: which is still open. "store":
 * the store has not said whether it lists it (not named, and not asked about by name; or that asking is on its way).
 * "chain": the store has said, and where the account stands is not kept (`asksStandingFirst`). Undefined: nothing is
 * open (the store lists it and no row of the menu offers it; the chain has answered), or the name can be no
 * account's, about which nothing is asked of anybody. THE ORDER IS THE RULE (the one main.ts `show` puts the two in
 * for a page of the account), and whoever else wants the answers goes by this: an approval page
 * (`approvalAsksFirst`), and a block the person set on an app outside their list (what-goes.ts `blockAsker`).
 */
export const nextAsking = (app: string, now: AskedOf): "store" | "chain" | undefined => {
    if (!now.account(app)) return undefined;
    if (!now.storeNamed(app) && (!now.storeAsked(app) || now.storeAsking(app))) return "store";
    return asksStandingFirst({ listed: now.storeNamed(app), offered: now.offered(app), standing: now.standing(app) }) ? "chain" : undefined;
};

/**
 * A REQUEST THAT WAITED for the store's or the chain's answer IS RULED ON AGAIN, by the same rule (`askRuling`) and
 * by things as they are when the answer has come. WHAT DIFFERS IS THE OFFER TO BLOCK: the dock asked the network for
 * this request, so it counts WHEN IT ENDS, whichever way it ends (its page goes up, or it is refused), and the offer
 * is made where that is less than `ASK_AGAIN_MS` after the asker's last one. (A request ruled on at once that is
 * refused for another reason than "one is up" keeps no time and offers nothing, as before.) Without this a page
 * could have the dock ask about one account after another with nothing ever offered. `now.at`: the moment it ends.
 */
export const waitedRuling = (
    asked: { app: string; askerApp: string },
    now: { asking: boolean; active: string | undefined; loaded: (app: string) => boolean; mayShow: (app: string) => boolean; mayAsk: (app: string) => boolean; last: number | undefined; at: number },
): { does: "blocked" | "show" | "busy" | "no"; offer: boolean } => {
    const ruling = askRuling(asked, now);
    return ruling.does === "blocked" ? ruling : { does: ruling.does, offer: now.last !== undefined && now.at - now.last < ASK_AGAIN_MS };
};

/**
 * THE DOCK'S SMALL BAR that offers to block an app that asked again at once, and the row in Settings that lets it
 * ask again. The dock's own words, the account first (`namedApp`); nothing the app said is in them.
 */
export const blockWords = (asker: { app: string; name: string }, narrow = false): { said: string; then: string; block: string; no: string; row: string; allow: string } => ({
    // (A phone's bar: the account alone and the short sentence, two lines at most beside the buttons.)
    said: narrow ? `Block @${asker.app}?` : `Block ${namedApp(asker.app, asker.name)} from making requests?`,
    then: narrow ? "Re-enable in Settings." : "You can re-enable it in Settings.",
    block: "Block",
    no: "Not now",
    row: "Approval requests: blocked",
    allow: "Allow again",
});

/** Where the person was going when the dock took them to the store instead: the dock's own record, never anything a page said. */
export type Carried = {
    /** The app that is not installed. */
    app: string;
    /** The place in it that was asked for. */
    path: string;
    /** The app whose page asked for it; undefined: the tab's address, or a row of the dock's own. */
    asker?: string;
    /**
     * How it came about where no page asked and it was not an address: "pressed": THE PERSON PRESSED A ROW OF THE
     * DOCK'S OWN for it (Profile, on a network that does not start an account with it): nobody sent
     * them anywhere. "removed": the app was in front when it left the account's list (main.ts `dropGone`).
     * "silent": it was in front as one of the network's own pages (`isNetworksOwn`: framed without being in the
     * account's list), its page never came up in the dock's frame, and the frame was taken away (main.ts `slotIs`,
     * `dropGone`). It was not in the list, so it is said as a pressed row is ("is not one of your apps", never "no
     * longer"); but no press of the person's chose the moment, so the store's page holds presses (`holdsPresses`).
     */
    how?: "pressed" | "removed" | "silent";
    /** The place asked for was too long to be shown whole and was NOT kept (`keptPlace`): how long it was, as text. `path` is then the app's first page. */
    cut?: number;
};

/**
 * Whether the store's page is still at the listing of `app` (its own page of that app, with whatever it adds after
 * it). When the person goes elsewhere in the store, the place the dock was keeping is let go.
 */
export const atListing = (route: string, app: string): boolean => {
    const page = storePage(app);
    return route === page || ["/", "?", "#"].some((next) => route.startsWith(`${page}${next}`));
};

/**
 * WHETHER TO GO ON to what was kept: the account's own list, as it is known now, has the app the dock was keeping
 * the place for, the store is still what is in front, and the account is the one it was kept for.
 */
export const mayGoOn = (carried: (Carried & { who: string }) | undefined, now: { who: string | null; active: string | undefined; inDock: (app: string) => boolean }): carried is Carried & { who: string } =>
    !!carried && carried.who === now.who && now.active === STORE_APP && now.inDock(carried.app);

/** The most of an address the dock's line shows, and so the most it keeps (`keptPlace`). */
export const MAX_SHOWN_PATH = 160;

/**
 * AN ADDRESS AS TEXT a person can read and nothing can dress up: exactly what would be sent to the app (never
 * decoded: `%2e%2e` stays that), with anything that is not a plain printable ASCII character written as its percent
 * form (no letter of another script that looks like a Latin one, no character that turns the line round). WHOLE.
 */
export const plainPath = (path: string): string => {
    let text = "";
    for (const c of path) text += /^[\x21-\x7e]$/.test(c) ? c : c === " " ? "%20" : safeEncode(c);
    return text;
};
const safeEncode = (c: string) => {
    try {
        return encodeURIComponent(c);
    } catch {
        // (Half of a pair: no character at all.)
        return "%EF%BF%BD";
    }
};

/**
 * THE PLACE THE DOCK KEEPS IS THE PLACE IT SHOWS, WHOLE, OR IT IS NOT KEPT. The line over the store's page says
 * where the app would open if it is added; an address longer than the line shows used to be cut there and opened
 * whole, so that `/` + 160 harmless characters + `?to=mallory` showed only the harmless part (review 3). A place
 * whose text is longer than `MAX_SHOWN_PATH` is refused: the dock keeps the app's first page instead, and says that
 * it did and how long the address was (`cut`).
 */
export const keptPlace = (path: string): { path: string; cut?: number } => {
    // (THE PRIVATE PART OF A LINK, its fragment, is kept and NOT shown: `carriedWords` says only that there is one.
    // What is held to the line's length is the part that is shown; the fragment has a bound of its own.)
    const { shown, hidden } = partsOf(path);
    const length = plainPath(path).length;
    return plainPath(shown).length > MAX_SHOWN_PATH || hidden.length > MAX_HIDDEN_PART ? { path: "/", cut: length } : { path };
};

/** The most of a link's private part (its fragment, with the `#`) that is kept with a place. */
export const MAX_HIDDEN_PART = 512;

/** A place in an app as the dock keeps it: the part the line shows (path and query), and the fragment (with its `#`; "" where there is none, and a bare `#` is none). */
export const partsOf = (path: string): { shown: string; hidden: string } => {
    const at = path.indexOf("#");
    return at < 0 ? { shown: path, hidden: "" } : { shown: path.slice(0, at), hidden: path.length - at > 1 ? path.slice(at) : "" };
};

/**
 * The same text where NOTHING IS OPENED BY IT (signed out: the welcome's sentence; the address is read again, by
 * every rule, after sign-in): a long one is shown by its start AND ITS END, with its length.
 */
export const shownPath = (path: string): string => {
    const text = plainPath(path);
    if (text.length <= MAX_SHOWN_PATH) return text;
    const end = 48;
    return `${text.slice(0, MAX_SHOWN_PATH - end - 1)}…${text.slice(-end)} (${text.length} characters)`;
};

/** The most of a listing's name the dock's sentences say. */
const MAX_SAID_NAME = 40;
/**
 * A LISTING'S NAME IS ITS PUBLISHER'S TEXT, and the dock's own sentences never let it pass for the dock's word.
 * Taken out: every control and FORMAT character (the marks that turn a line round or hide in it: U+202E, U+2066,
 * zero-width ones), private-use and unassigned ones, line separators, and quotation marks (the name is said inside
 * the dock's own). Spaces are single. And A NAME THAT WRITES AN ACCOUNT (`@`) IS NOT SAID AT ALL ("Tokens
 * (@tokens)" as the name of `evil`): the app is then named by its account alone. "": nothing to say.
 */
export const plainName = (name: string): string => {
    const text = name
        .normalize("NFC")
        .replace(/[\p{C}\p{Zl}\p{Zp}]/gu, "")
        .replace(/["'`\u00ab\u00bb\u2018-\u201f\u2039\u203a\u300c-\u300f\uff02\uff07]/g, "")
        .replace(/\s+/gu, " ")
        .trim();
    if (/[@\uff20\ufe6b]/.test(text)) return "";
    return [...text].slice(0, MAX_SAID_NAME).join("").trim();
};

/**
 * AN APP AS THE DOCK'S SENTENCES NAME IT: THE ACCOUNT FIRST, always (two apps can share a name, never an account,
 * and nothing a publisher wrote comes before it), then what its listing calls it, in the dock's quotation marks,
 * where that says more than the account does.
 */
export const namedApp = (app: string, name: string): string => {
    const said = plainName(name);
    return said && said.toLowerCase() !== app ? `@${app} ("${said}")` : `@${app}`;
};

/**
 * THE ACCOUNT'S KEYS WERE DUE TO BE PUBLISHED WITH SOMETHING THE PERSON DID, AND WERE NOT (the supervisor's word,
 * carry.ts `unpublished`): what the dock says, by the reason. A reason the dock does not know is said without one.
 * Always with what happens next: it is tried again with the next thing they do, and nothing is asked of them but
 * where they can help (a locked vault). WHAT UNLOCKS THE VAULT IS NOT NAMED: a passkey for one account, its key for
 * another, and the dock does not know here which.
 */
export const unpublishedWords = (why: string): { said: string; hint: string; ok: string } => {
    const again = "It is tried again with the next thing you do.";
    const hint =
        why === "vault-locked"
            ? `Your vault is locked on this device: unlock it. ${again}`
            : why === "vault-no-secret"
              ? "Sign out and sign in again to finish setting up your keys."
              : why === "vault-not-here"
              ? `This browser does not let this page use your keys. ${again}`
              : why.startsWith("vault-")
                ? `Your keys could not be reached on this device. ${again}`
                : why === "directory-unread"
                  ? `The network did not answer. ${again}`
                  : why === "no-room"
                    ? `What you just did had no room for it. ${again}`
                    : again;
    return { said: "Your keys for apps are not published yet.", hint, ok: "OK" };
};

/**
 * WHAT THE PERSON IS TOLD UNDER A PUBLISHED KEY THAT THE PASSKEY ON THIS DEVICE DID NOT MAKE (Settings, "Published
 * keys"): what it means here, what the press does, what it costs, and what it does to their other devices.
 * `otherAccountKeyWords`: the account's own key; `otherAppKeyWords`: an app's (`app`: its account).
 * WHAT FOLLOWS THE REMOVE IS SAID AS WHAT MAY HAPPEN: the press only removes. This device's key is published where
 * its row is added to a transaction the person makes later, and it is not added to every one (the Supervisor's
 * host/publications.ts says to which).
 */
export const otherAccountKeyWords = (): string =>
    "The key published for your account was not made by the passkey on this device, so what people seal to you with it cannot be opened here. It may come from another passkey of yours. Press to remove it (one transaction of your account's): this device's key may then be published with something you do on this network. Once it is, devices that use the other passkey are the ones that cannot open what is new.";
export const otherAppKeyWords = (app: string): string =>
    `The key published for you in ${app} was not made by the passkey on this device, so what people seal to you in ${app} cannot be opened here. It may come from another passkey of yours. Press to remove it (one transaction of your account's): ${app} may then publish this device's key with something you do there. Once it has, devices that use the other passkey are the ones that cannot open what is new.`;

/**
 * WHAT THE PERSON IS TOLD UNDER AN APP'S KEY THEY REMOVED, WHICH IS HELD ("Removed — Publish again"; `app`: its
 * account). The press lifts the hold on this device and sends nothing. The key comes back only where the app then
 * publishes it with a transaction the person makes there: said as what may happen.
 */
export const removedKeyWords = (app: string): string =>
    `You removed your key in ${app}, and ${app} is not let publish it again from this device. Press to allow it: nothing is sent now, and ${app} may then publish the key again with something you do there. (Another device of yours may still publish it.)`;

/**
 * WHETHER WHAT THE PERSON PRESSED ON A PUBLISHED KEY WAS DONE IS NOT KNOWN, AND IT MAY STILL BE DONE: what they are
 * told, whole, with no "Not removed" before it. `again`: the press was "Publish again".
 * SAID ON TWO ROADS, IN THE ONE SENTENCE. THE DOCK'S WAIT for the frame's answer ended with none (carry.ts
 * `KeyRowsUnanswered`): the supervisor's frame goes on with the press, and an answer that comes after the wait is
 * not shown. And THE FRAME ANSWERED THAT A REMOVE LEFT FOR THE NODE WITH ITS OUTCOME NOT KNOWN (`KeyRowsNotKnown`):
 * the transaction may still apply.
 * No time is named: none is known. THE LIST IS READ AGAIN WHERE SETTINGS IS PUT UP, so the person is sent out of it
 * and in again; a page loaded again ends the frame in the middle of what it does, and is not what is said.
 */
const REMOVAL_NOT_KNOWN = "It is not known yet whether the key was removed: the removal may still happen. Leave Settings and open it again to see how it is listed now.";
const ALLOWING_NOT_KNOWN = "It is not known yet whether publishing was allowed again: that may still happen. Leave Settings and open it again to see how the key is listed now.";
export const notKnownWords = (again: boolean): string => (again ? ALLOWING_NOT_KNOWN : REMOVAL_NOT_KNOWN);
/**
 * WHETHER THE KEY WAS REMOVED IS NOT KNOWN, AND IT IS NOT SAID THAT IT MAY STILL BE: what the person is told, whole,
 * where THE NODE REFUSED THE REMOVE AND THE FRAME COULD NOT THEN READ THE ROW (carry.ts `KeyRowsRefusedUnread`). The
 * node answered, and after an answer that the transaction's time has passed nothing can still happen: the key is
 * gone or it is listed as before, and the list read again says which. A road of a Remove only ("Publish again"
 * sends nothing).
 */
const REMOVAL_REFUSED_UNREAD = "It is not known yet whether the key was removed. Leave Settings and open it again to see how it is listed now.";

/**
 * WHAT THE PERSON IS TOLD AFTER THE WORDS OF A REMOVE THAT FAILED, WHERE THE FRAME COULD NOT TAKE BACK THE HOLD IT
 * HAD WRITTEN FOR IT (carry.ts `KeyRowsHoldStands`): the key is published as before, and this device keeps the app
 * from publishing it. `app`: the app as its row names it. WHOLE, AND NEVER CUT (`pressFailedWords`).
 */
export const holdStandsWords = (app: string): string => `This device could not take back its own note that the key is removed, so ${app} is kept from publishing it here: press Remove again.`;

/**
 * THE LINE UNDER THE PUBLISHED KEYS FOR A PRESS THAT FAILED, whole, by what it failed with. `again`: the press was
 * "Publish again"; `app`: the app of the pressed row, as the row names it.
 * - THE WAIT ENDED WITH NO ANSWER (carry.ts `KeyRowsUnanswered`): `notKnownWords`, with nothing before it.
 * - THE ANSWER'S CODE SAYS THAT A REMOVE'S OUTCOME IS NOT KNOWN (`KeyRowsNotKnown`): the same sentence, in its
 *   Remove form whatever the press was (what left for the node is a removal). The frame's own words are not shown.
 * - THE ANSWER'S CODE SAYS THAT THE NODE REFUSED A REMOVE AND ITS ROW COULD NOT THEN BE READ (`KeyRowsRefusedUnread`):
 *   the sentence of its own, which does not say that the removal may still happen, with nothing before it. The
 *   frame's own words are not shown.
 * - THE ANSWER'S CODE SAYS THAT THE LIST CHANGED (`KeyRowsChanged`): the frame's own sentence AS IT IS, with nothing
 *   before it. Nothing was tried there, so there is no removal or change for a lead-in to name.
 * - EVERY OTHER FAILURE: "Not removed: " (after "Publish again": "Not changed: ") and the failure's words.
 * Each of these is cut at 200 characters.
 * - THE ANSWER'S CODE SAYS THAT THE HOLD STANDS (`KeyRowsHoldStands`): the line of every other failure, cut as that
 *   one is, and AFTER THE CUT `holdStandsWords`, WHOLE (a full stop between the two where the line does not end a
 *   sentence). So this line is longer than 200 characters: the sentence is never cut.
 */
export const pressFailedWords = (again: boolean, failure: unknown, app: string): string => {
    if (failure instanceof KeyRowsUnanswered) return notKnownWords(again).slice(0, 200);
    if (failure instanceof KeyRowsNotKnown) return notKnownWords(false).slice(0, 200);
    if (failure instanceof KeyRowsRefusedUnread) return REMOVAL_REFUSED_UNREAD.slice(0, 200);
    if (failure instanceof KeyRowsChanged) return failure.message.slice(0, 200);
    const line = `${again ? "Not changed" : "Not removed"}: ${failure instanceof Error ? failure.message : String(failure)}`.slice(0, 200);
    return failure instanceof KeyRowsHoldStands ? `${line}${/[.!?]$/.test(line) ? "" : "."} ${holdStandsWords(app)}` : line;
};

/**
 * WHAT STAYS OF THE LINE UNDER THE PUBLISHED KEYS ONCE A READ OF THE ROWS IS ANSWERED (`line`: what stands there,
 * `pressFailedWords`). THE LINE GOES: it says what a press came to, and the rows just read say how the keys are
 * listed now (a line that sends the person out of Settings and in again is gone when they come back).
 * IT STAYS for a read that was asked before that press ended (`askedSince` false: its rows are older than the
 * line), and for THE PANEL'S OWN LOOK after a press that was refused because the list changed (`ownLook`): that
 * sentence says "look again", and this read is the list it speaks of.
 */
export const lineOnceRead = (line: string, askedSince: boolean, ownLook: boolean): string => (askedSince && !ownLook ? "" : line);

/**
 * The dock's line over the store's page. `name`: the listing's name ("": not known); `asker`: the app whose page
 * asked, by its account and its listing's name. Every word is set as text.
 *
 * WHAT IS SAID PLAINLY (`said`) is who and what to do. WHERE THE APP WOULD OPEN is behind "Details" (`details`,
 * then `then` `where` `hidden` `after`): the place whole, as text, as far as it is anybody's to read. A LINK'S
 * PRIVATE PART (the fragment: an invitation's secret) IS NEVER WRITTEN: `where` is the place without it, and
 * `hidden` says that there is one.
 */
export const carriedWords = (at: { app: string; path: string; name: string; asker?: { app: string; name: string }; how?: Carried["how"]; cut?: number }): { said: string; details: string; then: string; where: string; hidden: string; after: string; no: string } => {
    const name = namedApp(at.app, at.name);
    // WHO BROUGHT THE PERSON HERE, said as it was: another app's page; their own press on a row of the dock's (nobody
    // "sent" them), or a page of the network's own that did not come up, which is not in their list ("silent": the
    // same words); the app leaving their list while it was in front; else an address (a link, a redirect, Back).
    const said = at.asker
        ? `${namedApp(at.asker.app, at.asker.name)} wants to open ${name}, which is not one of your apps.`
        : at.how === "pressed" || at.how === "silent"
          ? `${name} is not one of your apps.`
          : at.how === "removed"
            ? `${name} is no longer one of your apps.`
            : `You were sent a link to ${name}. Add it to open the link.`;
    const { shown, hidden } = partsOf(at.path);
    return {
        said,
        details: "Details",
        then: at.how === "removed" ? "Nothing of it is loaded any more. If you add it again here, it opens at" : "Nothing of it has been loaded. If you add it here, it opens at",
        where: plainPath(shown),
        // (A row of the dock's own, or an app that left the list: nobody sent a link.)
        hidden: !hidden ? "" : at.asker || !at.how ? " and a private part of the link" : " and a part that is not shown",
        after: at.cut ? ` (its first page: the address asked for was too long to show, ${at.cut} characters, and was not kept).` : ".",
        no: "Not now",
    };
};

/**
 * "ADD TO HOME", THE DOCK'S OWN PRESS IN THAT LINE, before "Not now": an app is put on the home screen by the home
 * screen, in the dock's own document. WHAT THE PRESS DOES IS THE HOME SCREEN'S OWN "Add" (grid.ts `added`: the app at
 * the end of the account's list, one write of its settings); the dock then goes on to the place it kept, by the
 * account's list as it always does (`mayGoOn`). ONLY THE PERSON'S PRESS ON IT ADDS: an address, a link or a page's
 * message brings the line up and can do no more.
 * `label`: what the press is called for somebody who hears the page, with the app in it, its account first
 * (`namedApp`).
 * NO PRESS for an app the store does not list (`listed` false).
 * `cant`: why it cannot be added NOW, by what this device knows (add-field.ts `cantAdd`). The press is then drawn as
 * not offered (the button's own `disabled`), and the reason is said beside it.
 */
export const carriedAdd = (of: { app: string; name: string; listed: boolean; cant: string | undefined }): { press: string; label: string; cant?: string } | undefined =>
    !of.listed ? undefined : { press: "Add to Home", label: `Add ${namedApp(of.app, of.name)} to Home`, ...(of.cant === undefined ? {} : { cant: of.cant }) };

/**
 * WHICH APP A PRESS ON "Add to Home" ADDS; undefined: none, and the press does nothing. THE APP OF THE DOCK'S OWN
 * RECORD (`carried`): nothing the press carries, and nothing a page or an address said, names it. ONLY WHERE THE
 * PRESS IS OFFERED FOR THAT APP NOW (`offered`: `carriedAdd`, asked again at the press): not where the line has no
 * such press, nor where it says why the app cannot be added (a press there would write the list as it is, and that
 * would make the network's starting grid the account's own list with nothing added). AND NOT WHILE THE LINE IS HELD
 * (`held`: it came up a moment ago at somebody else's bidding, main.ts `holdCarried`; a key's press as a pointer's).
 */
export const carriedPress = (carried: Pick<Carried, "app"> | undefined, now: { offered: (app: string) => { cant?: string } | undefined; held: boolean }): string | undefined => {
    if (!carried || now.held) return undefined;
    const offered = now.offered(carried.app);
    return !offered || offered.cant !== undefined ? undefined : carried.app;
};

/**
 * NOBODY IS SIGNED IN (main.ts `showVisitor`: an app's page is framed for a visitor as for anybody).
 *
 * WHAT THE PAGE IS TOLD at its hello: who is signed in to the dock, and whether the dock's supervisor carries its
 * calls. To a visitor's page: nobody, and no supervisor, whatever frame of a supervisor an account before left.
 */
export const helloTo = (who: string | null, carrier: boolean): { account: string | null; supervisor: boolean } => ({ account: who, supervisor: !!who && carrier });

/**
 * THE BAR'S ACCOUNT CONTROL. With an account it is that account's menu. WITH NOBODY SIGNED IN IT IS THE CALL TO SIGN
 * IN, in the same place: one press, to the network's own round, and no menu of an account's things. It is the one
 * such call the dock has while an app is in front (the note over an app that asks for sign-in points to it). THE DOCK
 * SAYS NOTHING OF HOW AN ACCOUNT IS GOT: the sign-in page the call leads to says that.
 * WHILE IT IS NOT KNOWN WHO IS THERE (`undefined`, see `knownWho`) it is neither, and takes no press.
 */
export const SIGN_CALL = "Sign in";
export const accountControl = (who: string | null | undefined): { is: "menu" } | { is: "call"; label: string } | { is: "wait" } =>
    who === undefined ? { is: "wait" } : who ? { is: "menu" } : { is: "call", label: SIGN_CALL };

/**
 * WHO THE DOCK DRAWS FOR. Until the network has answered who is signed in, NOBODY IS KNOWN: not an account, and not
 * a visitor either (`undefined`). The dock then offers no sign-in and no welcome: somebody who is signed in, on a
 * slow line, is not shown the visitor's page, and a press that came early does not send them to sign in again.
 */
export const knownWho = (answered: boolean, who: string | null): string | null | undefined => (answered ? who : undefined);
/** Whether the visitor's welcome is the dock's page: for a visitor who is KNOWN to be one, with no app in front. */
export const welcomeShown = (who: string | null | undefined, appInFront: boolean): boolean => who === null && !appInFront;

/**
 * A VISITOR, AND THE APP'S PAGE IS NOT SHOWN, AND THE DOCK DOES NOT TAKE THEM TO SIGN IN: the dock's words over its
 * place. Either the page said no hello and nothing says why (it did not come up: silence alone starts no round), or
 * the node sent its frame to the sign-in page and they were taken from this place already and are back as nobody
 * (`visitorRound` said "line"). No press of their own: the call is the bar's.
 */
export const visitorWords = (name: string): { said: string; hint: string } => ({
    said: `${name} did not open here for somebody who is not signed in.`,
    hint: `"${SIGN_CALL}", at the top, opens it as you.`,
});

/**
 * A VISITOR'S APP ANSWERS ONLY SOMEBODY: THE DOCK TAKES THEM TO SIGN IN ITSELF, and they come back to this place. The
 * owner, 2026-12-19, of the line above: "This should just take me to the signin page, not an error and after signin
 * then redirect". The round is THE BAR'S OWN (main.ts `sendVisitor`: the same call, the same place to come back to,
 * which is the dock's own address and nothing a link or a message chose).
 *
 * WHAT SAYS SO is not silence. The node sends the frame of an app that answers only somebody to the network's sign-in
 * page, and that page, finding itself framed by the dock, shows nothing and asks the dock for the tab (Supervisor
 * `sign-in/in-dock.ts` `leave`: `{ dock: 1, type: "account", want: "go", href }`). `signInAsksTab`: that message,
 * AT THE SIGN-IN PAGE'S OWN ORIGIN as the browser reports it, for a slot whose app is another origin's (the slot of
 * "Account & keys" is that page's own, and has its own rule). That it came from THE SLOT'S OWN FRAME WINDOW is held
 * where the message is taken (main.ts). NOTHING THE MESSAGE CARRIES IS USED: not its `href`, which names the app's
 * own host to come back to; only that it was said.
 */
export const signInAsksTab = (origin: string, signInOrigin: string, appOrigin: string, said: unknown): boolean => {
    if (origin !== signInOrigin || appOrigin === signInOrigin) return false;
    const m = said as { dock?: unknown; type?: unknown; want?: unknown } | null;
    return !!m && typeof m === "object" && m.dock === 1 && m.type === "account" && m.want === "go";
};

/**
 * AND AN APP'S OWN PAGE THAT DID COME UP MAY SAY IT ITSELF. An app whose own host answers nobody too is framed for a
 * visitor and told at its hello that nobody is signed in. Where it is for somebody only, its page asks the dock for
 * the round by the library's own call (common-lib `account.signIn()`, `signUp()`: `{ dock: 1, type: "account", want:
 * "sign-in" }`; `switchTo()`: `want: "switch"`), with nobody's press. The words do not say whether anybody pressed, and
 * the dock does not ask: `pageAsksSignIn` is that asking, by its one word. Heard, as everything a page says, FROM THE
 * SLOT'S OWN FRAME WINDOW AT THE APP'S OWN ORIGIN (main.ts, where a frame's message is taken), and NOTHING ELSE THE
 * MESSAGE CARRIES IS USED.
 *
 * WHAT IT GETS (`pageAskGets`), by who the dock KNOWS is there (`knownWho`):
 *   - an account: "panel", its own panel in the bar, as before. Somebody signed in is never taken anywhere;
 *   - a visitor known to be one: "round", THE SAME ROUND AS ABOVE, BY THE SAME RULE (main.ts `signInAsked`,
 *     `sendVisitor`; `visitorRound`): the bar's own, once for a place. Back at the place as nobody, the page asks
 *     again and the dock's line is over its place instead (`visitorWords`): a page cannot keep a tab from being left
 *     by Back, pressed for or not;
 *   - not known yet who is signed in: "nothing".
 */
export const pageAsksSignIn = (want: unknown): boolean => want === "sign-in" || want === "switch";
export const pageAskGets = (who: string | null | undefined): "panel" | "round" | "nothing" => (who === undefined ? "nothing" : who ? "panel" : "round");

/**
 * WHEN the dock takes them: ONCE FOR A PLACE.
 *
 *   - "round": the dock starts the round, and the place it does so from is kept in this tab, with the time;
 *   - "line": they were taken from this very place within ten minutes and are back as nobody (Back from the sign-in
 *     page, or a round they left). They are NOT taken again: a tab that sent them back every time could not be left
 *     by Back. The dock's line is shown (`visitorWords`), and the record is TAKEN: asked for again (a reload), the
 *     round again.
 *
 * WITH NOTHING TO REMEMBER IN, NOBODY IS SENT (no storage in this tab, one that refuses, a place too long to keep):
 * a round that cannot be remembered is one that could repeat.
 *
 * One record, in the tab's own storage (it is this tab's history that Back walks), on the dock's origin; never in a
 * request. Nothing here touches the page: the storage is handed in.
 *
 * NOT FILED BY NETWORK (by-network.ts): the record says that THIS TAB was taken to sign in from a place, as nobody,
 * within the last ten minutes. It names no account and nothing a person arranged, and it is about this tab's
 * history whatever chain answers under the host.
 */
export const SENT_KEY = "psibase-home-visitor-sent";
export const SENT_MS = 10 * 60 * 1000;
/** The most of a place (path and query) that is kept; a longer one is not, and nobody is sent from it. */
export const MAX_SENT_PLACE = 2048;
type SentKeeper = Pick<Storage, "getItem" | "setItem" | "removeItem">;
export const visitorRound = (keeper: SentKeeper | undefined, place: string, now: number): "round" | "line" => {
    if (!keeper || place.length > MAX_SENT_PLACE) return "line";
    try {
        const raw = keeper.getItem(SENT_KEY);
        let kept: { place?: unknown; at?: unknown } | null = null;
        try {
            kept = raw === null ? null : (JSON.parse(raw) as { place?: unknown; at?: unknown } | null);
        } catch {
            // Not a record: as if nothing were kept.
        }
        if (kept && typeof kept === "object" && kept.place === place && typeof kept.at === "number" && now >= kept.at && now - kept.at <= SENT_MS) {
            keeper.removeItem(SENT_KEY);
            return "line";
        }
        keeper.setItem(SENT_KEY, JSON.stringify({ place, at: now }));
        // (A storage that took nothing and said nothing: read back, or nobody is sent.)
        return keeper.getItem(SENT_KEY) === null ? "line" : "round";
    } catch {
        return "line";
    }
};
/** SOMEBODY IS SIGNED IN, or the page is shown again as it was while leaving: nothing is kept. */
export const forgetSent = (keeper: SentKeeper | undefined): void => {
    try {
        keeper?.removeItem(SENT_KEY);
    } catch {
        // No such storage: nothing was kept.
    }
};
/** The dock's words over the app's place WHILE THE ROUND IS ON ITS WAY. No press: there is none to make. */
export const sendingWords = (name: string): { said: string; hint: string } => ({
    said: `${name} opens for somebody who is signed in.`,
    hint: "Taking you to the sign-in page.",
});

/**
 * WHETHER THE STORE'S PAGE, AND THE LINE'S OWN "Add to Home", TAKE NO PRESS FOR A MOMENT as the store's page comes up
 * with the dock's line (main.ts `holdCarried`): when something other than the person's own press on the dock brought
 * it up (an address, another app's page, the app leaving the list, a page of the network's own that did not come up:
 * "silent"), whoever did chose the moment, and a press already on its way must not land on the store's "Add", nor on
 * "Add to Home" (`carriedPress`). As for an approval page (`ASK_HOLD_MS`).
 */
export const holdsPresses = (carried: Pick<Carried, "how">): boolean => carried.how !== "pressed";

/**
 * ONE QUESTION PER APP, AND THE NEWEST REQUEST WAITS FOR ITS ANSWER (main.ts `show`: whether the store lists an app
 * the dock has not heard of is asked of the store once). A second request for the same app WHILE THE ANSWER IS ON
 * ITS WAY (a double press on a link is enough) used to fall through to "not one of the apps here", or to a tab of
 * its own, as if the store had said no. It now takes the first one's place and is what is acted on when the answer
 * comes. `want`: true where the question has to be asked now (nothing was waiting).
 */
export const askedOnce = <W>() => {
    const waiting = new Map<string, W>();
    return {
        waits: (app: string): boolean => waiting.has(app),
        want: (app: string, what: W): boolean => {
            const first = !waiting.has(app);
            waiting.set(app, what);
            return first;
        },
        /** The answer came: what is to be done now, once. */
        take: (app: string): W | undefined => {
            const what = waiting.get(app);
            waiting.delete(app);
            return what;
        },
        clear: (): void => waiting.clear(),
    };
};

/**
 * ONE ASKING IN FLIGHT PER SUBJECT, WHOEVER WANTS THE ANSWER (main.ts: whether the store lists an app, and where an
 * account stands on the chain, are wanted by `show` for a page and by `ask` for an approval page). Whoever asks about
 * the same subject while an asking is on its way is handed THAT asking's answer: nothing is sent a second time. Once
 * it has landed, answered or not, the next one asks anew: what is KEPT of an answer is the caller's to keep.
 * `clear()`: the account changed; an asking from before is nobody's any more, and its landing does not take away one
 * that was started since.
 */
export const sharedAsking = <A>() => {
    const flying = new Map<string, Promise<A>>();
    return {
        flies: (of: string): boolean => flying.has(of),
        ask: (of: string, start: () => Promise<A>): Promise<A> => {
            const now = flying.get(of);
            if (now) return now;
            const mine: { flight?: Promise<A> } = {};
            /** It has landed: nothing flies about the subject any more, unless another asking was started since (`clear`). */
            const landed = () => {
                if (flying.get(of) === mine.flight) flying.delete(of);
            };
            mine.flight = start().then(
                (answer) => {
                    landed();
                    return answer;
                },
                (failed: unknown) => {
                    landed();
                    throw failed;
                },
            );
            flying.set(of, mine.flight);
            return mine.flight;
        },
        clear: (): void => flying.clear(),
    };
};

/**
 * WHERE THE PERSON WAS WHEN AN APP WAS ASKED FOR, kept with the request while the store is asked about the app
 * (main.ts `show`, `storeAsking`), AND WHETHER THEY ARE STILL THERE when the answer comes (`stillWhereAsked`). An
 * answer that comes late must not take the person away from where they have gone since.
 *   another app's page asked (`asker`): that app is still in front;
 *   the person's own press on the dock ("pressed": a row of its menu, with an app in front or none): the app that
 *     was in front at the press is in front still (`from.front`; undefined: the desktop);
 *   anything else (an address): no app is in front.
 * THE FAULT THIS HOLDS: a press on the dock's own menu was held to "no app is in front", so "Account settings"
 * pressed with an app in front did nothing the first time (the answer was dropped) and worked the second.
 */
export type AskedFrom = { asker?: string; from?: { front: string | undefined } };
export const askedFrom = (by: { asker?: string; how?: Carried["how"] }, front: string | undefined): AskedFrom => (by.asker ? { asker: by.asker } : by.how === "pressed" ? { from: { front } } : {});
export const stillWhereAsked = (wanted: AskedFrom, front: string | undefined): boolean => (wanted.asker ? front === wanted.asker : wanted.from ? front === wanted.from.front : !front);

/**
 * WHERE THE PERSON WAS WHEN AN APP'S PAGE ASKED FOR AN APPROVAL THAT HAD TO WAIT (ask-waits.ts), AND WHETHER THEY ARE
 * STILL THERE when the answer comes: the same account (`who`), the same account in use and no role left unasked
 * (`inUse`, `roleLeft`: a role entered or left since is another place), the very frame that asked still the dock's
 * (`frame`: the dock's own record of it; undefined where there is none), and that app still in front
 * (`stillWhereAsked`). Where they are not, the request is answered `undecided` and NOTHING is said: an answer that
 * comes late raises nothing over where the person has gone since.
 */
export type AskerAt = { who: string | null; inUse: string | undefined; frame: unknown; front: string | undefined; roleLeft: boolean };
export const askerStillThere = (asked: { askerApp: string }, was: AskerAt, now: AskerAt): boolean =>
    !!was.who && now.who === was.who && now.inUse === was.inUse && !now.roleLeft && was.frame !== undefined && now.frame === was.frame && stillWhereAsked({ asker: asked.askerApp }, now.front);

/**
 * THE DOCK'S NOTE WHEN AN APPROVAL WAS REFUSED because the app whose answer is needed is not installed (main.ts
 * `ask`, `refused`). Without it the asking app's call just failed and the person was told nothing. The dock's own
 * words, accounts first; the names are the listings' (`namedApp`), and nothing either app said is in it.
 *
 * `store`: the press to the app's page in the store, ONLY for an app the store lists (`listed`), where the person
 * may add it.
 *
 * `unchecked`: THE DOCK COULD NOT CHECK (ask-waits.ts: the store or the chain could not be asked whether the page may
 * be framed). "Is not one of your apps" is NOT said then: nothing was concluded. One sentence whichever of the two
 * could not be asked (a person cannot act on which), and NO press to the store, also for an app it lists: its page
 * there would ask the person to add what may need no adding (`unframedGets`). Nothing asks again by itself, and
 * nothing was kept: the app's next request asks anew.
 */
export const refusedWords = (at: { app: string; name: string; asker: { app: string; name: string }; listed?: boolean; unchecked?: boolean }): { said: string; then: string; store?: string; ok: string } => ({
    said: `${namedApp(at.asker.app, at.asker.name)} asked ${namedApp(at.app, at.name)} for something that needs your answer.`,
    then: at.unchecked ? `Home could not check @${at.app} just now, so it was not asked and nothing was done.` : `@${at.app} is not one of your apps, so it was not asked and nothing was done.`,
    ...(at.listed && !at.unchecked ? { store: "See it in the App Store" } : {}),
    ok: "OK",
});

/**
 * THE DOCK'S WORDS OVER AN APPROVAL PAGE (main.ts "asking"): whose page it is and who asked, ACCOUNTS FIRST like
 * every other sentence of the dock's about an app (`namedApp`). The page under them is the owning app's own; a
 * listing's name alone ("Wallet") over it let any listed app that names itself so pass for the wallet.
 */
export const askingWords = (
    at: { app: string; name: string; asker: { app: string; name: string } },
): { app: string; why: string; title: string; noPage: string; undecided: string; back: string; close: string } => ({
    // THE TITLE BAR OF THE WINDOW: A GRANT, WHO WANTS IT AND THROUGH WHOM. The asking app wants to act through the
    // owning app's plugin, and the owning app's own page, under the bar, is where the person says yes or no. Both
    // names are the dock's own knowledge (the supervisor's `dock-present` names the owner; the channel it came on
    // is the asking app's): nothing the framed page says is in the bar.
    app: `${namedApp(at.asker.app, at.asker.name)} wants to act through ${namedApp(at.app, at.name)}`,
    why: `What follows is @${at.app}'s own page. Only you can answer it.`,
    title: `@${at.app}'s own page: what @${at.asker.app} may do through it`,
    close: "Close: nothing is decided",
    noPage: `@${at.app} could not show its question here.`,
    undecided: `Nothing was decided. @${at.asker.app} goes on without it; you can answer in @${at.app} itself.`,
    back: `Back to @${at.asker.app}`,
});

/** The dock's bar when an app asks for a window of another network, and its header while that window is open: the app by its account first. */
export const outsideWords = (at: { app: string; name: string; host: string }): { who: string; opens: string; openFor: string } => ({
    who: namedApp(at.app, at.name),
    opens: " wants to open ",
    openFor: `${at.host} is open in another window, for ${namedApp(at.app, at.name)}`,
});

/** How often the store is asked about one app before the dock says it could not be asked (main.ts `show`). */
export const STORE_ASKS = 3;
/**
 * WHAT AN ADDRESS THE DOCK FRAMES NOTHING FOR NAMES (main.ts `stray`):
 * - "page": an account of this network that is not an app (an issuer's terms, say): the store answered that it does
 *   not list it, and the accounts service that there is such an account;
 * - "none": NO ACCOUNT. The name cannot be an account's at all (`mayBeAccount`: nothing is asked about it, of anybody),
 *   or the accounts service answered that there is none;
 * - "unasked": the store could not be asked whether it lists it; "unread": the store does not, and the accounts
 *   service could not be asked whether there is such an account. Nothing is concluded from either.
 *   ("unread" also for an app the store lists that the dock's menu offers a page of, where the chain could not be
 *   asked where its account stands: `unframedGets`.)
 */
export type StrayKind = "page" | "none" | "unasked" | "unread";
/** The kind once the accounts service has answered about an account the store does not list (`undefined`: it could not be asked). */
export const strayKindOf = (exists: boolean | undefined): StrayKind => (exists === undefined ? "unread" : exists ? "page" : "none");
/** Whether `name` can be an account's name at all, by the chain's own rule (`number`: the name as its number, common-lib `accountNumber`; 0 for none). */
export const mayBeAccount = (name: string, number: (name: string) => bigint): boolean => number(name) !== 0n;

/**
 * THE DOCK'S LINE AND ITS ONE PRESS FOR AN ADDRESS IT FRAMES NOTHING FOR, by what it names (`StrayKind`).
 * A PAGE: the person is told where the link they were sent leads, and one press opens it in a tab of its own
 * (`opens`: the only way from Home to such a page). NO ACCOUNT: a plain line saying it is not an app on this
 * network, NO PRESS AND NO LINK: there is nothing there to open, and asking again would answer the same. COULD NOT
 * BE ASKED (the store, or the network about the account): the dock says only that, concludes nothing, links nowhere,
 * and its one press asks again (`again`: the question is on its way, and the press takes no second one).
 * `host` is the account's own host, as the address bar would show it.
 */
export const strayWords = (app: string, host: string, kind: StrayKind, again = false): { line: string; press?: string; opens?: true; busy?: true } =>
    kind === "page"
        ? { line: `You were sent a link to ${host}. `, press: "Open it", opens: true }
        : kind === "none"
          ? { line: `You were sent a link to "${app}", which is not an app on this network.` }
          : again
            ? { line: kind === "unasked" ? `Asking the App Store about "${app}" again… ` : `Asking the network about "${app}" again… `, press: "Try again", busy: true }
            : { line: kind === "unasked" ? `The App Store could not be asked about "${app}" just now. ` : `The network could not be asked about "${app}" just now. `, press: "Try again" };

/**
 * AN APP'S PAGE DID NOT COME UP IN ITS FRAME (main.ts `silent`; `why`: desk.ts `whyNotShown`). WHAT IS SAID PLAINLY is
 * that it cannot open, and why where the person can change it (their browser's setting). No link to the app's own
 * host (an app the dock lists is opened in the dock, or not at all). WHAT THE DOCK KNOWS OF THE CAUSE is behind "Details", and it is only this: the frame
 * finished loading and the page in it never announced itself (`waited`: for how long, in milliseconds). The dock
 * cannot see into another site's frame, and the details say that rather than guess. The press makes the frame anew.
 */
export const mutedWords = (name: string, why: "no-referer" | "refused", waited: number): { said: string; press?: string; details?: { summary: string; text: string } } =>
    why === "no-referer"
        ? { said: `Your browser is set not to tell sites where a request comes from, so ${name} cannot open here.` }
        : {
              said: `${name} cannot open inside this page.`,
              press: "Try again",
              details: {
                  summary: "Details",
                  text: `The frame finished loading, and the page in it did not announce itself to Home within ${waited / 1000} seconds. Home cannot see into another site's frame, so it cannot tell a page that failed to start from a host that refused it.`,
              },
          };

/**
 * "REMOVE FROM HOME", THE SECOND PRESS ON THAT NOTE where it says that the app cannot open inside this page. An
 * account a person added by its name (add-field.ts) may have no page that comes up in a frame: this is the way to
 * take it off the home screen from the place where they see that. WHAT THE PRESS DOES IS THE HOME SCREEN'S OWN
 * "Remove" (grid.ts `removed`), and the person is then at the home screen (main.ts).
 * NO PRESS where there is nothing to remove, or nothing wrong with the app: an app that is not in the account's list
 * (`listed` false: a page of the network's own, framed without being in it); the way to the store (`store`), which has
 * no "Remove" on the home screen either; and where the browser's setting keeps every app from opening ("no-referer").
 * `cant`: why it cannot be removed NOW, by what this device knows (add-field.ts `whyNot`). The press is then drawn as
 * not offered (the button's own `disabled`), and the reason is said beside it.
 */
export const mutedRemove = (of: { why: "no-referer" | "refused"; listed: boolean; store: boolean; cant: string | undefined }): { press: string; cant?: string } | undefined =>
    of.why !== "refused" || !of.listed || of.store ? undefined : { press: "Remove from Home", ...(of.cant === undefined ? {} : { cant: of.cant }) };
