import { accountNamePattern, appNamePattern } from "../../../../shared-ui/lib/account-form.ts";
import { accountNumberFromString } from "../../../CommonApi/common/packages/common-lib/src/account-number";

import { DOCK_APP } from "./host/origin";
// APPS THE VISITOR LOGGED OUT OF WHERE THE SIGN-IN PAGES' RECORDS COULD NOT
// BE WRITTEN (gofractally/psibase#2390). An app's own "Log out" is done by
// the supervisor's frame under the app's page (host/sign-out.ts), with no
// visit to the sign-in page. In a browser that keeps a framed origin's
// storage apart under each top-level page, that frame cannot write the
// sign-in pages' record that the visitor left the app (sign-in/device.ts
// `rememberChoice`), and the next visit to the app would be entered again
// by itself. A cookie of this host is seen by both: the frame notes the
// app here, and the sign-in pages take it up into their own records when
// one of them is next opened (`takeLeft`), before they decide anything.
//
// WHAT IS NOTED: app names. Nothing secret. Only a script of this origin
// writes the cookie (`__Host-`, SameSite=Strict): it is the supervisor's
// own mark, never an address's or an app's word. Taking it up only ever
// logs an app OUT in the sign-in pages' records.
const secure = window.location.protocol === "https:";
const NAME = secure ? "__Host-LEFT" : "LEFT";
const attributes = `Path=/; SameSite=Strict${secure ? "; Secure" : ""}`;
const APP = appNamePattern;
const MOST = 16;
const KEPT_SECONDS = 30 * 24 * 3600;

/** The names a cookie's value lists: each once, only names of `form` (an app's, unless an account's is asked for). */
export const namesIn = (value: string | undefined, form: RegExp = APP): string[] => {
    const names: string[] = [];
    for (const each of (value ?? "").split(".")) if (form.test(each) && !names.includes(each)) names.push(each);
    return names.slice(-MOST);
};

const read = (): string[] => {
    try {
        return namesIn(
            document.cookie
                .split(/;\s*/)
                .find((part) => part.startsWith(`${NAME}=`))
                ?.slice(NAME.length + 1),
        );
    } catch {
        return [];
    }
};

const write = (apps: string[]) => {
    try {
        document.cookie = `${NAME}=${apps.join(".")}; ${attributes}; Max-Age=${apps.length ? KEPT_SECONDS : 0}`;
    } catch {
        // No cookies here: the sign-in pages do not hear of it.
    }
};

/** For the frame under an app's page: the visitor logged out of `app`. */
export const noteLeft = (app: string): void => {
    if (!APP.test(app)) return;
    write(namesIn([...read().filter((each) => each !== app), app].join(".")));
};

/** For the frame under the dock's page: `app` was noted until its session was ended, and it was (host/sign-out.ts). */
export const forgetLeft = (app: string): void => {
    const apps = read();
    if (apps.includes(app)) write(apps.filter((each) => each !== app));
};

/** For a sign-in page, as it starts: the apps that were noted, once. The cookie is removed. */
export const takeLeft = (): string[] => {
    const apps = read();
    if (apps.length) write([]);
    return apps;
};

// ACCOUNTS THAT SIGNED OUT OF THE DOCK where the sign-in pages' record could not be written: the same, for the
// account's own mark there (sign-in/device.ts `signedOut`: the account is listed, and its passkey is what gets back
// in). Account names, which are nothing secret; taking them up only ever makes the sign-in pages ask for a passkey.
// AN ACCOUNT'S NAME, BY THE ONE SHARED RULE FOR ONE (shared-ui account-form.ts `accountNamePattern`), which is not an
// app's: an account's name may begin with a digit, and one that does is noted as any other.
const OUT = secure ? "__Host-OUT" : "OUT";
const ACCOUNT = accountNamePattern;

const readOut = (): string[] => {
    try {
        return namesIn(
            document.cookie
                .split(/;\s*/)
                .find((part) => part.startsWith(`${OUT}=`))
                ?.slice(OUT.length + 1),
            ACCOUNT,
        );
    } catch {
        return [];
    }
};

