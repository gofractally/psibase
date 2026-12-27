// WHO A PAGE'S APP IS ENTERED AS, for the frame (./frame.ts), from the two
// records that say it:
//   - the key store's sealed record `logged_in_user`[app]
//     (./session-reader.ts): what signing and the token go by. When it can
//     be read, IT IS THE ANSWER.
//   - the device's public record the sign-in pages keep (`accountFor`,
//     sign-in/device.ts): the answer only where the sealed record cannot
//     be read (WebKit without the key's cookie, a store of another form).
// The two are written a step apart by other documents, and they can drift.
// When the sealed record is readable the device's is read TOO, only to say
// so: a disagreement is logged ONCE for each (app, pair of values), naming
// the app and the fact, NEVER the accounts. NOTHING IS REPAIRED: both
// records are read and neither is written; putting them right is the
// sign-in pages'. The answer stays the sealed record's.
import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { DOCK_APP } from "./origin";
import type { SessionRead } from "./session-reader";

/**
 * `device`: the device's record for an app ("" a guest, undefined: no
 * choice), read when called. `log`: where a disagreement is said.
 * Returns the function the frame asks; what it remembers is only which
 * disagreements it has already said (so that each is said once).
 */
export const enteredAs = (device: (app: string) => string | undefined, log: (line: string) => void) => {
    const said = new Set<string>();
    return (app: string, read: SessionRead): string => {
        const recorded = device(app) || "";
        if (!read.ok) return recorded;
        const sealed = read.session.user ?? "";
        if (sealed !== recorded) {
            // (The pair is the set's key and goes nowhere else.)
            const pair = JSON.stringify([app, sealed, recorded]);
            if (!said.has(pair)) {
                said.add(pair);
                log(`the key store and this device's record differ on who the app ${app} is entered as; the key store's is used`);
            }
        }
        return sealed;
    };
};

/**
 * WHOSE STANDING NOTE "THIS ASKER OF THE SIGN-IN PROBE WAS LEFT" IS DROPPED WHERE A PAGE IS ENTERED (../left-list.ts
 * `forgetAskerLeft`; gofractally/psibase#3405): THE DOCK'S, WHERE THE DOCK'S OWN PAGE IS ENTERED AS AN ACCOUNT, and
 * nobody's anywhere else. The note says the dock was left; a frame that finds the dock entered as an account again
 * knows that it no longer was, by whichever road the person came back (a round of the sign-in page, an arrival, a
 * sign-in taken up from the vault's frame).
 * NOT EVERY ROAD PASSES HERE BEFORE A PERSON SEES THE DOCK SIGNED IN (gofractally/psibase#3452): the dock's page names
 * the account from the node's word, and this frame enters after that. A tab that leaves the dock in between, or a
 * browser that ends, never comes here, and the note stood over somebody who had logged in again. So where the person
 * came back BY THEIR OWN DOING the note is dropped at that doing (`askerEnteredByPerson`, below). This drop is for every
 * other road, and for those roads too once the frame is entered.
 *
 * `sessionApp`: the app of the origin of the window that opened the channel, as the browser gave it (frame.ts
 * `handle`), whose session the page is entered by. `shell`: what the channel names as its shell (./shell.ts `viewOf`):
 * none for a page's own channel; the dock's name on every other channel the dock opens (an app's plugin, a page it
 * carries). `as`: who the page's app is entered as, "" nobody. THE DOCK'S OWN PAGE is the dock's origin with no shell.
 * An app's own page says nothing of the dock, whoever it is entered as.
 */
export const askerEntered = (sessionApp: string, shell: string | undefined, as: string): string | undefined =>
    sessionApp === DOCK_APP && shell === undefined && as !== "" ? DOCK_APP : undefined;

/**
 * WHOSE STANDING NOTE IS DROPPED WHERE A PERSON CAME BACK BY THEIR OWN DOING, before any frame has entered
 * (gofractally/psibase#3452): THE DOCK'S, where the app is the dock, an account is named, the entry is the person's own
 * doing and the round is not a quiet one; nobody's anywhere else. It is asked in two kinds of place: the sign-in pages'
 * one door for a choice the person made (../sign-in/person-chose.ts, wired in ../sign-in/passkey.ts `personChose`), and
 * the arriving frame once the dock's host has its session (../arrive.ts `finish`).
 *
 * `app`: the app the person is on the way into. `account`: who as; none, nobody. `own`: the entry is the person's own
 * doing (the three places the vault is told so: a log-in they pressed for; an account made, recovered or brought in; a
 * row pressed. And the arrival at the end of a sign-up). `quiet`: the round is one no person began (../sign-in/quiet.ts).
 * That word and the app's name are an address's to write, and each of them only ever REFUSES the drop.
 */
export const askerEnteredByPerson = (app: string, account: string | undefined, own: boolean, quiet: boolean): string | undefined =>
    app === DOCK_APP && !!account && own && !quiet ? DOCK_APP : undefined;

/**
 * WHETHER THE KEY STORE'S RECORD IS BEHIND THE SIGN-IN PAGES': the device's record names an account for the app, and
 * the sealed record, read, does not say that account (it says nobody, or an earlier account). It comes of an entry
 * that told the sign-in pages and not the plugins: a new account whose keys the vault's own page placed for the
 * app on a round of the sign-in page that had no sign-in to make (arrived-list.ts `arrivedAt`). The frame then has
 * the sign-in the vault's page placed taken up before it answers who the app is entered as (frame.ts `seeded`),
 * as where its storage is kept apart. Nothing is concluded from a record that cannot be read: there the device's
 * record is the answer already.
 *
 * NEVER FOR AN ACCOUNT THAT SIGNED OUT (`out`: the device's record marks the account it names as signed out,
 * sign-in/device.ts `signedOut`): the key store says nobody because the person left, and the way back is the
 * account's passkey on the sign-in page. Nothing is taken up for it here.
 */
