// A QUIET ROUND INTO AN APP THIS PAGE'S OWN RECORD HAS ENTERED AS THE ACCOUNT
// (gofractally/psibase#3208).
//
// A browser that keeps a framed page's storage apart drops, when it ends,
// what the frames under a page had stored (Safari): the keys under an app's
// pages, and the key the vault's frame under THIS page signs an app's login
// with. Its cookies stay, so the app's host still takes the browser for the
// account, and this page's own record still has the app entered as it. The
// app's page then starts a quiet round by itself (quiet.ts), and what was
// there before the browser ended is put back with nothing asked: the
// vault's own page gives the app's pages their keys again, where its own
// records say the same (Vault enter/again.ts). The small rules of that
// round are here, away from the page, so that they can be held by a test.
//
// 1. THE VAULT IS TOLD, for the one visit to its own page, that this page's
//    record has the app entered as the account (`tellsVault`). The record
//    is read AS IT STOOD when the round came: before the round writes its
//    own choice into it.
// 2. THE ROUND GOES ON WITHOUT A LOGIN where one cannot be made for want of
//    the key (`goesOnWithoutLogin`): the app's login is the one its host
//    has kept, and the keys are what is on the way. Only where there is a
//    vault's own page to go by; anywhere else the vault has no key at all
//    and the round ends as it did.
// 3. A LOGIN THE ROUND DID NOT MAKE IS NOT TAKEN BACK (`takesLoginBack`).
//    Where the vault's own page gives the app's pages nothing, the round's
//    login is undone, so that the app's host does not take the visitor for
//    an account the page's own frames cannot act as. In such a round the
//    login may be older than the round (the plugins held the app's session
//    as the account before, or the account arrived at the app by itself):
//    taking that back would sign the app out for a round nobody pressed
//    for, and leave the passkey as the only way back in.
//
// 4. WITH NO SESSION OF THIS PAGE'S OWN THE ROUND ENDS WHERE IT BEGAN
//    (`goesStraightBack`). The page's own session lapsed, or the account
//    came by none of these pages: going on would take the passkey, and
//    nobody asked. The visitor is sent back to the page they opened, which
//    says what it has to; they are not left on this page's first screen,
//    which they never asked for.
//
// A round a person pressed for is none of this: everything there is as it
// was. With TWO exceptions, both of rule 1 alone (rules 5 and 6):
//
// 5. THE DOCK'S OWN ROUND THAT CAME WITH THE VAULT'S REQUEST LEAVES THE NOTE
//    OF RULE 1 TOO (`leavesNote`; gofractally/psibase#3359). The dock sends
//    the tab here where this device could not sign for the account
//    (`asked=1`, Home ui key-round.ts), and in a browser that keeps the
//    vault's storage apart the round carries a request of the vault's frame
//    under the dock's pages (`enter`): the keys there are to be placed
//    again. That round is not quiet, and must not be: it is there to ask
//    for the passkey where one is needed. Without the note the vault's own
//    page put its question, "Let <the dock> use <account>?", for a grant
//    that was given before and still stands. With it, that page decides as
//    it does for the round of rule 1, BY ITS OWN TWO CONDITIONS, which this
//    page cannot answer for it (Vault enter/again.ts): its own copy needed
//    no passkey, and its record says this app was given this account at
//    the epoch that stands. A vault locked by its holder or a key that
//    went, a sign-out since, an app never given the account: the question,
//    as ever.
//    ONLY THE DOCK'S ROUND (sign-in/key-again.ts `isDockRound`), ONLY WITH A
//    REQUEST, ONLY WHERE THIS PAGE'S RECORD HAD THE DOCK ENTERED AS THE
//    ACCOUNT when the round came. And only the note: rules 2 to 4 are not
//    extended to it (it does not go on without a login, a login is taken
//    back as in any round a person pressed for, and it is never sent
//    straight back).
//
// 6. THE ROUND THAT TAKES UP AN ARRIVAL LEAVES THE NOTE OF RULE 1 TOO
//    (`leavesNote`; gofractally/psibase#3413). A sign-up ends on the vault's
//    own page, which sends the person straight to the app. In a browser
//    that keeps a framed page's storage apart, the supervisor's frame there
//    sends them round by this page once, at once (../arrive.ts): this
//    page's own session is made from the guest's login, which is good for
//    two minutes, and nothing else brings a new person to a sign-in page
//    in that time. The round comes from the app's entering page with the
//    request of the vault's frame under the app's pages (`enter`), is not
//    quiet, and goes by the vault's own page: the frame here has no key of
//    an account that was made on the vault's own page. Without the note
//    that page put its question, "Let <app> use <account>?", at the end of
//    every sign-up, for the grant it had made itself a moment before. With
//    it, that page decides as it does for the rounds of rules 1 and 5, BY
//    ITS OWN TWO CONDITIONS (Vault enter/again.ts): where they do not hold
//    (the app was never given the account, as where the sign-up began at
//    another host's page; a sign-out since; a vault locked or a key that
//    went), the question, as ever.
//    ONLY THE ROUND IN WHICH THIS LOAD TOOK THE ARRIVAL UP, for the account
//    and the app of that arrival (../arrived-list.ts `settleArrivals`, which
//    empties the note before anything else, and `arrivedAt`: a later round
//    finds no arrival, and one whose app was logged out of since is not
//    taken up at all); ONLY WITH A REQUEST; and ONLY WHERE THIS PAGE'S
//    RECORD HAS THE APP ENTERED AS THE ACCOUNT, which is what the note says.
//    The taking up wrote that into the record on this same load, so it
//    holds wherever an arrival was taken up; it is asked all the same, so
//    that the note never says what the record, as read, does not. And only
//    the note: rules 2 to 4 are not extended to it, as for rule 5. They
//    take the round alone, and are not told of an arrival.
//
// 7. A KEY KEPT HERE THAT WAS REPLACED ELSEWHERE: THE DOCK'S QUIET ROUND AT AN APP'S PLACE ENDS ON THIS PAGE'S
//    SCREEN FOR THAT STATE, and not back at the dock (`staysForReplaced`, `afterFailedEntry`;
//    gofractally/psibase#3411).
//    A device was signed out from another one: the account's signing key was replaced there, and the node takes
//    no sign-in made before that. The dock's host then says nobody, the dock's page starts the quiet round, the
//    sign-in kept for the dock is refused, a new one cannot be signed (the key kept here is the one from before),
//    and by the rule at the top the visitor was sent back: to the dock as nobody, over an app's page that said it
//    could not load. Nothing said why and nothing led on.
//    THE PAGE STILL ASKS NOTHING BY ITSELF. It shows the one screen it has for the state (once-more.ts rule 0,
//    main.ts `showReplaced`): the account's name filled in, the sentence that its keys were replaced on another
//    device, and "Log in". It sends ITSELF there on its own word, by the line its accounts send a visitor by
//    (account.ts `enter`; switch-sent.ts `reloginParams`), for the same app and the same path: after the log-in
//    the visitor is where they were going.
//    ONLY WHERE ALL OF THIS HOLDS; anything else goes back as it did:
//    - nobody pressed for the round, and this page's record had the app entered as the account. (A sign-out the
//      person pressed leaves no such record, and no quiet round is started for it: probe-answer.ts.)
//    - the app is THE DOCK and the path is AN APP'S PLACE in it (`appPlaceInDock`). The dock's own page is a
//      visitor's page too, and a round into any other app is none of this rule's: both stay as they are.
//    - the login failed FOR WANT OF THE KEY.
//    - a key of the account is kept here (the vault's frame says so; where it is kept apart, see the end of this
//      rule) AND THAT KEY WAS REPLACED (device.ts `keptKeyReplaced`). Asked last, and only where the rest holds. No
//      key kept, a vault that does not answer, a key that was brought in, a network that does not say: back, as it
//      was. A device that keeps nothing of the account is not shown a log-in nobody asked for.
//    THE QUIET ROUND IS OVER where the screen is shown: its note for the tab goes (quiet.ts), so the log-in pressed
//    on that screen is a round a person pressed for.
//    IT IS ASKED BEFORE RULE 2 (`goesOnUnlessReplaced`). In a browser that keeps the vault's storage apart rule 2
//    took such a round first: it went on by the vault's own page, which forgot its own stale key, answered that
//    nobody had asked, and the visitor was back at the dock as nobody, as before this rule. But rule 2 stands on a
//    login the app's host has kept, and where the account's key was replaced the node takes no sign-in made before
//    that: there is nothing to go on with. So in rule 7's own state, and in no other, the round does not go on, and
//    it ends on the screen as anywhere. Every other quiet round there goes on as rule 2 says.
//    WHAT THE VAULT'S FRAME UNDER THIS PAGE SAYS THERE is said of itself alone, not of the vault. While the browser
//    has not ended it still keeps the key from before, says so, and the rule holds. Once the browser ended it keeps
//    nothing and says so, on every device and every day: its "no" is then not the device's. THERE THIS PAGE'S OWN
//    RECORD SPEAKS IN ITS PLACE (device.ts `keyKeptOnDevice`, `recordSaysHeld`): an account the record has with a key
//    held, and not signed out of, is kept on the device, and "replaced" is said of it by the same two numbers. A
//    device that never held the account has no such record and goes on as it did; so does the ordinary return of
//    rule 2, whose numbers are the network's still. Where the frame sees the vault's own storage its no stays a no.
import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { DOCK_APP } from "../host/origin";
import { QUIET_KEY } from "./quiet";