const writeOut = (accounts: string[]) => {
    try {
        document.cookie = `${OUT}=${accounts.join(".")}; ${attributes}; Max-Age=${accounts.length ? KEPT_SECONDS : 0}`;
    } catch {
        // No cookies here: the sign-in pages do not hear of it.
    }
};

/** For the frame under the dock's page: `account` signed out of the dock. */
export const noteSignedOut = (account: string): void => {
    // (`namesIn` keeps only names: anything else given here is not written.)
    writeOut(namesIn([...readOut().filter((each) => each !== account), account].join("."), ACCOUNT));
};

/** For a sign-in page, as it starts: the accounts that were noted, once. The cookie is removed. */
export const takeSignedOut = (): string[] => {
    const accounts = readOut();
    if (accounts.length) writeOut([]);
    return accounts;
};

// THE NOTE IS READ BEFORE IT IS TAKEN UP TOO (gofractally/psibase#3409). It is the dock's word of a sign-out wherever
// the sign-in pages' record could not be written, and until a sign-in page starts it is the only word of it those
// pages have. A page that admits an account by the record alone and takes no note up (the switching page), or one that
// was open before the sign-out, would admit the account by a record that does not know: so the one rule that says who
// is in asks the note as well (sign-in/device.ts `inHere`). READ AND LEFT: taking it up, with what that does to the
// record and to the apps' sessions, stays the sign-in page's as it starts (`takeUpLeft`). By the account's number, as
// `forgetSignedOut` below; and with no exception for what names no account, so that on a doubt the answer is "noted".
/** Whether the note names `account` as one that signed out of the dock. Nothing is changed. */
export const notedSignedOut = (account: string): boolean => {
    const number = accountNumberFromString(account);
    return readOut().some((each) => each === account || accountNumberFromString(each) === number);
};

// AN ACCOUNT THAT WAS LOGGED IN TO AGAIN WITH ITS PASSKEY IS NO LONGER NOTED. The note is written by every sign-out
// of the dock (host/sign-out.ts: the frame cannot tell whether the record it marks is the sign-in pages'), and a
// sign-in page takes it up only as it starts. One that was open already, in another tab, can log the account in
// again while the note stands: the next page to start would take the older note up and sign the account out of
// every app once more. By the account's number: a name that is stored hashed is written two ways.
/** For a sign-in page: `account` proved itself with its passkey (sign-in/device.ts `markSignedOut`); the note of its sign-out is dropped. */
export const forgetSignedOut = (account: string): void => {
    const number = accountNumberFromString(account);
    const accounts = readOut();
    const others = accounts.filter((each) => each !== account && (number === 0n || accountNumberFromString(each) !== number));
    if (others.length !== accounts.length) writeOut(others);
};

// ACCOUNTS WHOSE KEY THE VAULT DID NOT SAY IT FORGOT WHEN THEY SIGNED OUT OF THE DOCK (gofractally/psibase#3400). The
// dock's sign-out does all the rest whatever the vault answered, and names the account here (host/sign-out.ts
// `keyNotes`): a third note of this host, BY THE SAME RULE AS THE TWO ABOVE (the same `attributes`, the same `namesIn`
// with an account's form: account names, which are nothing secret; the last sixteen; kept thirty days; written by a
// script of this origin and by nothing else). It says one thing of an account: the vault was asked to forget its key
// in this browser and did not say that it had. A sign-out of the dock as that account whose vault step was done drops
// the name (`forgetKeyStands`).
// THE LIMIT: A NOTE THAT IS NOT TAKEN UP WITHIN THE COOKIE'S LIFE IS LOST (thirty days; sooner in a browser that
// shortens what a script writes). The frame names the account in the record it writes as well (host/sign-out.ts
// `keyStandsWith`); where that record is not the sign-in pages' (kept apart) and the note is lost, the key stands
// with nothing said.
const STANDS = secure ? "__Host-KEYSTANDS" : "KEYSTANDS";

const readStands = (): string[] => {
    try {
        return namesIn(
            document.cookie
                .split(/;\s*/)
                .find((part) => part.startsWith(`${STANDS}=`))
                ?.slice(STANDS.length + 1),
            ACCOUNT,
        );
    } catch {
        return [];
    }
};

