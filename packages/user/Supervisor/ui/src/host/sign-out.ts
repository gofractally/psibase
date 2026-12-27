// AN APP'S OWN "LOG OUT", done by the supervisor's frame under the app's
// page (gofractally/psibase#2390).
//
// The page asks by a message (`sign-out`, common-lib's `account.signOut()`);
// the frame reads the app from the ORIGIN of the window that posted and
// acts for that app and no other. Nothing is navigated, so no address
// exists that logs anyone out: a visit to the sign-in page's log-out
// address, which any site can cause, only asks (sign-in/main.ts).
//
// WHAT IS DONE, in this order:
//   1. the key store's part, as the sign-in page had it done
//      (`host:login` logout for the app): the user's token for the app
//      is retired at the node, the app's host is told to drop its session
//      cookie, the record of who the app is entered as is removed;
//   2. the vault's frame under the app's page is told the app was left
//      (`ks/left`): what it keeps there that carries the account's vault
//      secret is deleted (the dock's grant, in a browser that keeps the
//      vault's storage apart under the dock's page);
//   3. the sign-in pages' record that the visitor LEFT this app, so that
//      the app is not entered again by itself: written directly where this
//      frame sees that record, noted in a cookie of this host where it is
//      kept apart from it (../left-list.ts);
//   4. no note is left of an arrival at this app, nor (the dock) of the
//      account that signed out (../arrived-list.ts `forgetArrival`): the
//      next sign-in page would take it up as an account that has just
//      arrived, and enter the app as it with no sign-in.
// True only when all were done. Anything else: false, and the page visits
// the sign-in page, which asks the visitor and does it there.
//
// WHERE STEP 1 FAILS NOTHING MORE IS DONE: the app's session may stand, and nothing may say that it does not.
// BUT ONE THING: THE NOTE OF AN ARRIVAL (step 4) IS DROPPED ALL THE SAME. That note says nothing of the session. It
// is a pass, good for five minutes: the next sign-in page that starts lists the account as one that has just
// arrived, makes it the current one and records the app as entered as it, and asks for no sign-in. Step 1 can fail
// with half of it done (`endSession`: the plugins' logout, then the host's cookie, and either can reject), and the
// person pressed "Log out": the page they are sent to must not take them for somebody who has just arrived. What
// that page then knows of the app is what its own record says, and its question ends the session on a press.
// WHERE STEP 2 FAILS (the vault's frame did not say it was done) STEPS 3 AND 4 AND ALL THAT FOLLOWS BELOW ARE DONE ALL
// THE SAME, and the answer is false (gofractally/psibase#3400). By then the key store's part is done and the app's
// session is over. Once the sign-out stopped there: the record went on saying the app is entered, nothing was noted,
// and, from the dock, every other app's session stood.
//
// THE DOCK'S "SIGN OUT" IS THE PERSON'S (`home.<network>`, under whose page every other app's runs): the account
// that leaves is told to the vault with step 2, which then forgets that account's signing key in this browser and
// makes every copy of it kept elsewhere stop standing (Vault keystore.ts `ks/left` with `account`, frame.ts). Nobody
// gets back in as it without its passkey. The account stays LISTED on the sign-in page, marked as signed out
// (`signedOut`, sign-in/device.ts): the way back is "Log in as <name>" and one use of the passkey. Another account
// of this browser is not touched, and neither is what the account kept on this device (plugins' tables). Another
// app's "Log out" leaves that app and forgets nothing.
//
// AND IT ENDS THAT ACCOUNT'S SESSION AT EVERY APP, not at the dock alone. Each app's host has a session of its own
// (a cookie of that host, and the account's token for the app in the key store), made when the app was entered: by
// a round of the sign-in page, or by this frame for an app the dock shows (supervisor.ts `seedFromDock`). Left
// standing, the node went on answering that host's pages as the account that left, at the app's own address and
// in the dock's frame for whoever signed in next; and the token kept in the key store entered the app as that
// account again with no key (Host auth `set-logged-in-user` uses a token it holds before it asks for a signature).
// So, AFTER the four steps above (the key is forgotten and the record written first: nothing here delays them; a
// failure of the key store's part leaves the other apps as they were), EVERY OTHER APP THE SIGN-IN PAGES' RECORD SAID IS ENTERED
// AS THE ACCOUNT THAT LEAVES is taken through what its own "Log out" does (`end`): its token retired at the node
// and forgotten, its host told to drop its session cookie, the key store's record of it removed. The record says
// of none of them any more that it is entered as that account (`leftIn`, step 3), and no note of an arrival of
// that account is left anywhere (step 4).
//   - WHICH APPS: the record's own entries (`enteredIn`), read by this frame. No list of apps is kept here, and
//     nothing a page says names one. An app entered as ANOTHER account is that account's, and is not touched:
//     neither by the record's word nor, where the two differ, by the key store's (`endSessionAs`).
//   - AND THIS HOST'S OWN, ALWAYS, whatever the record says and where there is none (`SUPERVISOR_APP`, last). The
//     sign-in pages sign this host in as every account they bring to the browser (sign-in/device.ts `claimByName`,
//     `syncAccounts`: "signed in to the supervisor only"), and their record of which app is entered as whom never
//     lists it. Left standing, this host went on answering as the account that left, with a token the node still
//     took (seen on a node: `/common/whoami` here named the account after the dock's sign-out). It is ended as
//     any other app's is: by the key store's word of who it is entered as, noted until it is, once.
//   - WHO MAY HAVE IT DONE: the page whose ORIGIN is the dock's, as the browser gave it for the window that
//     posted, and no other. Any other app's page is answered for its own app alone, as before, whatever the
//     record says of other apps. The account is never a page's word either: the key store's, else the record's.
//   - NONE IS LEFT STANDING SILENTLY. Each of those apps is NOTED for the sign-in pages (../left-list.ts) before
//     the record forgets which they are, and its note is dropped once its session was ended (`settled`). So one
//     that COULD NOT BE ENDED stays noted, and so does every one not yet reached if this frame is gone before
//     it was done (the tab closed; the page, which waits only so long, gone on to the sign-in page). The others
//     are ended all the same, and the answer is FALSE: the page visits the sign-in page, as for any sign-out that
//     was not done here. A sign-in page, as it starts and before it decides anything, ends each noted app's
//     session from its own side (the key store's part again, and the host's cookie: sign-in/main.ts), or notes
//     it again for the next one where the host still kept it (../left-list.ts `endLeft`). (The note holds only
//     so many names, `MOST` there: with more apps than that, those ended first go without one meanwhile.)
//   - NOT CLOSED HERE: ANOTHER WINDOW OF THE DOCK, LEFT OPEN ON AN APP. It hears that the dock is nobody's as soon
//     as the key store's part is done for the dock (step 1: the first thing done), discards its apps' frames and
//     makes the one in front again for nobody; and a frame made under a dock that is nobody's is served as whoever
//     ITS APP is entered as (the dock carries a page's requests only while somebody is signed in to it). Made in
//     the moment before that app's session is ended here, it is told the account that left, draws its figures, and
//     keeps them on the screen until it is loaded again (seen on a node, for an app that had a session of its own).
//     Nothing can be done as the account from there: its token is retired and its key forgotten. Ending the dock's
//     own session LAST would close it, and would leave the dock's host answering as the account wherever this
//     frame is gone mid-way; so it is not done that way without the dock's host session being ended first.
//   - WHERE THIS FRAME DOES NOT SEE THE RECORD (kept apart) it cannot know the apps. The account is noted, and
//     the sign-in pages, taking the note up, leave every app THEIR record says is entered as it
//     (sign-in/main.ts, sign-in/device.ts `appsEnteredAs`). Until one of them is opened those hosts' cookies
//     stand; nobody signs in on this browser without passing one.
//     THE ACCOUNT IS NOTED WHATEVER THIS FRAME FINDS UNDER THE RECORD'S NAME (gofractally/psibase#2831). A frame
//     cannot tell that the record it reads is the sign-in pages': kept apart under the dock's page it has one of
//     its own under that name, which this frame writes itself for an app the dock shows (supervisor.ts
//     `seedFromDock`). Taking "there is a record" for "it is theirs", the dock's sign-out marked that copy, found
//     in it none of the apps the person had entered at their own addresses, and told the sign-in pages nothing:
//     each of those apps went on as the account that left, also for whoever signed in next. So the note is the
//     same in both: where the record written here IS theirs, the page that takes the note up finds the account
//     marked and no app entered as it, and does nothing.
//     WHAT IS NOTED FOR THE DOCK'S SIGN-OUT IS THE ACCOUNT, NOT THE DOCK (`notes`). The sign-in pages leave the
//     dock with the account's other apps where their record says it is entered as that account. A note of the
//     dock as an app would be taken up whoever is in it by then: somebody who came to Home since by no sign-in
//     page (an invite's link: ../arrived-list.ts) would be signed out of it by the one who left before them.
//     AND A NOTE THAT IS OLDER THAN THE ACCOUNT'S NEXT LOG-IN IS DROPPED BY THAT LOG-IN (sign-in/device.ts
//     `markSignedOut`, ../left-list.ts `forgetSignedOut`): it is the account's own passkey that takes it back.
//     THIS HOST'S OWN session is ended here there too, as far as this frame can: its cookie is dropped (the
//     cookie is the browser's, whoever's storage this is). The token is retired only where THIS frame's key store
//     holds it (`endSessionAs`: a key store that knows nobody at the app has no token to give up); one the
//     sign-in pages' own key store holds is not retired from here. THEY retire it: a sign-in page, as it starts,
//     logs this host out where its key store has it entered as an account its record marks as signed out
//     (../left-list.ts `endOwn`).
//   - THE VAULT DID NOT SAY IT FORGOT THE ACCOUNT'S KEY (step 2 failed; gofractally/psibase#3400): all of the above
//     is done all the same, and THE ACCOUNT IS NAMED AS ONE WHOSE KEY STANDS, in two places, as its sign-out is: in
//     the record this frame writes, in the list `keyStands` beside `accounts` (names, not a mark on an entry: the
//     list stands whatever becomes of the entry), and in a note of this host (`keyStands`; ../left-list.ts),
//     whatever this frame finds under the record's name. WITH THE OTHER NOTES, BEFORE ANY OTHER APP'S SESSION IS
//     ENDED: the vault's frame may take long to fail, the page waits only so long, and a frame that is gone while
//     the sessions are being ended has named the account already. A sign-out of the dock whose vault step WAS done
//     takes the account's name out of both. Nothing here reads either: they are for the sign-in pages. Nobody named
//     as leaving the dock: there is no account to name, and the answer is false all the same.
//   - THAT THE DOCK WAS LEFT IS SAID FOR THE SIGN-IN PROBE TOO (gofractally/psibase#3405). The dock's page, told
//     nobody by the node, asks the signed-in page whether this browser is signed in, and a yes sends it through the
//     sign-in page by itself (sign-in/probe.ts). That the dock was left is read there from the record written in
//     step 3. Kept apart under the dock's page that record is this frame's own copy, and it is gone when the frame's
//     storage is (the installed app, ended and started again): the person who signed out was taken to the sign-in
//     page at the next start. So the dock's sign-out says it in a note of this host as well, WHICH STANDS until the
//     frame finds the dock entered as an account again (../left-list.ts `noteAskerLeft`; frame.ts `enter`), OR UNTIL
//     THE PERSON COMES BACK TO THE DOCK BY THEIR OWN DOING, which is known before that frame enters (a choice made on
//     a sign-in page, sign-in/passkey.ts `personChose`; the end of a sign-up, ../arrive.ts `finish`;
//     gofractally/psibase#3452). It is said whoever is named as leaving, or nobody; with a record here or without
//     one; and where the vault's step failed. Not where step 1 failed: the dock's session stands, and the person is
//     still entered.
import { appNamePattern, isAccountName } from "../../../../../shared-ui/lib/account-form.ts";

