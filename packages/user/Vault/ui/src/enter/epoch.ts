import { accountNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
// (From a file that imports nothing: this one is in the frame's own small script, frame.ts.)
import { fromB64Url, toB64Url } from "../passkey/labels";
// WHAT THE VAULT KEEPS IN ITS HOST'S COOKIES: an account's epoch, and the secret of each hold of what a passkey
// unlocked. This is the one file of the vault that names the browser's cookies (rules.test.ts holds that).
//
// An account's EPOCH in this browser: a number, raised when the account is
// signed out of the browser everywhere or when keys of its vault are
// destroyed. A grant carries the epoch it was made at; a frame drops a
// grant whose epoch is not the account's present one
// (gofractally/psibase#2334, section 4).
//
// WHERE THE ACCOUNT HAS NO EPOCH (none was written in this browser yet, or its cookie is there no longer), THE WRITER
// THAT COMES NEXT BEGINS IT AT THIS DEVICE'S CLOCK (`fromTheClock`; gofractally/psibase#3454): its seconds since
// `FIRST_DAY_S`. An epoch made anew is above every epoch the account had here before, for as long as the clock was
// not set back under them and raises did not outrun its seconds. Nothing is converted: an epoch that is there goes on
// from the number it has.
//
// WHAT WAS KEPT AT AN EPOCH STANDS ONLY WHILE THE EPOCH IS THAT VERY NUMBER (../keystore.ts `keptStands`; kept.ts
// `usable`): so where an epoch made anew is under an epoch the account had here before, or the same cookie reads a
// lower number than it did, what was kept at the higher one does not stand either.
//
// EVEN OR ODD SAYS WHICH WRITER LEFT IT. An epoch made where there was none is EVEN (`presentEpoch`), and a raise
// leaves an ODD one (`raiseEpoch`: one more than an even epoch, two more than an odd one). What began where the
// account had none tells by that whether a raise came since (`madeWhereNone`; passkey/ops.ts `signedOutSince`).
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
/** The day the clock's seconds are counted from where an epoch is begun (`fromTheClock`): the first of 2026, UTC, in seconds. WRITTEN HERE AND NOWHERE ELSE. */
const FIRST_DAY_S = Date.UTC(2026, 0, 1) / 1000;
/** The most an epoch is: what 32 bits hold. A grant and a key carried to the sign-in frame take no more (grant.ts, transport.ts). */
const MOST = 0xffffffff;

/**
 * The present epoch of every account this browser has one for: a cookie of an account's name whose value is ONE TO
 * TEN DIGITS AND NO MORE THAN `MOST`. Every number `fromTheClock` gives is such a one, so what a writer begins an
 * epoch at is read back whatever the clock says. Anything else is none.
 */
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
        if (!name?.startsWith("__Host-VE-") || !/^\d{1,10}$/.test(value ?? "")) continue;
        const account = name.slice("__Host-VE-".length);
        const epoch = Number(value);
        if (NAME.test(account) && epoch <= MOST) found[account] = epoch;
    }
    return found;
};

/**
 * THE EPOCH AN ACCOUNT THAT HAS NONE IS BEGUN AT: the last EVEN second of this device's clock, counted from
 * `FIRST_DAY_S`. At least 2 (a clock set at that day or before it) and at most one less than `MOST`: even at both
 * ends, and a number `epochs` takes.
 */
const fromTheClock = (): number => Math.min(Math.max(2 * Math.floor((Date.now() / 1000 - FIRST_DAY_S) / 2), 2), MOST - 1);

/**
 * WHETHER `epoch` IS ONE THAT WAS MADE WHERE THE ACCOUNT HAD NONE AND THAT NO RAISE MOVED SINCE: it is even. (A raise
 * leaves an odd one, whatever it found: `raiseEpoch`.) Not so of none.
 */
export const madeWhereNone = (epoch: number | undefined): boolean => epoch !== undefined && epoch % 2 === 0;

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

/**
 * The account's present epoch: what a new grant is made at. BEGUN AT THE CLOCK WHERE THE ACCOUNT HAS NONE
 * (`fromTheClock`: an even number); one that is there is written again as it is, with its whole life.
 */
export const presentEpoch = (account: string): number => {
    if (!NAME.test(account)) throw new Error("not an account name");
    const now = epochs()[account] ?? fromTheClock();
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
 *
 * THE EPOCH IS RAISED, FOR THAT ANSWER, WHERE THE NUMBER READ BACK IS THE ONE WRITTEN HERE OR ABOVE IT, AND ODD. An
 * odd number above it is another raise's. AN EVEN NUMBER IS NO RAISE'S, HOWEVER HIGH: it is what `presentEpoch` writes
 * where it read none, and it says of what began where the account had none that no raise came since
 * (`madeWhereNone`; passkey/ops.ts `signedOutSince`). Another document leaves one over this raise's where its asking
 * read none before the raise wrote, and writes after it at a later second of the clock. The answer is false then.
 *
 * THE EPOCH IT LEAVES IS ODD AND ABOVE THE ONE IT FOUND: one more than an even epoch, two more than an odd one. WHERE
 * THE ACCOUNT HAS NONE, one more than the clock's number (`fromTheClock`): so a raise made after the epoch's cookie
 * went leaves an epoch above the ones the account had here before, as `presentEpoch` does there. A RAISE OF THE MOST
 * AN EPOCH IS (`MOST`) ANSWERS FALSE AND LEAVES A NUMBER THAT IS READ AS NONE, two more than the most, which `epochs`
 * does not take: an epoch is at the most only where somebody at the machine wrote it there or near it (a raise adds
 * two at most, and `fromTheClock` gives the even number under the most only at a clock some 136 years past
 * `FIRST_DAY_S`).
 */
export const raiseEpoch = (account: string): boolean => {
    if (!NAME.test(account)) return false;
    for (const [name] of holdCookies()) tryWrite(`${name}=; ${ATTRIBUTES}; Max-Age=0`);
    const found = epochs()[account] ?? fromTheClock();
    const next = found + (madeWhereNone(found) ? 1 : 2);
    tryWrite(epochCookie(account, next));
    const left = epochs()[account] ?? 0;
    return left >= next && !madeWhereNone(left) && holdCookies().length === 0;
};