/** What kind of round it is, for these rules. */
export interface QuietEntry {
    /** Nobody pressed for it: an app's page started it by itself (quiet.ts). */
    quiet: boolean;
    /** This page's own record had the app entered as the account when the round came (device.ts `choiceFor`). */
    entered: boolean;
}

/**
 * What became of the app's login in the round: `made` (signed in now, where
 * the plugins held no session of the app as the account), `held` (they held
 * one already, and it was used), or `none` (no login was made here: the
 * account arrived at the app by itself, or the login could not be made).
 */
export type Login = "made" | "held" | "none";

/** Whether `failure` says that no key for the account is kept where the login would be signed. */
export const forWantOfKey = (failure: unknown): boolean => /No key for this account/.test(failure instanceof Error ? failure.message : String(failure));

/** Whether the vault is told, for its own page, that this page's record has the app entered as the account. */
export const tellsVault = (round: QuietEntry): boolean => round.quiet && round.entered;

/** What the page knows of a round that is not quiet, for rules 5 and 6: what its address says, and what this load took up. */
export interface DockRound {
    /** The round is the dock's own (sign-in/key-again.ts `isDockRound`: `asked=1`, and the app is the dock). */
    dock: boolean;
    /** It came with a request of the vault's frame under the app's pages (`enter`). */
    withRequest: boolean;
    /** This load took up an arrival of the round's account at the round's app (../arrived-list.ts `arrivedAt`, of what `settleArrivals` answered). Not said: none. */
    arrival?: boolean;
}

