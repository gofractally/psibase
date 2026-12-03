// WHO A PAGE'S APP IS ENTERED AS, for the frame (./frame.ts), from the two
// records that say it:
//   - the key store's sealed record `logged_in_user`[app]
//     (./session-reader.ts): what signing and the token go by. When it can
//     be read, IT IS THE ANSWER.
//   - the device's public record the sign-in pages keep (`accountFor`,
//     sign-in/device.ts): the answer only where the sealed record cannot
//     be read (a store of another form; on WebKit a cookie that is not seen).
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
