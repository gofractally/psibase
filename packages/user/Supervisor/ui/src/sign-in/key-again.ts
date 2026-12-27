// A KEY THIS DEVICE DOES NOT HAVE, AND THE PASSKEY THAT PUTS IT RIGHT: when this page asks for it BY ITSELF, and
// what it does for A ROUND THE DOCK MADE (gofractally/psibase#3359).
//
// A call in an app needed the account's signature and this device could not give it: the account's vault is locked,
// or keeps no key the network takes. The tab comes here with `refresh=1`, sent by the app's page on the word of the
// supervisor's frame under it, or by the dock (Home ui key-round.ts). The account's passkey puts it right.
//
// THE FAULT. The tab kept a mark for the account that said only "a round was begun": a time that nothing read, and
// nothing ended it. Every arrival the mark stopped, and every arrival that found no note of the frame's from the last
// minute, fell through to a sentence about a browser that keeps each site's storage apart, said without asking
// whether this one does. Three shapes of it:
//   1. after a round that went WELL the mark stayed: the next key lost in that tab was not asked for;
//   2. after a round the person LEFT the mark stayed: their own press in the dock's note was not asked for either;
//   3. a press MORE THAN A MINUTE after the call that failed found no note of the frame's, and so no cause.
//
// THE RULES, each held by a test.
//
// R1. THE SENTENCE ABOUT STORAGE KEPT APART IS SAID ONLY WHERE STORAGE IS KEPT APART (`refreshed`). Where it is
//     shared, the visit goes on by the ordinary road, which makes the app's login anew.
//
// R2. A ROUND THE DOCK MADE (`isDockRound`) ENDS AT THE PASSKEY FOR THE ACCOUNT, or at the vault's unlock page,
//     whatever the tab keeps and however long ago the call failed. It says its cause in its address (`why`), so no
//     note has to be young for it; and it NEVER READS OR WRITES THE MARK. The dock holds its own round to once for
//     an account in a tab, and after that makes it only on the person's press in its note.
//     THE ACCOUNT IS THE ONE THIS PAGE'S OWN RECORD HAS THE DOCK ENTERED AS. The frame's note names it only where
//     the record names nobody (`keyRoad`).
//
// R3. AN ARRIVAL NOBODY PRESSED FOR IS TURNED TO THE PASSKEY AT MOST ONCE FOR ONE KEY (`asksByItself`), and "the
//     same again" is decided by something exact, never by a clock. THE MARK HOLDS THE KEY THE NETWORK TAKES for the
//     account at the moment this page turned the tab to the passkey by itself: the two sequence numbers of the
//     account's key record. The same numbers now: the same key is still missing, and the page does not ask a
//     second time by itself. Other numbers: the key was replaced since, which is another event. The network cannot
//     say: not asked by itself.
//
// THE MARK. SET only where the page asks by itself. READ only by arrivals that are not the dock's round. CLEARED at
// the one good end and nowhere else (`passkeyOpened`): the passkey derived the account's key on the chain, and the
// vault took it. A ROUND THAT WAS LEFT CLEARS NOTHING, on purpose: it used the one ask for that key, and what frees
// the person is their own press, not a clean-up.
//
// WHERE THE PAGE DOES NOT ASK BY ITSELF it says so on a screen of its own (`noKeyWords`), with ONE press. That press
// is the person's, on the network's own page: it asks, whatever the mark holds. (For an account that signs in here
// with its secret key it asks for the key, and says so: gofractally/psibase#3310.)
//
// WHO THIS PAGE'S GUARD IS FOR, beside the dock's: an app's page in a tab of its own (nothing above it counts, and a
// page that asks for a signature as it loads would send the tab round for ever), and this page's own two retries of
// a login that failed for want of the key (`retry`).
//
// Nothing here touches the page: the tab's storage, the frame's notes and the network are handed in, so that the
// rules are tested without a browser.
import { DOCK_APP } from "../host/origin";
import type { WayBack } from "../opened-by";

/** The tab's own storage. */
type Tab = Pick<Storage, "getItem" | "setItem" | "removeItem">;

/** The key the network takes for an account: the two sequence numbers of its key record, as text. */
export interface KeyNow {
    owner: string;
    active: string;
}

/** Why this device could not sign, as the dock's round says it (Home ui key-round.ts `KeyWhy`). */
export type KeyWhy = "locked" | "no-key";

/** Where the tab keeps the mark of `account`. */
export const markKey = (account: string): string => `psibase.sign-in.key-again.${account}`;

const same = (a: KeyNow, b: KeyNow): boolean => a.owner === b.owner && a.active === b.active;

/** The mark of `account` as the tab keeps it: the key the network took. Nothing: there is none, or what is kept is no such mark. */
export const markOf = (tab: Tab, account: string): KeyNow | undefined => {
    try {
        const kept = JSON.parse(tab.getItem(markKey(account)) ?? "null") as { owner?: unknown; active?: unknown } | null;
        return kept && typeof kept.owner === "string" && typeof kept.active === "string" ? { owner: kept.owner, active: kept.active } : undefined;
    } catch {
        return undefined;
    }
};