const writeStands = (accounts: string[]) => {
    try {
        document.cookie = `${STANDS}=${accounts.join(".")}; ${attributes}; Max-Age=${accounts.length ? KEPT_SECONDS : 0}`;
    } catch {
        // No cookies here: the sign-in pages do not hear of it.
    }
};

/** For the frame under the dock's page: the vault did not say it forgot `account`'s key. */
export const noteKeyStands = (account: string): void => {
    // (`namesIn` keeps only names: anything else given here is not written.)
    writeStands(namesIn([...readStands().filter((each) => each !== account), account].join("."), ACCOUNT));
};

/** For the frame under the dock's page: the vault said it forgot `account`'s key, and an older note of the account is dropped. By the account's number, as `forgetSignedOut`. */
export const forgetKeyStands = (account: string): void => {
    const number = accountNumberFromString(account);
    const accounts = readStands();
    const others = accounts.filter((each) => each !== account && (number === 0n || accountNumberFromString(each) !== number));
    if (others.length !== accounts.length) writeStands(others);
};

/** The accounts that were noted so, once. The cookie is removed. */
export const takeKeyStands = (): string[] => {
    const accounts = readStands();
    if (accounts.length) writeStands([]);
    return accounts;
};

// AN ASKER OF THE SIGN-IN PROBE THAT WAS LEFT (gofractally/psibase#3405). The signed-in page (sign-in/probe.ts) tells
// the dock whether this browser is signed in, and that somebody who logged out of the dock is not brought back in to
// it was read from the record kept in the storage that page sees (sign-in/probe-answer.ts). Under the dock, in a
// browser that keeps a framed origin's storage apart, that record is the frame's own copy, and IT IS GONE WHEN THAT
// STORAGE IS: the installed app, ended and started again after "Sign out", was told yes and went through the sign-in
// page by itself. A cookie of this host outlives the storage. So a FOURTH note of this host, BY THE SAME RULE AS THE
// THREE ABOVE (the same `attributes`, the same `namesIn` with an app's form; the last sixteen; kept thirty days;
// written by a script of this origin and by nothing else): the names of the probe's askers that were left. It says
// "this browser left the dock": no account, nothing secret.
// THE ONE DIFFERENCE: NOTHING TAKES IT ONCE. The other three are for the sign-in pages, and the first of those to
// start takes them away. This one is for the probe, which is asked at every start: IT STANDS UNTIL IT IS DROPPED BY
// NAME, and it is dropped in two kinds of place (gofractally/psibase#3452):
//   - THE FRAME under the asker's own page, where it finds the asker entered as an account again (host/frame.ts
//     `enter`, by host/entered-as.ts `askerEntered`): by whichever road the person came back.
//   - THE PERSON'S OWN DOING, before any frame has entered (by host/entered-as.ts `askerEnteredByPerson`): on a sign-in
//     page, where the person chose an account for the asker (a log-in they pressed for; an account made, recovered or
//     brought in; a row pressed: sign-in/passkey.ts `personChose`), and in the arriving frame, where a sign-up ends in
//     the asker and its host has its session (arrive.ts `finish`). The dock's page names the account from the node's
//     word before the frame under it enters: a tab that left the dock then, or a browser that ended, never reached the
//     frame's drop, and the note stood over somebody who had logged in.
// WHO SAYS IT: the dock's sign-out that the frame does (host/sign-out.ts `signOutOf`, wired in
// host/sign-out-frame.ts), and the sign-in page where it ends the dock's session at the person's press
// (`noteLeftByPress`).
// THE LIMIT: A NOTE THAT IS LOST (thirty days; sooner in a browser that shortens what a script writes) is a yes of
// the probe again, once a tab: the tab goes through the sign-in page and comes back, as before this note was kept.
// AND THE LIMIT THE OTHER WAY, WHICH STAYS: the dock entered BY ITSELF as another account of this browser that is in
// front (the person pressed the dock's own "Sign in", and nothing on a sign-in page). There is no press on a sign-in
// page, so nothing is dropped there. If that tab leaves the dock before the frame under it has entered, the note
// stands, and the next start does not bring that account in by itself: the dock shows its signed-out page once more,
// with its press to sign in.
const ASKER = secure ? "__Host-ASKERLEFT" : "ASKERLEFT";