import { DOCK_APP, originOfApp, serviceFromOrigin, SUPERVISOR_APP } from "./origin";

/** The sign-in pages' record of accounts (sign-in/device.ts). */
const DEVICE_RECORD = "psibase.accounts.v1";

export type SignOutDoors = {
    /** The key store's part, for the app of `origin`. Rejects if it was not done. Answers the account the app was entered as, where it knew one. */
    logout(origin: string): Promise<string | undefined | void>;
    /** THE DOCK ONLY: `account`'s session at another app, `app` (this host's own among them), is ended as that app's own "Log out" ends it; a session there that is another account's is left as it is. Rejects if it was not ended. */
    end(app: string, account: string): Promise<void>;
    /** THE DOCK ONLY: drops the note of `app`, whose session was ended (left-list.ts `forgetLeft`). */
    settled(app: string): void;
    /** The vault's frame here is told `app` was left, and (the dock only) as which account. Rejects if it did not say it was done. */
    left(app: string, account?: string): Promise<void>;
    /** The sign-in pages' record, as this frame sees it; null: it does not (kept apart, or none was ever made). */
    record(): string | null;
    /** Writes the sign-in pages' record. */
    write(record: string): void;
    /** Notes the app, and (the dock only) the account that signed out, where the sign-in pages will find them (left-list.ts). */
    note(app: string, account?: string): void;
    /** Drops what is noted of an arrival at the app, and (the dock only) of the account that signed out (arrived-list.ts). */
    arrived(app: string, account?: string): void;
    /** THE DOCK ONLY, for the account that leaves: `stands`, the vault did not say it forgot the account's key, and the account is noted as one whose key stands; not `stands`, it did, and an older such note of the account is dropped (left-list.ts; `keyNotes`). */
    keyStands(account: string, stands: boolean): void;
    /** THE DOCK ONLY: `app` (the dock) is noted as left for the sign-in probe, a note that stands (left-list.ts `noteAskerLeft`). */
    asker(app: string): void;
};

