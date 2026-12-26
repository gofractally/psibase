// WHAT TWO STEPS OF manage-keys.mjs DECIDE, EACH AS A FUNCTION OF WHAT THE STEP READ AND OF NOTHING ELSE: the walk
// reads (a page, the command-line client's words) and hands the reading here; what comes back is nothing where the
// reading is what the step is there to see, and otherwise the reason, in words. So every condition is held without a
// browser and without a chain (manage-keys-decide.selftest.mjs), and the walk's own part is the reading.

/**
 * THE WALLET'S LIST AFTER A SIGN-UP THROUGH THE PAGES (gofractally/psibase#2532): the account's first transaction
 * accepted the network's token and took the invite's gift, so the list has ONE row of that token, the gift is the
 * amount the row says is the person's own, and the row has no line of something waiting.
 *
 * `read`: `rows`, how many rows of the network's token the list has; `amount`, what the row shows as the person's
 * own (its text; nothing where the row shows no such amount); `waiting`, the row's line of something waiting (its
 * text; nothing or "" where there is none). `token`: what the wallet calls the token; `gift`: the gift as the wallet
 * writes it.
 *
 * Gives "" where that is what the list shows, else the reason.
 */
export const giftInList = ({ rows, amount, waiting }, { token, gift }) => {
    if (rows !== 1) return `the wallet's list has ${rows} rows of ${token}, not one`;
    if (amount !== gift) return `the row of ${token} says ${amount === undefined ? "no amount that is the person's own" : `"${amount}" is the person's own`}, not ${gift}`;
    if (waiting) return `the row of ${token} says that something waits: "${waiting}"`;
    return "";
};

/**
 * A PUSH SIGNED WITH A KEY THAT IS NOT THE ACCOUNT'S, by a client that is signed in as the account: the chain
 * refuses it FOR WANT OF THE ACCOUNT'S AUTHORIZATION, and says so. A push that fails for anything else (a key file
 * the client cannot read, a node that was not reached, another action's refusal) is no such refusal.
 *
 * `pushed`: `ok`, whether the client's push was taken; `out`, what the client said where it was not (the node's
 * words are in it, as the client passes them on: "Authorization for <account> -> <service>::<method> failed").
 * `account`: the account the action was sent as; `action`: the action, as `<service>::<method>`; `spelled`: an
 * account as the node writes it, given as the walk names it (signin-lib.mjs `spelled`; the node writes an account
 * whose name is stored hashed as the text of its number).
 *
 * Gives "" where the push was refused in those words, for that account and that action; else the reason.
 */
export const refusedForSignature = ({ ok, out }, { account, action, spelled = (said) => said }) => {
    if (ok) return "the client's action went through with a key that is not the account's";
    const why = /Authorization for (\S+) -> (\S+) failed/.exec(out ?? "");
    if (!why) return `the push with another key failed, and not in the node's words for a missing authorization: ${String(out ?? "").slice(-240) || "(the client said nothing)"}`;
    if (spelled(why[1]) !== account || why[2] !== action) return `the node refused another authorization than ${account}'s for ${action}: "${why[0]}"`;
    return "";
};