/**
 * R3, THE GUARD: whether this page turns the tab to the passkey of `account` BY ITSELF. `now`: the key the network
 * takes for the account now; undefined: the network could not say, or has no such record.
 *
 * True: asked, and the mark holds `now` from here on (written and READ BACK: a tab that did not keep it is not
 * turned by itself, since "once" could not then be held). False: the network could not say, or the mark holds the
 * same key (the page asked for it by itself already).
 */
export const asksByItself = (tab: Tab, account: string, now: KeyNow | undefined): boolean => {
    if (!now) return false;
    const kept = markOf(tab, account);
    if (kept && same(kept, now)) return false;
    try {
        tab.setItem(markKey(account), JSON.stringify({ owner: now.owner, active: now.active }));
    } catch {
        return false;
    }
    const written = markOf(tab, account);
    return !!written && same(written, now);
};

/** THE ONE GOOD END: the passkey of `account` derived its key on the chain and the vault took it. The mark goes. */
export const passkeyOpened = (tab: Tab, account: string): void => {
    try {
        tab.removeItem(markKey(account));
    } catch {
        // No such storage: nothing was kept.
    }
};

/**
 * A ROUND THE DOCK MADE: `asked=1`, FOR THE DOCK. Only such a round steps round the guard. For any other app an
 * `asked=1` address is an arrival nobody pressed for, like any other, and the guard holds: an app's page writes
 * addresses, and could otherwise have the passkey asked for each time the visitor came back to it.
 */
export const isDockRound = (query: URLSearchParams, app: string): boolean => query.get("asked") === "1" && app === DOCK_APP;

/** The cause the address says, in one of the dock's two words. Anything else is no cause. */
export const whyOf = (query: URLSearchParams): KeyWhy | undefined => {
    const why = query.get("why");
    return why === "locked" || why === "no-key" ? why : undefined;
};

/** What a `refresh=1` arrival is about, as far as the address, the frame's notes and this page's record say. */
export interface Arrival {
    /** The round is the dock's (`isDockRound`). */
    dock: boolean;
    /** The cause the address says (`whyOf`). */
    why: KeyWhy | undefined;
    /** The frame's note of a locked vault, TAKEN OUT as it is read (vault-locked.ts). `anyAge`: its age is not asked. */
    locked(anyAge: boolean): string | undefined;
    /** The frame's note of a key that is missing, the same way. */
    missing(anyAge: boolean): string | undefined;
    /** Whether `name` is one an account can have. */
    isName(name: string): boolean;
    /** The account this page's own record has the app entered as (device.ts `accountFor`). */
    recorded: string | undefined;
}

/**
 * Where the arrival goes: the vault's unlock page; the account's passkey (`guarded`: by itself, so R3 decides); or nothing of a key.
 * (THERE IS ALWAYS A PLACE for the unlock page to send the visitor back to: the page reads its address so that the app
 * the visitor was on is a name in every case, arrived-from.ts. No arrival is one that cannot be unlocked for.)
 */
export type KeyRoad = { to: "unlock"; account: string } | { to: "passkey"; account: string; guarded: boolean } | { to: "ordinary" };

/**
 * THE ROAD. THE DOCK'S ROUND THAT SAYS ITS CAUSE (R2) is about that cause, FOR THE ACCOUNT THIS PAGE'S OWN RECORD HAS
 * THE DOCK ENTERED AS. The frame's note of that cause names the account ONLY WHERE THE RECORD NAMES NOBODY, however
 * old the note. The account is never the address's.
 *
 * WHY THE RECORD FIRST. The frame keeps ONE note of a cause, for whichever page's call failed last. An app's page at
 * its own address in another tab, entered as another account, may have written it after the dock's own was taken:
 * the dock's press was then asked for that other account's passkey. The dock's round is the dock's account's.
 *
 * THE NOTE OF THE CAUSE IS TAKEN OUT ALL THE SAME, at any age, whether or not it names the account: left in place,
 * this event's own note would, inside its minute, turn the next arrival that has nothing to do with it to the
 * passkey by itself, although the key was just put right. (A note that was another tab's goes with it: that tab
 * still ends at the guard, by the ordinary road, as it does with a note that is too old.)
 */
export const keyRoad = (arrival: Arrival): KeyRoad => {
    if (arrival.dock && arrival.why) {
        const noted = arrival.why === "locked" ? arrival.locked(true) : arrival.missing(true);
        const account = arrival.recorded || (noted && arrival.isName(noted) ? noted : undefined);
        if (!account) return { to: "ordinary" };
        if (arrival.why === "no-key") return { to: "passkey", account, guarded: false };
        return { to: "unlock", account };
    }
    // (NO CAUSE IN THE ADDRESS. The notes' one minute only CHOOSES A ROAD HERE AND DECIDES NO QUESTION: a note that is older is dropped, the arrival goes the ordinary road, and both roads end at the guard.)
    const locked = arrival.locked(false);
    if (locked && arrival.isName(locked)) return { to: "unlock", account: locked };
    const missing = arrival.missing(false);
    if (missing && arrival.isName(missing)) return { to: "passkey", account: missing, guarded: !arrival.dock };
    return { to: "ordinary" };
};