// AN ACCOUNT'S NAME AND AN APP'S NAME ARE WHAT THE ONE SHARED RULE SAYS (shared-ui account-form.ts: `isAccountName`,
// `appNamePattern`), and this file has no pattern of its own. It had one, for both, that wanted a leading letter: an
// account's name may begin with a digit, and the dock's sign-out as such an account was taken for one that names
// nobody (the vault not told which account left, nobody marked, nothing noted for the sign-in pages).

/**
 * The record with `app` marked as left ("": the visitor logged out of it; device.ts `rememberChoice`) and, given
 * `account` (the dock's sign-out, the person's), that account's entry marked as signed out (it stays listed; nothing
 * else of it changes, and no other account's entry is touched) AND EVERY APP THE RECORD SAYS IS ENTERED AS THAT
 * ACCOUNT MARKED AS LEFT TOO: an app entered as another account, or as nobody, stays as it is. Undefined: not a record.
 *
 * `keyStands`, given with `account`: what the vault's step came to for that account. True: it is named in the record's
 * list of the accounts whose key the vault did not say it forgot (`keyStandsWith`); false: it is taken out of it. Not
 * given, or no account: the list is as it was.
 */
export const leftIn = (record: string, app: string, account?: string, keyStands?: boolean): string | undefined => {
    try {
        const device = JSON.parse(record) as { apps?: Record<string, unknown>; accounts?: unknown; keyStands?: unknown } | null;
        if (typeof device !== "object" || device === null || Array.isArray(device)) return undefined;
        const accounts =
            account !== undefined && Array.isArray(device.accounts)
                ? { accounts: device.accounts.map((entry) => (typeof entry === "object" && entry !== null && (entry as { name?: unknown }).name === account ? { ...entry, signedOut: true } : entry)) }
                : {};
        const apps = typeof device.apps === "object" && device.apps !== null ? device.apps : {};
        const theirs = account === undefined ? {} : Object.fromEntries(Object.keys(apps).filter((each) => apps[each] === account).map((each) => [each, ""]));
        const { keyStands: was, ...rest } = device;
        const stands = account === undefined || keyStands === undefined ? was : keyStandsWith(was, account, keyStands);
        return JSON.stringify({ ...rest, ...accounts, apps: { ...apps, ...theirs, [app]: "" }, ...(stands === undefined ? {} : { keyStands: stands }) });
    } catch {
        return undefined;
    }
};

