// WHAT THE SIGNED-IN PAGE ANSWERS (./probe.ts frames nothing and decides nothing itself): is this browser signed in,
// for the page that asks? A yes sends that page's tab through the sign-in page by itself, so a wrong yes is a tab
// that leaves the page a person opened.

/** What the page sees from where it is framed. */
export type Seen = {
    /** This browser is signed in and this frame's storage is not the sign-in pages' (../signed-mark.ts `signedButApart`). */
    apart: boolean;
    /** A session of the supervisor's own is kept here (../guest-session.ts). */
    guest: boolean;
    /** The text kept in this storage under the sign-in pages' record's name, or null: THEIR record, or one this frame's own kind wrote. */
    record: string | null;
    /** The asker is noted as left, in the note of this host that stands (../left-list.ts `askerLeft`). */
    left: boolean;
};

type Device = { current?: unknown; accounts?: { name?: string; held?: boolean }[]; apps?: Record<string, string> };

/**
 * Whether `asker` is told that this browser is signed in. The rule is by the asker's NAME and knows no list: who may
 * ask at all is ./probe-askers.ts `ASKERS` (the dock).
 *
 * SOMEONE WHO LOGGED OUT OF THE ASKER IS NOT BROUGHT BACK IN TO IT, and that is read FIRST, from whatever record is
 * kept here. Under the dock in a browser that keeps a framed page's storage apart (Safari, gofractally/psibase#2376)
 * that record is not the sign-in pages': it is the one the supervisor's frame under the dock keeps (arrived-list.ts,
 * host/sign-out.ts), and "the dock was left" is the one thing it is sure to say, because that frame did the leaving.
 * Asked after the kept-apart rule instead, a tab opened at the dock after "Sign out" was sent to the sign-in page and
 * rested there (gofractally/psibase#3190).
 *
 * AND THE SAME FROM THE NOTE THAT STANDS (`left`; gofractally/psibase#3405), read next and before the kept-apart rule
 * for the same reason. The record kept under the dock is gone when that frame's storage is (the installed app, ended
 * and started again), and the sign-in pages' mark is not: with nothing under the record's name the kept-apart rule
 * said yes, and the person who had signed out was sent to the sign-in page at the next start. The note is a cookie of
 * this host, said by the dock's sign-out and dropped where the dock is entered as an account again.
 *
 * Then: kept apart, nothing else kept here can be believed or seen. The sign-in pages' mark says this browser knows
 * an account; the sign-in page, which the asker then goes through quietly, reads the records themselves.
 * Otherwise the record here is the sign-in pages': a session, and a current account whose keys are held.
 */
export const answerFor = (asker: string, seen: Seen): boolean => {
    let device: Device = {};
    try {
        const kept = JSON.parse(seen.record ?? "{}") as Device | null;
        if (kept && typeof kept === "object") device = kept;
    } catch {
        // Unreadable: as if nothing were kept.
    }
    if (device.apps?.[asker] === "") return false;
    if (seen.left) return false;
    if (seen.apart) return true;
    if (!seen.guest) return false;
    return typeof device.current === "string" && !!device.accounts?.some((a) => a.name === device.current && a.held !== false);
};