/**
 * WHETHER THE NOTE IS LEFT for the visit to the vault's own page (rules 1, 5 and 6): in the round of rule 1; in the
 * dock's own round that came with the vault's request; and in the round with the vault's request in which this load
 * took up an arrival of the account at the app. In each only where this page's record had the app entered as the
 * account. Asked in ONE place, where the tab is sent to the vault's own page (main.ts `submitSession`). What the round
 * is for the rules 2 to 4 is not asked here and is not changed by it: `tellsVault` and the others take the round alone.
 */
export const leavesNote = (round: QuietEntry, address: DockRound): boolean =>
    round.entered && (round.quiet || (address.withRequest && (address.dock || address.arrival === true)));

/**
 * THE NOTE'S MARK, out of what the vault's frame answered when it was told
 * (`pk/entered`): it goes in the one address this page sends the tab to
 * (enter.ts `vaultPageAddress`), so that the vault's own page takes the
 * note for that visit and no other, and asks the node for none where no
 * address says one was left (Vault enter/again.ts). Nothing where the
 * answer holds none: the vault's page then asks as ever.
 */
export const noteMark = (answer: unknown): string | undefined => {
    const mark = (answer as { mark?: unknown } | null | undefined)?.mark;
    return typeof mark === "string" && /^[A-Za-z0-9_-]{22}$/.test(mark) ? mark : undefined;
};

/**
 * Whether the round goes on although the app's login could not be made
 * (`failure`). `apart`: the vault's frame in this page does not see the
 * vault's own storage, so there is a vault's own page to go by.
 */