/**
 * WHO THE RECORD'S LIST `keyStands` NAMES, as it is found in a record: an account's names only, each once, in the
 * list's order; what is found there that is no list names nobody. ITS ONE READER, for the frame that writes the list
 * (`keyStandsWith`) and for the sign-in pages that act on it (sign-in/device.ts `keyStandsAccounts`).
 */
export const keyStandsIn = (found: unknown): string[] => [...new Set((Array.isArray(found) ? found : []).filter((name): name is string => typeof name === "string" && isAccountName(name)))];

/**
 * THE RECORD'S LIST OF THE ACCOUNTS WHOSE KEY THE VAULT DID NOT SAY IT FORGOT (`keyStands`, beside `accounts`), with
 * `account` named in it, last (`stands`), or taken out of it. NAMES, NOT A MARK ON AN ENTRY: an entry is made anew
 * from the chain's facts and dropped by roads that ask the vault nothing (sign-in/device.ts), and the key stands
 * whatever became of the entry. An account's names only, each once; what is found there that is no list counts as
 * none (`keyStandsIn`). Undefined: nobody is named, and no list is kept.
 */
export const keyStandsWith = (found: unknown, account: string, stands: boolean): string[] | undefined => {
    const others = keyStandsIn(found).filter((name) => name !== account);
    const names = [...new Set(stands ? [...others, account] : others)];
    return names.length ? names : undefined;
};

