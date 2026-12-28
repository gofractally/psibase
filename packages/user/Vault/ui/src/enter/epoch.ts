import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
// (From a file that imports nothing: this one is in the frame's own small script, frame.ts.)
import { fromB64Url, toB64Url } from "../passkey/labels";
// WHAT THE VAULT KEEPS IN ITS HOST'S COOKIES: an account's epoch, and the secret of each hold of what a passkey
// unlocked. This is the one file of the vault that names the browser's cookies (rules.test.ts holds that).
//
// An account's EPOCH in this browser: a number that only goes up, raised
// when the account is signed out of the browser everywhere or when keys of
// its vault are destroyed. A grant carries the epoch it was made at; a
// frame drops a grant that is behind (gofractally/psibase#2334, section 4).
//
// It has to be readable from every partition, and nothing a frame stores
// is. PROVISIONAL: it is kept in a cookie on the vault's host
// (`__Host-VE-<account>`), written and read by script. It is not a secret,
// and a cookie that is missing or cannot be read counts as "behind", so a
// failure to read it costs a hop and gives nothing away. Where the epoch
// lives (this cookie, or the node's storage for the user) is still an open
// question of the design; this is the one place that would change.
const NAME = accountNamePattern;
const cookieOf = (account: string) => `__Host-VE-${account}`;
/** 400 days: as long as a browser keeps a cookie. Written again, with its whole life, by whoever asks the present epoch (`presentEpoch`: a grant made, a key file's key kept, a vault opened, a key an unlock keeps) and by a raise; a reading alone (`epochs`) writes nothing. */
const KEEP_S = 400 * 24 * 60 * 60;
/** What every cookie of the vault's is written with: for this host alone, over https, and sent with no request another site starts. */
const ATTRIBUTES = "Path=/; Secure; SameSite=Strict";

/** The present epoch of every account this browser has one for. */
export const epochs = (): Record<string, number> => {
    const found: Record<string, number> = {};
    let cookies = "";
    try {
        cookies = document.cookie;
    } catch {
        return found;
    }
    for (const part of cookies.split(";")) {
        const [name, value] = part.trim().split("=");
        if (!name?.startsWith("__Host-VE-") || !/^\d{1,9}$/.test(value ?? "")) continue;
        const account = name.slice("__Host-VE-".length);
        if (NAME.test(account)) found[account] = Number(value);
    }
    return found;
};

const epochCookie = (account: string, epoch: number) => `${cookieOf(account)}=${epoch}; ${ATTRIBUTES}; Max-Age=${KEEP_S}`;
const write = (account: string, epoch: number) => {
    document.cookie = epochCookie(account, epoch);
};
/**
 * A cookie written by one who reads back what the browser kept, and goes by that alone: a browser that refuses the
 * write WITH AN ERROR has not kept it either, and is not let end what its caller is in the middle of.
 */
const tryWrite = (cookie: string) => {
    try {
        document.cookie = cookie;
    } catch {
        // Not kept: the read back says so.
    }
};

/** The account's present epoch, made 1 if it has none yet: what a new grant is made at. */
export const presentEpoch = (account: string): number => {
    if (!NAME.test(account)) throw new Error("not an account name");
    const now = epochs()[account] ?? 1;
    write(account, now);
    const kept = epochs()[account];
    if (kept !== now) throw new Error("This browser did not keep what the vault has to remember about the account.");
    return now;
};

// ------------------------------------------------------------------------------------------- the hold secrets
//
// WHAT A PASSKEY UNLOCKED IS HELD FOR TEN MINUTES UNDER A SECRET OF ITS OWN (passkey/held.ts; gofractally/
// psibase#3451). The record of a hold lies in one place's storage, which a sign-out told to another place cannot
// reach, and a NUMBER that says "signed out since" is undone by whoever writes the number back. So what crosses for
// a hold is a secret THAT IS GONE: each hold is sealed under 32 random bytes kept in a cookie of this host,
// `__Host-VH-<id>`, and every raise of any account's epoch removes them all (`raiseEpoch`). What is gone cannot be
// written back by somebody who never had it.
//
// ONE COOKIE FOR EACH HOLD. Written once, by the hold, with a value made then: never renewed, and never a value
// that was read, so that no hold puts back what a raise removed. Its life is the hold's ten minutes and one more;
// nothing ends it sooner but a raise. The `id` names it in the hold's record and is not secret; it is never the
// hold's handle nor made from it.
//
// WHAT IT COSTS: the value goes to the node in the Cookie header of every request to the vault's host while it
// lives, and the node sees how many holds live. It is half a lock: it opens nothing without the hold's record, which
// never leaves this device.
const HOLD_PREFIX = "__Host-VH-";
const HOLD = /^__Host-VH-([A-Za-z0-9_-]{11})$/;
/** A hold secret's value as text: 32 bytes. */
const HOLD_VALUE = /^[A-Za-z0-9_-]{43}$/;
/** The hold's ten minutes (passkey/held.ts) and one more: the hold's own time ends it first. */
const HOLD_S = 11 * 60;