export const goesOnWithoutLogin = (round: QuietEntry, apart: boolean, failure: unknown): boolean => round.quiet && round.entered && apart && forWantOfKey(failure);

/** Whether the app's login is taken back where the vault's own page gave the app's pages nothing. */
export const takesLoginBack = (round: QuietEntry, login: Login): boolean => login === "made" || !(round.quiet && round.entered);

/** Whether a round ends at once, back at the page it came from: nobody pressed for it, and this page holds no `session` of its own to go on with. */
export const goesStraightBack = (quiet: boolean, session: boolean): boolean => quiet && !session;

/**
 * THE WORDS OF THE PASSING SCREEN, which stands while a visit that is signed in already goes on to the app (main.ts
 * `begin`): its heading, and the line under it. "Welcome back" to whoever comes back. NOT IN THE ROUND THAT TAKES UP
 * AN ARRIVAL of the account at the app (`arrival`: rule 6, and the same round for an arrival whose keys are not under
 * the app's pages; gofractally/psibase#3413): that person signed up a moment ago and was never away, and the screen
 * passes at the end of every sign-up where storage is kept apart. It says only that it goes on. `host`: the app's
 * host, where the address names an app; with none, no line.
 */
export const passingWords = (arrival: boolean, host?: string): [heading: string, line: string] =>
    arrival ? [host?.startsWith("home.") ? "Opening Home…" : "Signing in…", ""] : ["Welcome back", host ? `Opening ${host}` : ""];

// ------------------------------------------------------------------ rule 7

/** Where a round is going, as the address says it and destination.ts took it: the app, and the path with its query. */
export interface Going {
    app: string;
    path: string;
}

/**
 * Whether `path` is AN APP'S PLACE IN THE DOCK: `/@<app>` and whatever follows it, the app's name being one an app
 * can have and what follows being a route the dock takes (its own path, not another host's, of no more than the
 * dock's length). The dock's own page (`/`) is not one, and nothing else is. THE DOCK'S OWN RULE FOR ITS ADDRESS
 * (Home ui desk.ts `parse`, `isRoute`), said again here because this page imports nothing of the dock's; a test holds
 * the two the same.
 */