/** Who the record says `app` is entered as; nothing where it says nobody, or is not a record. */
export const enteredAsIn = (record: string, app: string): string | undefined => {
    try {
        const name = (JSON.parse(record) as { apps?: Record<string, unknown> } | null)?.apps?.[app];
        return typeof name === "string" && isAccountName(name) ? name : undefined;
    } catch {
        return undefined;
    }
};

/**
 * The apps the record says are entered as `account`, other than `but`: names of an app's form only, each once, in
 * the record's order. None where it is not a record, or says so of none, or `account` is no account's name (an app
 * the visitor left is kept there under the empty name, which is nobody's).
 */
export const enteredIn = (record: string, account: string, but: string): string[] => {
    try {
        if (!isAccountName(account)) return [];
        const apps = (JSON.parse(record) as { apps?: unknown } | null)?.apps;
        if (typeof apps !== "object" || apps === null || Array.isArray(apps)) return [];
        return Object.keys(apps).filter((app) => app !== but && appNamePattern.test(app) && (apps as Record<string, unknown>)[app] === account);
    } catch {
        return [];
    }
};

export const signOutOf = async (origin: string, doors: SignOutDoors, mine: string = window.origin): Promise<boolean> => {
    const app = serviceFromOrigin(origin, mine);
    if (!app) return false;
    try {
        // (Read before the key store's part, which may be what removes it: who the sign-in pages say the app is entered as.)
        const before = doors.record();
        const recorded = before === null ? undefined : enteredAsIn(before, app);
        let said: string | undefined | void;
        try {
            said = await doors.logout(origin);
        } catch (e) {
            // THE KEY STORE'S PART FAILED, AND THE NOTE OF AN ARRIVAL GOES ALL THE SAME (the header, at step 1). For
            // the dock, with the account the sign-in pages' record names: the key store gave no word of it.
            doors.arrived(app, app === DOCK_APP ? recorded : undefined);
            throw e;
        }
        // THE ACCOUNT THAT LEAVES, for the dock and no other app: the key store's word, else the sign-in pages'.
        const account = app === DOCK_APP ? (typeof said === "string" && isAccountName(said) ? said : recorded) : undefined;
        // THE VAULT'S STEP, AND WHATEVER COMES OF IT THE REST IS DONE (the header says why; gofractally/psibase#3400):
        // one that failed is taken as a session that could not be ended is, below. Said in the answer, at the end.
        let vaultDone = true;
        try {
            await doors.left(app, account);
        } catch (e) {
            console.warn("client host: the vault did not say that what it keeps for the app was deleted:", e);
            vaultDone = false;
        }
        const record = doors.record();
        const left = record === null ? undefined : leftIn(record, app, account, !vaultDone);
        // THE PERSON'S: the other apps the record says are entered as the account that leaves (the header says
        // which, by whose word, and what becomes of one whose session is not ended). Each is noted until it is,
        // BEFORE the record forgets which they are.
        // AND THIS HOST'S OWN, which the record never lists and which is the account's all the same: always, with
        // a record or without one, once (last: a note that is full drops its oldest names, and this is the newest).
        const listed = account === undefined || record === null ? [] : enteredIn(record, account, app);
        const others = account === undefined ? [] : [...listed.filter((other) => other !== SUPERVISOR_APP), SUPERVISOR_APP];
        for (const other of others) doors.note(other);
        // (Never a record made here where there is none.)
        if (left !== undefined) doors.write(left);
        // THE DOCK WAS LEFT, FOR THE SIGN-IN PROBE (gofractally/psibase#3405; the header says why a note): whoever is
        // named as leaving, or nobody, and with a record here or without one. HERE AND NO EARLIER: a page of the dock
        // that is entered while this runs is still told the account until the record above says the dock was left
        // (./entered-as.ts: the record answers where the key store's cannot be read), and the frame drops this note
        // where it finds the dock entered as an account (frame.ts `enter`). AND NO LATER: before the other apps'
        // sessions are ended, as the other notes are.
        if (app === DOCK_APP) doors.asker(app);
        // NOTED FOR THE SIGN-IN PAGES where no record was written, AND ALWAYS FOR THE DOCK'S SIGN-OUT: the record
        // written here may be this frame's own copy, which the sign-in pages never read (the header says how).
        if (left === undefined || account !== undefined) doors.note(app, account);
        // AND WHAT BECAME OF THE ACCOUNT'S KEY, the same way and for the same reason: noted where the vault did not say
        // it forgot it, an older note of the account dropped where it did. HERE, before the other apps' sessions are
        // ended: a frame that is gone while they are has said it (the header).
        if (account !== undefined) doors.keyStands(account, !vaultDone);
        doors.arrived(app, account);
        // Each is tried, whatever came of the one before it.
        const standing: string[] = [];
        if (account !== undefined)
            for (const other of others) {
                try {
                    await doors.end(other, account);
                    doors.settled(other);
                } catch (e) {
                    console.warn(`client host: the session at the app ${other} was not ended here:`, e);
                    standing.push(other);
                }
            }
        // (Noted again, last: the note drops its oldest names for new ones.)
        for (const other of standing) doors.note(other);
        return vaultDone && standing.length === 0;
    } catch (e) {
        console.warn("client host: the app was not logged out here:", e);
        return false;
    }
};