/** The secret of one hold: the `id` its cookie is named by, and its 32 bytes. */
export interface HoldSecret {
    id: string;
    value: Uint8Array;
}

/**
 * EVERY COOKIE THIS DOCUMENT IS SHOWN WHOSE NAME BEGINS AS A HOLD SECRET'S DOES, as its name and its value's text:
 * WHATEVER FOLLOWS IN THE NAME AND WHATEVER THE VALUE IS (somebody at the machine can write either). What a raise
 * removes and counts. None where the browser refuses the read.
 */
const holdCookies = (): [name: string, value: string | undefined][] => {
    let cookies = "";
    try {
        cookies = document.cookie;
    } catch {
        return [];
    }
    return cookies
        .split(";")
        .map((part) => part.trim().split("=") as [string, string | undefined])
        .filter(([name]) => name.startsWith(HOLD_PREFIX));
};

/** Every hold secret this document is shown, as its cookie's name and its value's text: ONLY WHAT HAS A HOLD SECRET'S FORM, in its name and in its value. What a hold is opened with. */
const holdSecrets = (): [name: string, value: string][] =>
    holdCookies()
        .filter(([name, value]) => HOLD.test(name) && HOLD_VALUE.test(value ?? ""))
        .map(([name, value]) => [name, value!]);

/**
 * A SECRET FOR A NEW HOLD, written to the host's cookies and read back. Fails, and nothing is to be held under it,
 * where the browser did not keep it: a hold nobody can open again is no hold.
 */
export const newHoldSecret = (): HoldSecret => {
    const id = toB64Url(crypto.getRandomValues(new Uint8Array(8)));
    const value = crypto.getRandomValues(new Uint8Array(32));
    tryWrite(`__Host-VH-${id}=${toB64Url(value)}; ${ATTRIBUTES}; Max-Age=${HOLD_S}`);
    const kept = holdSecret(id);
    if (!kept || !kept.every((byte, i) => byte === value[i])) {
        value.fill(0);
        throw new Error("This browser did not keep what the vault has to remember.");
    }
    kept.fill(0);
    return { id, value };
};

/** The secret of the hold whose cookie `id` names, as this document reads it now. Nothing where it is gone, was never there, or is not one. */
export const holdSecret = (id: unknown): Uint8Array | undefined => {
    if (typeof id !== "string") return undefined;
    const found = holdSecrets().find(([name]) => name === `__Host-VH-${id}`);
    return found && fromB64Url(found[1]);
};

/**
 * Every grant made for the account before now stops standing, AND EVERYTHING A PASSKEY UNLOCKED BEFORE NOW STOPS
 * BEING HELD, in every place and whoever's it was: every hold secret is removed FIRST, then the account's epoch is
 * raised. (A hold names no account, so a raise for one account ends them all: whoever was in the middle of
 * something uses the passkey once more.)
 *
 * WHAT IS REMOVED IS EVERY COOKIE WHOSE NAME BEGINS AS A HOLD SECRET'S DOES (`holdCookies`), WHATEVER IS WRITTEN IN
 * IT: one whose value somebody wrote over opens nothing, and is taken out all the same, so that "no hold secret is
 * left" is true of the browser's cookies and not only of what this file would open a hold with.
 *
 * THE ANSWER IS WHETHER BOTH ARE SO, read back from the browser as `presentEpoch` reads its own write back: true
 * only where the epoch is raised AND no cookie of such a name is left. A browser that did not keep the
 * epoch's cookie leaves every copy made before now standing; one that did not take the hold secrets out leaves what
 * a passkey unlocked to be opened. Either has not done what a sign-out says. A browser that refuses a write with an
 * error has done neither, and the answer is false as well: nothing is thrown. False too for a name that is no
 * account's.
 */
export const raiseEpoch = (account: string): boolean => {
    if (!NAME.test(account)) return false;
    for (const [name] of holdCookies()) tryWrite(`${name}=; ${ATTRIBUTES}; Max-Age=0`);
    const next = (epochs()[account] ?? 1) + 1;
    tryWrite(epochCookie(account, next));
    return (epochs()[account] ?? 0) >= next && holdCookies().length === 0;
};