const readAskers = (): string[] => {
    try {
        return namesIn(
            document.cookie
                .split(/;\s*/)
                .find((part) => part.startsWith(`${ASKER}=`))
                ?.slice(ASKER.length + 1),
        );
    } catch {
        return [];
    }
};

const writeAskers = (askers: string[]) => {
    try {
        document.cookie = `${ASKER}=${askers.join(".")}; ${attributes}; Max-Age=${askers.length ? KEPT_SECONDS : 0}`;
    } catch {
        // No cookies here: the probe does not hear of it.
    }
};

/** `asker` (an app that asks the sign-in probe: the dock) was left in this browser. */
export const noteAskerLeft = (asker: string): void => {
    // (`namesIn` keeps only names: anything else given here is not written.)
    writeAskers(namesIn([...readAskers().filter((each) => each !== asker), asker].join(".")));
};

/** For the signed-in page: whether `asker` is noted as left. Asking takes nothing away. */
export const askerLeft = (asker: string): boolean => readAskers().includes(asker);

/** For the frame under an asker's own page, and for the places of a person's own doing (the header above): `asker` is entered as an account again, and its note is dropped. None named: nothing is done. */
export const forgetAskerLeft = (asker: string | undefined): void => {
    const askers = readAskers();
    if (asker !== undefined && askers.includes(asker)) writeAskers(askers.filter((each) => each !== asker));
};

/**
 * For the sign-in page, where it ends `app`'s session at the person's press (sign-in/main.ts, the `intent=guest`
 * road: an app's sign-out that the frame under its page did not do). The dock is noted as left; any other app is no
 * asker of the probe, and nothing is noted for it.
 */
export const noteLeftByPress = (app: string): void => {
    if (app === DOCK_APP) noteAskerLeft(app);
};

// WHAT A SIGN-IN PAGE DOES WITH ITS OWN RECORDS FOR WHAT WAS NOTED, as it starts and before it decides anything for
// an app (sign-in/main.ts `start`). Each app that was left is left in the record. Each account that signed out of
// the dock stays listed, marked as signed out; AND EVERY APP THE RECORD SAYS IS ENTERED AS IT IS LEFT TOO: the
// dock's sign-out is the person's (host/sign-out.ts), and the frame that did it, kept apart from this record, could
// not know which apps those are. An app entered as another account is not touched. Answers the apps whose sessions
// the page then ends (its key store's part and the host's cookie), each once: those noted, then those found so.
// AND EACH ACCOUNT WHOSE KEY THE VAULT DID NOT SAY IT FORGOT IS NAMED SO IN THE RECORD (`stands`), the third note taken
// once, by a page that has that door.
export type TakeUpDoors = {
    /** The apps the sign-in pages' record says are entered as `account` (sign-in/device.ts `appsEnteredAs`). */
    entered(account: string): string[];
    /** The record says the visitor left `app` (sign-in/device.ts `rememberChoice`). */
    leave(app: string): void;
    /** The record marks `account` as signed out (sign-in/device.ts `markSignedOut`). */
    mark(account: string): void;
    /**
     * The record names `account` as one whose key the vault did not say it forgot (sign-in/device.ts `markKeyStands`;
     * gofractally/psibase#3400): the page then asks the vault again (sign-in/key-stands.ts). WHERE THIS DOOR IS NOT
     * GIVEN THE THIRD NOTE IS NOT TAKEN: it stays for a page that has the door.
     */
    stands?(account: string): void;
};

export const takeUpLeft = (doors: TakeUpDoors): string[] => {
    const apps = takeLeft();
    for (const app of apps) doors.leave(app);
    for (const account of takeSignedOut()) {
        for (const app of doors.entered(account)) {
            if (!APP.test(app)) continue;
            doors.leave(app);
            if (!apps.includes(app)) apps.push(app);
        }
        doors.mark(account);
    }
    // EACH STAYS NOTED UNTIL ITS SESSION WAS ENDED (`endLeft` forgets it then): a page that leaves before it ends
    // them (back from the vault's page, sent on to it, a key round) hands them to the next sign-in page. Those the
    // record named for an account with the rest: the record names them no longer. (The note holds the last sixteen.)
    for (const app of apps) noteLeft(app);
    // (The third note names accounts and nothing else: no app is left for it, and none is among those answered.)
    if (doors.stands) for (const account of takeKeyStands()) doors.stands(account);
    return apps;
};

