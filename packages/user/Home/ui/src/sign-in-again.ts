// "THIS DEVICE CANNOT ACT FOR THE ACCOUNT": THE DOCK TAKES THE TAB THROUGH THE PASSKEY ROUND, AND BACK TO THE SAME
// PLACE (gofractally/psibase#2905).
//
// WHO SAYS IT. The frame of the supervisor's host, to the page above it:
//
//     { type: "PSIBASE_SIGN_IN_REQUIRED", enter? }
//
// where its signing step finds the account's vault locked or no key the network takes, or the node refuses one of
// its requests for want of a session (Supervisor guest-session.ts `requestSignIn`). `enter`: a request of the vault's
// frame, in a browser that keeps the vault apart under these pages (gofractally/psibase#2334).
//
// WHO IS HEARD. The one frame of the supervisor's host that the dock itself made, by its own window at the
// supervisor's origin, both as the browser reports them: the one place the dock takes anything from that frame
// (carry.ts, the listener of `startCarrier`). The same words from an app's frame, from another origin, or from another
// window at the supervisor's origin ("Account & keys" is one) never get here.
//
// WHAT THE DOCK DOES. It takes the tab to the network's sign-in page, in the round that page has for this already
// (`refresh`: it reads the note the frame left, has the vault unlocked or the account signed in to again with its
// passkey, and comes back). The place to come back to is THIS TAB'S ADDRESS, the dock's own, without its fragment
// (kept-fragment.ts): the same app at the same path. Nothing a page or the message said is in the address but the
// vault's request, as it came. No app is named, no page is told anything, and nothing is answered to the frame: the
// page whose call failed has the frame's own answer, as before.
//
// WHEN (`heard`), all of:
//   - SOMEBODY IS KNOWN TO BE SIGNED IN. (A visitor's round is the dock's other one: main.ts `sendVisitor`.)
//   - AN APP IS IN FRONT, in a frame the dock holds. AT THE DOCK'S OWN PAGE NOBODY IS TAKEN ANYWHERE: what the dock
//     asks for itself there says in its own place that it could not, and the next failure with an app in front leads.
//   - NO ROUND IS UNDER WAY. The frame says it for each failure, and one failure may be said several times (each of
//     its files that the node refused): the tab is sent once. Shown again as it was while leaving (Back, in a browser
//     that kept the page), the dock is where the person was, and what fails next is heard again (`shown`).
//   - ONCE FOR A PLACE, UNLESS THE PERSON PRESSED. The dock keeps in the tab the place it took the tab from, and when.
//     Back at that place within ten minutes, the frame's word leads again only where the dock's own browser says that
//     the person pressed something a moment ago (hosts-core.ts `pressedNow`). A page may ask for something by itself
//     as it loads (its sealed settings; the supervisor's own files), and where the round did not mend what failed, or
//     the person left it by Back, that would send the tab round again with nobody pressing, for as long as they
//     stayed. THE DOCK NEVER SENDS A CALL AGAIN: the page's press does.
//     THE LIMITS: a press ANYWHERE in the dock or its frames a moment ago counts, the browser does not say which. A
//     browser that does not report a framed page's press to the page above leads once for a place, and not again
//     there until the ten minutes are over. Where the tab can keep nothing, only a press leads.
import { DOCK } from "./carry";
import { type Keeper, placeForRound, withoutFragment } from "./kept-fragment";

/** Where the tab keeps the place the dock took it from. */
export const LED_KEY = "psibase-home-led-to-sign-in";
/** For how long that place is one the dock led from: a round with a passkey takes a person less. */
export const LED_MS = 10 * 60 * 1000;
/** A request of the vault's frame as the sign-in page takes one. What is not one is not passed on. */
const ENTER = /^[A-Za-z0-9._~-]{1,512}$/;

/**
 * THE ADDRESS OF THE ROUND, at the supervisor's `origin`: back to `place` of the dock. `refresh`: the round that
 * mends what the frame noted. `asked`: it is not the dock's quiet look at who is signed in, and is never answered as
 * that is. `enter`: the vault's request, where the message carried one.
 */
export const roundAddress = (origin: string, place: string, enter: unknown): string => {
    const query = new URLSearchParams({ app: DOCK, path: place, refresh: "1", asked: "1" });
    if (typeof enter === "string" && ENTER.test(enter)) query.set("enter", enter);
    return `${origin}/sign-in.html?${query}`;
};

/** Whether the tab says the dock took it from `place` not long ago. What is no such record says nothing. */
const ledFrom = (keeper: Keeper | undefined, place: string, now: number): boolean => {
    try {
        const kept = JSON.parse(keeper?.getItem(LED_KEY) ?? "null") as { place?: unknown; at?: unknown } | null;
        return !!kept && typeof kept === "object" && kept.place === place && typeof kept.at === "number" && now >= kept.at && now - kept.at <= LED_MS;
    } catch {
        return false;
    }
};

/** Keeps in the tab that it is taken from `place` now. False: the tab kept nothing (read back: a storage may take nothing and say nothing). */
const keepLed = (keeper: Keeper | undefined, place: string, now: number): boolean => {
    if (!keeper) return false;
    try {
        keeper.setItem(LED_KEY, JSON.stringify({ place, at: now }));
        return keeper.getItem(LED_KEY) !== null;
    } catch {
        return false;
    }
};

export const signInAgain = (deps: {
    /** The supervisor's origin: the sign-in page is its. */
    origin: string;
    /** Who is signed in. null: nobody; undefined: the network has not said yet. */
    who(): string | null | undefined;
    /** Whether an app is in front, in a frame the dock holds. */
    inFront(): boolean;
    /** This tab's address: path, query and fragment. */
    here(): string;
    /** This tab's own storage; undefined: it has none. */
    keeper(): Keeper | undefined;
    now(): number;
    /** Whether the dock's own browser says the person pressed something a moment ago. */
    pressed(): boolean;
    /** The tab is taken to `address`. */
    go(address: string): void;
}): {
    /** The dock's own frame of the supervisor's host said that this device cannot act for the account; `enter` as it came. */
    heard(enter: unknown): void;
    /** The page is shown again as it was while it was leaving. */
    shown(): void;
} => {
    let going = false;
    return {
        heard(enter) {
            if (going || !deps.who() || !deps.inFront()) return;
            const [keeper, here, now] = [deps.keeper(), deps.here(), deps.now()];
            const place = withoutFragment(here).place;
            const pressed = deps.pressed() === true;
            if (!pressed && ledFrom(keeper, place, now)) return;
            if (!keepLed(keeper, place, now) && !pressed) return;
            going = true;
            deps.go(roundAddress(deps.origin, placeForRound(keeper, here, now), enter));
        },
        shown() {
            going = false;
        },
    };
};
