// "THIS DEVICE CANNOT SIGN FOR THE ACCOUNT": THE DOCK LEADS THE PERSON TO THEIR PASSKEY, AND BACK TO THE SAME PLACE
// (gofractally/psibase#2905; Supervisor DOCK-APPS.md).
//
// WHO SAYS IT. The supervisor's host, on the channel of the app's page whose call it was, AFTER it answered that call
// `key-needed` in its own sentence (Supervisor ui host/host.ts):
//
//     { kind: "dock-key-needed", session, why: "locked" | "no-key", enter? }
//
// `why`: the account's vault is locked on this device, or keeps no key the network takes for the account. `enter`: a
// request of the vault's frame, in a browser that keeps the vault apart under these pages. No account is named: it can
// only be the dock's own. The carrier takes it from the supervisor's frame alone and tells no page (carry.ts).
//
// WHAT THE DOCK DOES (`keyLead`), only while somebody is signed in, this device's supervisor is entered as that
// account (desk.ts `parted`: "agree"), and THE APP WHOSE PAGE IT WAS IS IN FRONT:
//
//   - BY ITSELF, ONCE FOR AN ACCOUNT IN A TAB: the tab goes to the network's sign-in page, in the round that page has
//     for this (`roundAddress`), and comes back to the dock's own address. That it did is kept in the tab (`KEY_MARK`:
//     THE ACCOUNTS it was taken for, a list: a person who goes to another account and back is not taken for the
//     first a second time).
//   - AFTER THAT (the account is in the list): nobody is taken anywhere. The dock's note is over the app, with the
//     reason and ONE press, "Use your passkey", which makes the same round.
//   - AN APP THAT IS NOT IN FRONT takes nobody anywhere and puts nothing over anything.
//
// WHAT LETS AN ACCOUNT'S MARK GO: the supervisor's host saying that this device SIGNED a transaction the person made
// (`why` "", the same kind) WHILE THAT ACCOUNT IS THE ONE SIGNED IN, and nothing else. It lets go that account's mark
// and no other's. Not the round itself, not a page load, not another app coming to the front, not another account
// signing, not a clock, and nothing a page says: a second lead by itself costs the person's passkey and a signed
// transaction in between, and a round that was refused or left never buys another.
// (THE LIST'S LIMIT: `KEY_MARKS` accounts. A tab taken for one more lets the oldest go, and that one could then be
// taken by itself once more: after sixteen other accounts were each taken in the same tab.)
//
// NOTHING IS SENT AGAIN: the page was answered before anybody was moved, the round loads every frame anew, and what
// was being done is done again by the person.
//
// Nothing here touches the page: the tab's storage is handed in, so that it is tested without a browser.
import { DOCK } from "./carry";
import type { Parted } from "./desk";
import { toHex } from "./hex";
import type { Keeper } from "./kept-fragment";

/** Why this device could not sign: the supervisor's two words. */
export type KeyWhy = "locked" | "no-key";

/** Where the tab keeps the accounts it was taken to the passkey for, by itself: a list of their names as text, the oldest first. Filed by network (by-network.ts): the keeper handed in is the dock's door for this tab. */
export const KEY_MARK = "psibase-home-key-round";
/** How many accounts that list holds at most: for one more, the oldest is let go. */
export const KEY_MARKS = 16;
/** An account as the list holds one: its name as the dock has it (a spelling, or the text of its number), not empty and no longer than this. */
const NAME_MAX = 64;
const isName = (name: unknown): name is string => typeof name === "string" && name.length >= 1 && name.length <= NAME_MAX;

/** A request of the vault's frame as the sign-in page takes one. What is not one is not passed on. */
const ENTER = /^[A-Za-z0-9._~-]{1,512}$/;

/**
 * THE ADDRESS OF THE ROUND, at the supervisor's `origin`: the network's sign-in page, back to `place` of the dock.
 * `app`: the dock, always; no app's page is named. `refresh`: the round that mends what the supervisor's frame noted
 * (the vault unlocked, or the account logged in to again with its passkey). `asked`: this is never the dock's quiet
 * look at who is signed in, and is not answered as that is (Supervisor sign-in/quiet.ts). `enter`: the vault's
 * request, as the supervisor's frame passed it on, in the form of one or not at all.
 * `why`: THE CAUSE, in one of the supervisor's two words or not at all (gofractally/psibase#3359). The sign-in page
 * otherwise knew the cause only from a note of the supervisor's frame that it takes for a minute: a press in the
 * dock's note later than that, or after the note was taken, reached a page that knew of no cause. With the cause in
 * the address that page asks for the passkey, or unlocks the vault, however long ago the call failed (Supervisor
 * sign-in/key-again.ts). No account is named: the page takes it from its own record, and from the frame's note only
 * where the record names nobody.
 * `place` is the DOCK'S OWN: the caller gives this tab's address without its fragment (kept-fragment.ts
 * `placeForRound`). Nothing a page or the frame's word said is in the address but the vault's request and the cause.
 */