// AND THEN, once the page's plugins can be called, THE SESSION OF EACH IS ENDED FROM THE PAGE'S SIDE (`endLeft`):
// the page's key store's part where it can be called at all (a page with no session of its own calls no plugin),
// and the app's host told to drop its session cookie WHATEVER THE KEY STORE KNEW: the session of an app the dock's
// sign-out left for this page, or could not end itself, may be one this page's key store never heard of. Each is
// tried, whatever came of the one before. ONE WHOSE HOST KEPT ITS SESSION IS NOTED AGAIN, and so is tried by the
// next sign-in page: it is not dropped from the list with a line in the console. (The record says it was left all
// the same: nothing enters it by itself in the meantime.)
export type EndLeftDoors = {
    /** The page's key store's part for `app` (sign-in/device.ts `logoutFor`). Not given: the plugins cannot be called here. */
    logout?: (app: string) => Promise<unknown>;
    /** The app's host is told to drop its session cookie (host/sign-out.ts `dropHostSession`). Rejects if it kept it. */
    drop(app: string): Promise<void>;
};

/** Ends the session of each of `apps`. Answers those whose host kept its session, which are noted again. */
export const endLeft = async (apps: string[], doors: EndLeftDoors): Promise<string[]> => {
    const standing: string[] = [];
    for (const app of apps) {
        if (doors.logout) await doors.logout(app).catch((e) => console.warn(e));
        try {
            await doors.drop(app);
            // (Ended: no longer noted. `takeUpLeft` noted it until now.)
            forgetLeft(app);
        } catch (e) {
            console.warn(`sign-in: the session at the app ${app} was not ended:`, e);
            standing.push(app);
        }
    }
    for (const app of standing) noteLeft(app);
    return standing;
};

// AND THIS HOST'S OWN SESSION (the supervisor's), which no record lists (host/sign-out.ts, its header). THE RULE: AN
// ACCOUNT MARKED AS SIGNED OUT IS ENTERED AT NO HOST A SIGN-IN PAGE BEGAN, THIS ONE INCLUDED. A sign-in page signs
// this host in as each account it brings to the browser, in ITS key store. The frame that does the dock's sign-out
// ends that session where its key store is this page's. Kept apart from it, the frame can only have the host drop
// its cookie: the token stays with this page's key store, and the node goes on taking it. (So does the session of
// an account that signed out before the frame ended this host's at all.) So a sign-in page, as it starts and once
// its plugins can be called: where its record marks somebody as signed out, it reads who its key store has this
// host entered as, and IF THAT IS AN ACCOUNT THE RECORD MARKS, this host is logged out there (the token retired at
// the node, the host told to drop its cookie, the key store's record of both removed). Entered as an account that
// is not marked, or as nobody: nothing is done, and no plugin is loaded. Nobody marked: the key store is not read.
// It goes by the record's mark and the key store, not by a note that is taken once: one that could not be ended (or
// not read) is found again by every sign-in page until it is.
export type EndOwnDoors = {
    /** The accounts the record marks as signed out (sign-in/device.ts `signedOutAccounts`). */
    signedOut(): string[];
    /** Who the page's key store has this host entered as; nobody: undefined. Rejects where that cannot be read (sign-in/device.ts `enteredHereAs`). */
    entered(): Promise<string | undefined>;
    /** The page's key store's part for this host (sign-in/device.ts `logoutFor`). Rejects if it was not done. */
    logout(): Promise<unknown>;
};

/** Ends this host's own session if it is that of an account marked as signed out. Answers that account; none ended: undefined. Rejects if it could not be read or ended. */
export const endOwn = async (doors: EndOwnDoors): Promise<string | undefined> => {
    const out = doors.signedOut();
    if (!out.length) return undefined;
    const account = await doors.entered();
    if (!account || !out.includes(account)) return undefined;
    await doors.logout();
    return account;
};
