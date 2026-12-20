// ACCOUNTS AS THE CHAIN PRINTS THEM, for the page-load scripts
// (gofractally/psibase#2718).
//
// A trace of the command line and an answer of the token service's query
// name an account by the text of its NUMBER. That is the name only where the
// name's compressed form fits the number; any other name is HASHED, and its
// number reads `#` and thirteen letters (`tkbznonku` is `#lahl5g6q6hxia`),
// never the name as it was typed. The scripts make their accounts from a
// prefix and random letters, so some of them are hashed. What the chain
// printed is therefore compared with the text of the typed name's number,
// and the comparing is here, where it is tested without a chain
// (names.test.mjs). What a script prints for a person stays the name as it
// was typed.
//
// The coder is the tree's own, through the browser scripts' helper
// (packages/user/Tokens/ui/e2e/names.mjs): node runs its .ts file as it is
// (22.18 or later).
import { numberText } from "../../packages/user/Tokens/ui/e2e/names.mjs";

/**
 * The text the chain prints for the account typed as `name`. What is no
 * account's name has no number and is refused: its text would be the empty
 * one, which is how the chain prints "no account".
 */
export const printedAs = (name) => {
    const text = numberText(name);
    if (!text) throw new Error(`${JSON.stringify(name)} is not an account's name`);
    return text;
};

/**
 * What `sender`'s action `method` returned, from a pushed transaction's
 * trace (`psibase push --trace json`): the first in the trace's order that
 * returned something. `sender` is the name the action was pushed under.
 */
export const returned = (trace, sender, method) => {
    const printed = printedAs(sender);
    const walk = (x) => {
        if (!x || typeof x !== "object") return undefined;
        if (x.action?.sender === printed && x.action?.method === method && x.retval != null) return x.retval;
        for (const v of Object.values(x)) {
            const found = walk(v);
            if (found !== undefined) return found;
        }
        return undefined;
    };
    return walk(trace);
};

/**
 * The token service's rows as the account typed as `name` reads them. A row
 * of its lists names two accounts (`trustee`, `beneficiary`); a transfer of
 * its history names four, two in each of its addresses (`from`, `to`).
 */
export const rowsOf = (name) => {
    const me = printedAs(name);
    const mine = (address) => address.trustee === me || address.beneficiary === me;
    return {
        /** A row that is the account's own balance: kind 0, itself the trustee. */
        ownBalance: (row) => row.kind === 0 && row.trustee === me,
        /** Which way a transfer went, as the account sees it. */
        direction: (transfer) => {
            const left = mine(transfer.from);
            const came = mine(transfer.to);
            return left && came ? "between the account's addresses" : left ? "left the account's" : came ? "came to the account's" : "other";
        },
        /** The other accounts a transfer names, as the chain printed them (they are counted, never shown). */
        others: (transfer) => [transfer.from.trustee, transfer.from.beneficiary, transfer.to.trustee, transfer.to.beneficiary].filter((who) => who && who !== me),
    };
};
