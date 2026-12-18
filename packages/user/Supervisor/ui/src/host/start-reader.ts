// A PAGE'S START IN ONE READ, for when the sealed records are on the node
// (the team's PR #2134; PLAN-HOSTDB-HOST-SIDE B.2) and each read of them is
// a request: who an app is entered as, its connected accounts and that
// user's query token, by the rules of the two readers it is made of
// (./session-reader.ts, ./token-reader.ts), which are not repeated here.
//
// NOT USED ON THIS LINE (nothing a page loads imports this file): there the
// records are in localStorage, reading them costs no request, and the frame
// reads the session and the token where it needs each. Exercised by tests
// against a fake node (hostdb-readers.test.ts).
import { type Session, sessionOf } from "./session-reader";
import { ACCOUNT_FORM, CONNECTED_ACCOUNTS_BUCKET, type Identity, LOGGED_IN_USER_BUCKET, type ReaderEnv, type RowsOpened, plainName, queryTokensBucket, readRows, sourceOf, tokenOf } from "./token-reader";

/**
 * `identity`: the user and their query token, where the user's token record
 * is held and is theirs; undefined: nobody is entered, or the store holds
 * no token for that user (as `hostIdentity` answers a user without one).
 * `waves`: how many reads of the source it took.
 */
export type StartRead = { ok: true; session: Session; identity: Identity | undefined; waves: 1 | 2 } | { ok: false; why: string };

/**
 * Who `app` is entered as, its connected accounts, and that user's query
 * token, in one read of the source where the guess is right.
 *
 * The token record's name holds the user, who is not known before the first
 * record is opened. `guess` is who the caller expects (who the device's
 * public record says the app is entered as): it only chooses which token
 * row is ASKED for with the other two. It is never an answer: the user is
 * who the sealed record names, and a token is returned only if its record
 * opens under that user's name of it and its subject is that user. A guess
 * that is absent, not an account's name or wrong costs a second read (the
 * token row of the user found), nothing else.
 *
 * Never a user without the session's rule having been met, and never part
 * of an answer: if the token's row was not answered, does not open or is
 * not that user's token, there is NO ANSWER at all (the caller asks the
 * legacy path), not "a user, token unknown".
 */
export const readStart = async (app: string, guess: string | undefined, chain: string, env: ReaderEnv): Promise<StartRead> => {
    const none = (why: string): StartRead => ({ ok: false, why });
    try {
        if (!app || (!chain && sourceOf(env).kind === "local")) return none("nothing to read for");
        const guessed = guess !== undefined && ACCOUNT_FORM.test(guess) ? guess : undefined;
        const first = await readRows(env, (source) => [
            plainName(source, chain, LOGGED_IN_USER_BUCKET, app),
            plainName(source, chain, CONNECTED_ACCOUNTS_BUCKET, app),
            ...(guessed === undefined ? [] : [plainName(source, chain, queryTokensBucket(guessed), app)]),
        ]);
        if (!first.ok) {
            if (first.neverWritten) return { ok: true, session: { user: null, accounts: [] }, identity: undefined, waves: 1 };
            return none(first.why);
        }
        const read = await sessionOf(first.store, { user: first.names[0], accounts: first.names[1] }, first.rows[0], first.rows[1]);
        if (!read.ok) return none(read.why);
        const { session } = read;
        const user = session.user;
        if (user === null) return { ok: true, session, identity: undefined, waves: 1 };

        let token: Extract<RowsOpened, { ok: true }> = first;
        let at = 2;
        let waves: 1 | 2 = 1;
        if (user !== guessed) {
            const second = await readRows(env, (source) => [plainName(source, chain, queryTokensBucket(user), app)]);
            if (!second.ok) return none(second.why);
            token = second;
            at = 0;
            waves = 2;
        }
        const row = token.rows[at];
        if (row.state === "unanswered") return none(`the token was not answered: ${row.why}`);
        if (row.state === "absent") return { ok: true, session, identity: undefined, waves };
        const bytes = await token.store.open(token.names[at], row.sealed);
        if (!bytes) return none("the record of the token does not open");
        const found = tokenOf(bytes, user, token.store.utf8, (env.now ?? Date.now)());
        if ("why" in found) return none(found.why);
        return { ok: true, session, identity: { user, token: found.token }, waves };
    } catch (e) {
        return none(`unexpected: ${(e as Error)?.message ?? e}`);
    }
};