export const roundAddress = (origin: string, place: string, enter?: unknown, why?: unknown): string => {
    const query = new URLSearchParams({ app: DOCK, path: place, refresh: "1", asked: "1" });
    if (typeof enter === "string" && ENTER.test(enter)) query.set("enter", enter);
    if (why === "locked" || why === "no-key") query.set("why", why);
    return `${origin}/sign-in.html?${query}`;
};

/**
 * THE ADDRESS OF AN ENROLLMENT'S ROUND (enroll.ts), at the supervisor's `origin`: the network's sign-in page, which
 * takes `word` and `name` for the round the supervisor's frame was told of, has the vault's page make a passkey and a
 * vault for the new name, and sends the tab back to `place` of the dock. `app`: the dock, always. `place`: WITHOUT A
 * FRAGMENT, as every place the dock gives a page it sends the tab to (kept-fragment.ts `placeForRound`).
 */
export const enrollAddress = (origin: string, place: string, word: string, name: string): string =>
    `${origin}/sign-in.html?${new URLSearchParams({ app: DOCK, path: place, enroll: word, account: name })}`;

/**
 * THE ADDRESS OF A NEW ACCOUNT'S FIRST TRANSACTION (enroll.ts `activate`), at the supervisor's `origin`: the network's
 * sign-in page, which takes `word` and `name` for the round the supervisor's frame was told of, and reads from this
 * address WHAT THE APP ASKED TO HAVE SENT: `service`, the app's own; `method`, its action; `data`, that action's
 * packed arguments, as small hex letters, two for a byte (Supervisor ui sign-in/activate-round.ts `activateNamed`).
 * THE ADDRESS ALONE HAS NOTHING SIGNED: that page has a transaction signed only for a note of the supervisor's frame
 * that names the same round and the digest of those three. `app`: the dock, always. `place`: WITHOUT A FRAGMENT, as in
 * `enrollAddress`.
 */
export const activateAddress = (origin: string, place: string, word: string, name: string, service: string, method: string, data: Uint8Array): string =>
    `${origin}/sign-in.html?${new URLSearchParams({ app: DOCK, path: place, activate: word, account: name, service, method, data: toHex(data) })}`;

/** What the dock does with the frame's word that this device could not sign. */
export type KeyLead = "by-itself" | "note" | "nothing";

/**
 * THE RULE. `who`: the account the dock shows (null or undefined: nobody, or not known yet). `how`: the dock's two
 * keepers (desk.ts `parted`). `front`: the app in front, if any. `app`: the app whose page's call it was (the
 * carrier's word for the channel). `marks`: the accounts the tab was taken for by itself (`marksOf`).
 */
export const keyLead = (now: { who: string | null | undefined; how: Parted; front: string | undefined; app: string; marks: readonly string[] }): KeyLead =>
    !now.who || now.how !== "agree" || now.front !== now.app ? "nothing" : now.marks.includes(now.who) ? "note" : "by-itself";

/**
 * The accounts the tab was taken to the passkey for, by itself, the oldest first. Empty: none; or the tab keeps
 * nothing; or WHAT THE KEY HOLDS IS NOT SUCH A LIST (not a list, longer than `KEY_MARKS`, or with something in it
 * that is no account's name). That is read as none, and nobody is taken by itself for it: `keepMark` must first
 * write a list in its place and read it back.
 */
export const marksOf = (keeper: Keeper | undefined): string[] => {
    try {
        const kept: unknown = JSON.parse(keeper?.getItem(KEY_MARK) ?? "[]");
        return Array.isArray(kept) && kept.length <= KEY_MARKS && kept.every(isName) ? kept : [];
    } catch {
        return [];
    }
};

/**
 * Keeps in the tab that it is taken for `who` now: `who` is the list's newest, and of more than `KEY_MARKS` the
 * oldest are let go. False: THE TAB DID NOT KEEP IT (read back: a storage may take nothing and say nothing), and then
 * nobody is taken anywhere by itself: without the mark "once" could not be held.
 */
