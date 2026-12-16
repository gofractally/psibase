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
 * The frame's taking up of a sign-in for `origin`'s app (`seed`: frame.ts `Legacy.seed`), TOLD WHETHER THE KEY
 * STORE'S RECORD IS BEHIND (`behind`, from the device's record and the sealed one as they are read now; `signedOut`:
 * whether the device's record marks an account as signed out, for which nothing is ever taken up). A failure
 * of the reading or of the taking up is nobody signed in: it resolves all the same.
 */
export const takeUpFor = async (
    seed: ((origin: string, again?: boolean, behind?: boolean) => Promise<void>) | undefined,
    origin: string,
    again: boolean,
    app: string | undefined,
    device: (app: string) => string | undefined,
    read: (app: string) => Promise<SessionRead>,
    signedOut: (account: string) => boolean,
): Promise<void> => {
    if (!seed) return;
    try {
        const named = app ? device(app) || undefined : undefined;
        await seed(origin, again, !!app && behind(named, await read(app), !!named && signedOut(named)));
    } catch {
        // Nobody signed in.
    }
};