export const behind = (device: string | undefined, read: SessionRead, out: boolean): boolean => !out && !!device && read.ok && (read.session.user ?? "") !== device;

/**
 * WHAT A FRAME KEPT APART FROM THE SIGN-IN PAGES LOOKS AT, to learn whether anything is left to take up
 * (`nothingLeft`). All three are read; none writes.
 */
export interface Apart {
    /** The vault's frame's answer to `ks/held` for the app, as it came; undefined where this frame is not kept apart or the vault's frame did not answer (frame.ts `Legacy.held`). */
    held(app: string): Promise<unknown>;
    /** The frame's own note of what it took up last for the app, as it is stored (signed-mark.ts `takenUp`); null: none. */
    mark(app: string): string | null;
    /** Whether this frame's page is an app's page shown by the dock (origin.ts `underDock`). */
    dock(): boolean;
}

/** The number of the account `name` names; undefined for what names none. (The number, never the text: a hashed name is written two ways.) */
const numberOf = (name: unknown): bigint | undefined => (typeof name === "string" && accountNumberFromString(name)) || undefined;

/**
 * WHETHER NOTHING IS LEFT TO TAKE UP for `app`, where this frame is kept apart from the sign-in pages (Safari).
 * There the taking up (Supervisor `seedFromVault`) loads the legacy path and its plugins on EVERY load of a page,
 * to learn in nearly all of them that the app is entered as the account it was entered as before
 * (gofractally/psibase#2810). This says so beforehand, and ONLY WHEN THREE THINGS NAME ONE ACCOUNT, BY ITS NUMBER:
 *   - the key store's record, read (`read`): who the app is entered as here;
 *   - the frame's own note of what it took up last (`mark`: the account, and the moment its keys were placed);
 *   - the vault's frame beside this one (`held`): the account whose keys were placed for the app LAST, placed at
 *     THE VERY MOMENT THE NOTE NAMES. (Keys placed since are a new entry: another account, or this one again
 *     after it left.)
 * That is exactly the state in which the taking up would change nothing: the key store names the account, and the
 * note already says so. ANYTHING missing, unreadable or different is false, and the legacy path decides as before.
 * Never the other way round: this lets a load go WITHOUT the legacy path; it enters nobody, and writes nothing.
 *
 * NEVER when the app has just been entered as another account (`again`), under the dock (the legacy path enters the
 * app as the dock's account itself: `seedFromDock`), or where the key store's record is behind the sign-in pages'
 * (`isBehind`). The vault's frame is asked last, and only if the other two agree. If it does not answer, `held` is
 * undefined once the vault's client has waited its own limit (vault-client.ts), and the legacy path follows: nothing
 * waits here on a clock of its own.
 */
const nothingLeft = async (apart: Apart, app: string, again: boolean, isBehind: boolean, read: SessionRead): Promise<boolean> => {
    if (again || isBehind || apart.dock() || !read.ok) return false;
    const user = numberOf(read.session.user);
    if (user === undefined) return false;
    // (A note that is no note, a refusal of the storage: thrown, and that is "something is left", `takeUpFor`.)
    const noted = JSON.parse(apart.mark(app) ?? "null") as { account?: unknown; at?: unknown } | null;
    if (numberOf(noted?.account) !== user) return false;
    const held = (await apart.held(app)) as { partition?: unknown; accounts?: unknown; at?: unknown } | null | undefined;
    if (held?.partition !== true || !Array.isArray(held.accounts)) return false;
    // (As `seedFromVault` reads it: the first name is the account whose keys were placed last.)
    const latest = (held.accounts as unknown[]).filter((a): a is string => typeof a === "string")[0];
    return numberOf(latest) === user && typeof held.at === "number" && held.at === noted?.at;
};

/**
 * The frame's taking up of a sign-in for `origin`'s app (`seed`: frame.ts `Legacy.seed`), TOLD WHETHER THE KEY
 * STORE'S RECORD IS BEHIND (`behind`, from the device's record and the sealed one as they are read now; `signedOut`:
 * whether the device's record marks an account as signed out, for which nothing is ever taken up). A failure
 * of the reading or of the taking up is nobody signed in: it resolves all the same.
 *
 * `apart`: where given, the legacy path is NOT asked when nothing is left to take up (`nothingLeft`). Whatever
 * fails in learning that, the legacy path is asked as before.
 */
export const takeUpFor = async (
    seed: ((origin: string, again?: boolean, behind?: boolean) => Promise<void>) | undefined,
    origin: string,
    again: boolean,
    app: string | undefined,
    device: (app: string) => string | undefined,
    read: (app: string) => Promise<SessionRead>,
    signedOut: (account: string) => boolean,
    apart?: Apart,
): Promise<void> => {
    if (!seed) return;
    try {
        const named = app ? device(app) || undefined : undefined;
        const session = app ? await read(app) : undefined;
        const isBehind = !!session && behind(named, session, !!named && signedOut(named));
        if (apart && app && session && (await nothingLeft(apart, app, again, isBehind, session).catch(() => false))) return;
        await seed(origin, again, isBehind);
    } catch {
        // Nobody signed in.
    }
};