export const keepMark = (keeper: Keeper | undefined, who: string): boolean => {
    if (!keeper || !isName(who)) return false;
    try {
        keeper.setItem(KEY_MARK, JSON.stringify([...marksOf(keeper).filter((name) => name !== who), who].slice(-KEY_MARKS)));
        return marksOf(keeper).includes(who);
    } catch {
        return false;
    }
};

/**
 * THE FRAME SAID A TRANSACTION WAS SIGNED on this device (`why` ""). A mark is let go only where that is the dock's
 * account's doing: somebody is signed in and this device's supervisor is entered as them (`how` "agree"); and it is
 * THAT ACCOUNT'S mark alone, the others' stay. True: it was let go (or there was none), and the dock's note for the
 * account, if one is up, comes down. (Said for every signed transaction: nothing is written where the account has
 * no mark.)
 */
export const signedLetsGo = (keeper: Keeper | undefined, who: string | null | undefined, how: Parted): boolean => {
    if (!who || how !== "agree") return false;
    try {
        const marks = marksOf(keeper);
        if (marks.includes(who)) {
            const left = marks.filter((name) => name !== who);
            if (left.length) keeper?.setItem(KEY_MARK, JSON.stringify(left));
            else keeper?.removeItem(KEY_MARK);
        }
    } catch {
        // No such storage: nothing was kept.
    }
    return true;
};

/** The dock's note over the app: the reason, and the one press. */
export const keyNote = (who: string, why: KeyWhy): { said: string; press: string } => ({
    said: why === "locked" ? "Your vault is locked on this device." : `This device has no key for ${who}.`,
    press: "Use your passkey",
});

/**
 * THE DOCK'S PART, with what it needs handed in. `heard`: the carrier's word (carry.ts `keyNeeded`). `press`: the
 * person pressed the note's one press. What is shown is `note()`: the app the note is over and why; undefined: none.
 */
export const keyRound = (deps: {
    /** The supervisor's origin: the sign-in page is its. */
    origin: string;
    /** Who is signed in. null: nobody; undefined: the network has not said yet. */
    who(): string | null | undefined;
    /** The dock's two keepers now (desk.ts `parted`). */
    how(): Parted;
    /** The app in front, if any. */
    front(): string | undefined;
    /** This tab's own storage; undefined: it has none. */
    keeper(): Keeper | undefined;
    /** The dock's own place for a round: this tab's address without its fragment, the fragment kept in the tab (main.ts `placeForRound`). */
    place(): string;
    /** The tab is taken to `address`. */
    go(address: string): void;
    /** The note went up over `app`, or came down from it: that app's place is the dock's, or its own again, from now. */
    changed(app: string): void;
}): {
    heard(said: { why: KeyWhy | ""; app: string; enter?: string }): void;
    press(): void;
    /** The note that is up: over which app, and why. */
    note(): { app: string; why: KeyWhy } | undefined;
    /** The dock starts again (another account, or nobody): no note is up. The marks stay: each names its account. */
    forget(): void;
    /** The page is shown again as it was while it was leaving (Back, in a browser that kept the page). */
    shown(): void;
} => {
    let up: { app: string; why: KeyWhy; enter?: string } | undefined;
    let going = false;
    const go = (enter: string | undefined, why: KeyWhy) => {
        going = true;
        deps.go(roundAddress(deps.origin, deps.place(), enter, why));
    };
    return {
        heard(said) {
            const [who, how, keeper] = [deps.who(), deps.how(), deps.keeper()];
            if (said.why === "") {
                if (signedLetsGo(keeper, who, how) && up) {
                    const was = up.app;
                    up = undefined;
                    deps.changed(was);
                }
                return;
            }
            // (The tab is leaving: the frame may say it for each call that failed, and the tab is sent once.)
            if (going) return;
            const lead = keyLead({ who, how, front: deps.front(), app: said.app, marks: marksOf(keeper) });
            if (lead === "nothing") return;
            // (Where the tab kept nothing, nobody is taken by itself: the note, with its press.)
            if (lead === "by-itself" && keepMark(keeper, who!)) return go(said.enter, said.why);
            // (One note: over the app in front. An app it was over before has its place back.)
            const was = up?.app;
            up = { app: said.app, why: said.why, ...(said.enter === undefined ? {} : { enter: said.enter }) };
            if (was !== undefined && was !== said.app) deps.changed(was);
            deps.changed(said.app);
        },
        press() {
            // (The press is the person's: the round is made whatever the tab keeps.)
            if (!up || going || !deps.who() || deps.front() !== up.app) return;
            go(up.enter, up.why);
        },
        note: () => (up ? { app: up.app, why: up.why } : undefined),
        forget() {
            up = undefined;
        },
        shown() {
            going = false;
        },
    };
};