export const appPlaceInDock = (path: string): boolean => {
    const cut = path.search(/[?#]/);
    const named = /^\/@([^/]+)(\/.*)?$/.exec(cut < 0 ? path : path.slice(0, cut));
    if (!named || !appNamePattern.test(named[1])) return false;
    const route = `${named[2] ?? "/"}${cut < 0 ? "" : path.slice(cut)}`;
    // eslint-disable-next-line no-control-regex
    return route.length <= 2000 && !route.startsWith("//") && !route.includes("\\") && !/[\u0000-\u001f]/.test(route);
};

/**
 * RULE 7, ALL OF IT BUT THE KEY: whether the vault's frame is asked what it keeps for the account. Nobody pressed
 * for the round, this page's record had the app entered as the account, the app is the dock, the path is an app's
 * place in it, and the login failed for want of the key.
 */
export const asksOfKeptKey = (round: QuietEntry, going: Going, failure: unknown): boolean =>
    round.quiet && round.entered && going.app === DOCK_APP && appPlaceInDock(going.path) && forWantOfKey(failure);

/**
 * RULE 7: whether the round ends on this page's screen for a kept key that was replaced, and not back at the dock.
 * `replaced`: the vault's frame keeps a key of the account and it is one the account no longer has (device.ts
 * `keptKeyReplaced`, which is false wherever one of its facts is missing).
 */
export const staysForReplaced = (round: QuietEntry, going: Going, failure: unknown, replaced: boolean): boolean => asksOfKeptKey(round, going, failure) && replaced;

/**
 * RULE 7 IS ASKED BEFORE RULE 2 (main.ts `enterApp`): whether the round goes on although the app's login could not
 * be made. AS RULE 2 SAYS, EXCEPT IN RULE 7'S OWN STATE: there the round does not go on, the failure is the caller's,
 * and the caller's rule (`afterFailedEntry`) ends on the screen, as in a browser with no vault's own page to go by.
 * `keptKey`: what the vault's frame under this page keeps for the account (main.ts `keptKey`). It is asked only where
 * rule 2 holds and all of rule 7 but the key does; where it cannot be asked, the round goes on as it did.
 */
export const goesOnUnlessReplaced = async (round: QuietEntry, going: Going, apart: boolean, failure: unknown, keptKey: () => Promise<{ replaced: boolean }>): Promise<boolean> => {
    if (!goesOnWithoutLogin(round, apart, failure)) return false;
    if (!asksOfKeptKey(round, going, failure)) return true;
    const kept = await keptKey().catch(() => ({ replaced: false }));
    return !staysForReplaced(round, going, failure, kept.replaced);
};

/**
 * THE ADDRESS THE PAGE SENDS ITSELF TO FOR THAT SCREEN: its own (`pathname`), for the same app and the same path,
 * with what the round carried of the app's entering page (`enter`: enter.ts `enterParams`), this page's own word for
 * the account (`word`: switch-sent.ts `reloginParams`, which leaves the note the arrival is known by) and
 * `why=replaced`. Nothing of the quiet round goes with it.
 */
export const replacedAddress = (pathname: string, going: Going, enter: Record<string, string>, word: Record<string, string>): string =>
    `${pathname}?${new URLSearchParams({ app: going.app, path: going.path, ...enter, ...word, why: "replaced" })}`;

/** What the page did with a login that failed on the way into the app (`afterFailedEntry`). */
export type FailedEntry = "replaced" | "back" | "key-again" | "accounts";

/** What `afterFailedEntry` is told of the round, and what of the page it is handed. */
export interface EntryPage {
    /** `quiet`: as the page says it now (quiet.ts). `entered`: as this page's record stood BEFORE the login was tried. */
    round: QuietEntry;
    going: Going;
    /** The account the login was for. */
    account: string;
    /** What is kept for `account` on the device (main.ts `keptKeyOnDevice`; device.ts `keptKeyOf`). */
    keptKey(account: string): Promise<{ replaced: boolean }>;
    /** The tab's own storage. */
    tab: Pick<Storage, "removeItem">;
    /** This page's own path. */
    pathname: string;
    /** enter.ts `enterParams`. */
    enter(): Record<string, string>;
    /** switch-sent.ts `reloginParams`: the note is left, and what the address carries of it is answered. */
    word(app: string, account: string): Record<string, string>;
    /** The tab goes to `address`, in this page's place. */
    replace(address: string): void;
    /** The visitor goes back to the page they opened, as a visitor. */
    back(): Promise<void> | void;
    /** main.ts `keyAgain`: true where the passkey was asked for, or the page said why it was not. */
    keyAgain(failure: unknown, account: string): Promise<boolean>;
    /** The accounts, with the failure said of `account`. */
    accounts(account: string): void;
}

/**
 * THE APP'S LOGIN COULD NOT BE MADE ON THE WAY INTO IT (main.ts `goToDestination`): what the page does.
 *
 * - A ROUND NOBODY PRESSED FOR goes back to the page the visitor opened, with nothing asked: "back". EXCEPT by rule
 *   7: the quiet round's note for the tab goes and the page sends itself to its screen for a kept key that was
 *   replaced: "replaced". Nothing else is done there: nobody is sent on to the app, and no passkey is asked for. The
 *   vault is asked only where the rest of the rule holds; where it cannot be asked, back.
 * - A ROUND A PERSON PRESSED FOR is as it was: the account's passkey by the page's own guard ("key-again"), and
 *   where that does not apply the accounts, with the failure said ("accounts").
 */
export const afterFailedEntry = async (failure: unknown, page: EntryPage): Promise<FailedEntry> => {
    if (page.round.quiet) {
        const kept = asksOfKeptKey(page.round, page.going, failure) ? await page.keptKey(page.account).catch(() => ({ replaced: false })) : { replaced: false };
        if (staysForReplaced(page.round, page.going, failure, kept.replaced)) {
            page.tab.removeItem(QUIET_KEY);
            page.replace(replacedAddress(page.pathname, page.going, page.enter(), page.word(page.going.app, page.account)));
            return "replaced";
        }
        await page.back();
        return "back";
    }
    if (await page.keyAgain(failure, page.account)) return "key-again";
    page.accounts(page.account);
    return "accounts";
};