/** The doors of a document of the supervisor's origin. */
export const browserDoors = (
    logout: (origin: string) => Promise<string | undefined | void>,
    end: (app: string, account: string) => Promise<void>,
    settled: (app: string) => void,
    left: (app: string, account?: string) => Promise<void>,
    note: (app: string, account?: string) => void,
    arrived: (app: string, account?: string) => void,
    keyStands: (account: string, stands: boolean) => void,
    asker: (app: string) => void,
): SignOutDoors => ({
    logout,
    end,
    settled,
    left,
    record: () => window.localStorage.getItem(DEVICE_RECORD),
    write: (record) => window.localStorage.setItem(DEVICE_RECORD, record),
    note,
    arrived,
    keyStands,
    asker,
});

/**
 * The key store's part, and then the app host's session cookie whatever the
 * key store knew: an app that was entered without this frame's store
 * hearing of it (a sign-up that arrived by another frame) has a session
 * all the same, and "Log out" ends it. The node takes this from the
 * supervisor's origin and no other (`/common/set-host-cookie`).
 */
export const endSession = async (origin: string, supervisor: { hostSignOut(origin: string): Promise<string | undefined | void> }): Promise<string | undefined> => {
    const was = await supervisor.hostSignOut(origin);
    await dropHostSession(origin);
    return typeof was === "string" ? was : undefined;
};