/**
 * What this page does with the arrival:
 * - `unlock`: the vault's unlock page, for the account.
 * - `enter-anew`, `placing`: the app's pages keep the vault's storage apart, so "no key" under them first of all
 *   means that they were not given the account's keys. That takes no passkey of this page's asking: without a
 *   request of the vault's frame there the tab goes to the app's entering page for one; with one, the round goes
 *   on as for anyone who is signed in and the vault's own page places the keys. The mark is not touched.
 * - `passkey`: the account is logged in to again with its passkey.
 * - `says`: not asked by itself (R3): the page's own screen, with its one press.
 * - `ordinary`: nothing of a key.
 */
export type KeyRound = { does: "unlock"; account: string } | { does: "enter-anew" } | { does: "placing" } | { does: "passkey"; account: string } | { does: "says"; account: string } | { does: "ordinary" };

export const keyRound = async (
    arrival: Arrival & {
        /** The app's pages keep the vault's storage apart from the vault's own. Asked only where a key is missing. */
        apart(): Promise<boolean>;
        /** The address carries a request of the vault's frame under the app's page. */
        withRequest: boolean;
        tab: Tab;
        /** The key the network takes for the account now. Asked only where the guard decides. */
        keyNow(account: string): Promise<KeyNow | undefined>;
    },
): Promise<KeyRound> => {
    const road = keyRoad(arrival);
    if (road.to === "unlock") return { does: "unlock", account: road.account };
    if (road.to === "ordinary") return { does: "ordinary" };
    if (await arrival.apart()) return arrival.withRequest ? { does: "placing" } : { does: "enter-anew" };
    if (road.guarded && !asksByItself(arrival.tab, road.account, await arrival.keyNow(road.account).catch(() => undefined))) return { does: "says", account: road.account };
    return { does: "passkey", account: road.account };
};

/**
 * THIS PAGE'S OWN RETRY of a login that failed (main.ts `keyAgain`):
 * - `caller`: the failure is the caller's to say. It was not for want of the key; or THE PASSKEY OPENED THE ACCOUNT
 *   IN THIS DOCUMENT ALREADY and the login still found no key: it did not help, and is not asked for again.
 * - `passkey`: the account's passkey is asked for. In the dock's round whatever the tab keeps (R2); in any other,
 *   by the guard (R3).
 * - `says`: not asked by itself: the page's own screen, with its one press.
 */
export type Retry = "caller" | "passkey" | "says";

export const retry = async (now: { wantOfKey: boolean; opened: boolean; dock: boolean; tab: Tab; account: string; keyNow(account: string): Promise<KeyNow | undefined> }): Promise<Retry> => {
    if (!now.wantOfKey || now.opened) return "caller";
    if (now.dock) return "passkey";
    return asksByItself(now.tab, now.account, await now.keyNow(now.account).catch(() => undefined)) ? "passkey" : "says";
};

/**
 * R1. WHAT A `refresh=1` ARRIVAL THAT IS ABOUT NO KEY COMES TO: an app sent the visitor here because the
 * supervisor's frame under it had no session, although this page has one. `accepted`: the node honours this page's
 * session. `shared`: the vault's frame in this page sees the vault's own storage.
 * - `first-screen`: this page's session is the one at fault.
 * - `kept-apart`: the browser keeps the app's pages from seeing the sign-in, and the page says so.
 * - `goes-on`: storage is shared, so nothing is kept from the app. NOTHING IS SAID: the ordinary road.
 */
export type Refreshed = "first-screen" | "kept-apart" | "goes-on";

export const refreshed = (accepted: boolean, shared: boolean): Refreshed => (!accepted ? "first-screen" : shared ? "goes-on" : "kept-apart");

/**
 * The page's screen where it does not ask by itself: the reason, in the words of the dock's note, and the one press.
 * THE PRESS NAMES WHAT IT ASKS FOR. `by`: how the account signs in on this browser (../opened-by.ts). An account that
 * signs in here with its secret key is never asked for a passkey by these pages (gofractally/psibase#3310), and the
 * press asks for the key (main.ts `askPasskey`), so it says the key. For every other account the passkey, word for
 * word as it was.
 * AN ACCOUNT WHOSE KEY WAS BROUGHT IN FROM A KEY FILE (`key-file`: device.ts `wayBackHere`; gofractally/psibase#3409)
 * has no passkey, and the press opens the form for its key file (main.ts `toKeyFile`): it says the key file.
 */
export const noKeyWords = (account: string, by: WayBack): { said: string; press: string } => ({
    said: `This device has no key for ${account}.`,
    press: by === "key-file" ? "Use your key file" : by === "key" ? "Use your secret key" : "Use your passkey",
});