/**
 * THE DOCK'S SIGN-OUT, for ANOTHER app than the dock (`SignOutDoors.end`): `account`'s session at `app` is ended as
 * `endSession` ends the calling page's. The key store's part first, done only where the key store has the app
 * entered as `account` (supervisor.ts `hostSignOutAs`). WHERE IT HAS THE APP ENTERED AS ANOTHER ACCOUNT, the host's
 * session is that account's, whatever the sign-in pages' record said: nothing more is done, and its cookie stays.
 * Otherwise (it was `account`'s, or the key store knew nobody there: a session made by a frame whose store this is
 * not) the app's host is told to drop its session cookie. The origin asked is made here, from the app's name and
 * this document's own network (origin.ts `originOfApp`). Rejects if any of it was not done.
 */
export const endSessionAs = async (
    app: string,
    account: string,
    supervisor: { hostSignOutAs(origin: string, account: string): Promise<string | undefined | void> },
    drop: (origin: string) => Promise<void> = dropHostSession,
    mine: string = window.origin,
): Promise<void> => {
    const origin = originOfApp(app, mine);
    if (!origin) throw new Error("not an app of this network");
    const was = await supervisor.hostSignOutAs(origin, account);
    if (typeof was === "string" && was !== account) return;
    await drop(origin);
};

/**
 * The vault's frame under this page is told `app` was left (Vault keystore.ts `ks/left`), and with `account` that the
 * person signed out as it. Rejects unless it answers that it was done: for an account, that it forgot THAT account.
 */
export const vaultLeft = async (app: string, vault: (request: { op: "ks/left"; app: string; account?: string }) => Promise<{ ok: boolean; value?: unknown }>, account?: string): Promise<void> => {
    const answer = await vault({ op: "ks/left", app, ...(account === undefined ? {} : { account }) });
    const value = answer.value as { dropped?: unknown; forgot?: unknown } | undefined;
    if (!answer.ok || typeof value?.dropped !== "number") throw new Error("the vault did not say what it keeps for the app was deleted");
    if (account !== undefined && value.forgot !== account) throw new Error("the vault did not say it forgot the account's key");
};

/**
 * What is noted for the sign-in pages: THE ACCOUNT that signed out of the dock, which is the person's sign-out
 * (they leave every app their record says is entered as it, the dock among them); for any other "Log out", which
 * names no account, THE APP. Never the dock as an app beside its account: the header says what that would do.
 */
export const notes = (left: (app: string) => void, signedOut: (account: string) => void) => (app: string, account?: string): void => {
    if (account !== undefined) signedOut(account);
    else left(app);
};

/**
 * What is noted for the sign-in pages of the account's key after the vault's step of the dock's sign-out
 * (`SignOutDoors.keyStands`): THE ACCOUNT, where the vault did not say it forgot the key (`stands`); where it did, an
 * older note of that account is dropped (`gone`).
 */
export const keyNotes = (stands: (account: string) => void, gone: (account: string) => void) => (account: string, standing: boolean): void => {
    if (standing) stands(account);
    else gone(account);
};

/** The app host at `origin` is told to drop its session cookie. Rejects if it kept it. */
export const dropHostSession = async (origin: string): Promise<void> => {
    const cleared = await fetch(`${origin}/common/set-host-cookie`, {
        method: "POST",
        credentials: "include",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name: "SESSION", value: "", maxAge: 0, httpOnly: true }),
    });
    if (!cleared.ok) throw new Error(`the app's host kept its session (${cleared.status})`);
};
