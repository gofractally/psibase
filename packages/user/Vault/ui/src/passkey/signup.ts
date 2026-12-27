// A SIGN-UP FINISHED ON THE VAULT'S OWN PAGE (gofractally/psibase#2390), which
// is always a sign-up with an invite (gofractally/psibase#2532; invite.ts:
// the window that opened the page, the invite's own, creates the account).
//
// This module is what the page does that is not on the screen: how the
// answer about the account is read, when it asks once more, and the
// sign-in it signs for the app.
// (The method's number from psio's own codec, and this one module of the shared library, from their sources: neither imports anything of a page.)
import { methodToNumber } from "../../../../../../external/psio/js/src/compress-name";
import { DO_NOT_BROADCAST_FLAG, packLoginData, packSignedTransaction, packTransaction, whatAKeySigns } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { toB64Url } from "../enter/transport";
import { hexToBytes, signDigest } from "./account-keys";
import { ACCOUNT_KEY, type AskCheckers, type AskHead, accountOf, claimChecker, oneSignatureBudget } from "./signing";

export type FinaliseCode =
    | "name-taken"
    | "name-invalid"
    | "ticket-unknown"
    | "ticket-expired"
    | "not-verified"
    | "closed"
    | "no-funds"
    | "not-confirmed"
    | "other-browser"
    | "unreachable"
    // (The list of the code that checks a key could not be had, the invite's page says: this network cannot check the
    // key at all, or the network did not answer as it should. The invite service's own page, its create.ts:
    // `NETWORK_CANNOT`, `NO_ANSWER`.)
    | "network-cannot"
    | "no-answer"
    | "refused";

/** `detail`: with `refused` only, the chain's own words as the invite's page kept them (invite.ts `readOutcome`): shown behind "Details". */
export type Outcome = { created: true } | { created: false; code: FinaliseCode; detail?: string };

/**
 * Whether the visitor is offered ANOTHER TRY with the same keys for a creation that ended in `code`: only where
 * another try can be answered (the network did not confirm in time, the connection was lost, the list of checkers
 * was not answered). Anything else another request would not change, and "try again" is not said of it.
 */
export const asksAgain = (code: FinaliseCode): boolean => code === "not-confirmed" || code === "unreachable" || code === "no-answer";

/**
 * HAS THE ACCOUNT MADE, AND ASKS AGAIN ONCE (gofractally/psibase#2512).
 *
 * The sign-up service signs the creation for eight seconds from its head
 * block and holds the request while it waits for the account. One whose
 * transaction missed its window ends `not-confirmed`, and nothing was
 * made; the service signs nothing again by itself. THE NEXT REQUEST with
 * the keys signs anew: so this makes that request, once, before the
 * visitor is told anything. (`again`: false for a try the visitor pressed
 * for themselves, which is one request.)
 *
 * `create`: tells the keys. `standing`: asks where the sign-up stands, with
 * the ticket alone, when the connection was lost (up to three times).
 * `onAgain`: called before the second request.
 */
export const createAccount = async (
    create: () => Promise<Outcome>,
    standing: () => Promise<Outcome>,
    options: { again?: boolean; onAgain?: () => void; pause?: number } = {},
): Promise<Outcome> => {
    const settled = async (first: Outcome): Promise<Outcome> => {
        let outcome = first;
        for (let i = 0; !outcome.created && outcome.code === "unreachable" && i < 3; ++i) {
            await new Promise((r) => setTimeout(r, options.pause ?? 1500));
            outcome = await standing();
        }
        return outcome;
    };
    const outcome = await settled(await create());
    if (outcome.created || outcome.code !== "not-confirmed" || options.again === false) return outcome;
    options.onAgain?.();
    return settled(await create());
};

// --------------------------------------------------------- the sign-in

export const LOGIN_SECONDS = 300;
const LOGIN_SYS = methodToNumber("loginSys");

/**
 * `account`'s sign-in to `app`, signed with its active key before the
 * account exists: one action (`loginSys`, as every sign-in is), never
 * broadcast, good for five minutes and, at the node, once. Returned packed,
 * in base64url, for the slot (transit.ts `login`).
 *
 * IT IS PACKED AND SIGNED HERE (doc/consensus/claims.md, sections 3 and 8).
 * A sign-in is never put in a block and names none: its header's index is
 * 0, it carries the flag "do not broadcast", and the key signs `signedHash`
 * with 32 zero bytes where a block's id would be, so it can never be used
 * as a transaction. The chain's head (`head`: signing.ts) is read FOR ITS
 * PAIR ONLY (the limit and the setup the budget is counted in), once, after
 * everything else this asks the network; the passkey was used before this
 * is called. Its five minutes are this computer's clock's, and the
 * millisecond it is made in is the number in its data: no two sign-ins are
 * the same bytes.
 *
 * THE CLAIM'S CHECKER (gofractally/psibase#3275). The active key of an
 * account that does not exist yet is a key no auth service has stored: its
 * claim names the hash of the code that the default checker account of its
 * type holds NOW, which this page's host answers (`checkers`: signing.ts),
 * read with the head, for this sign-in and no other. A host whose list has
 * no entry for it: this chain cannot check that type of key, and nothing
 * is signed.
 */
export const signedLogin = async (account: string, app: string, activePublicHex: string, activeSecret: Uint8Array, head: AskHead, checkers: AskCheckers): Promise<string> => {
    const sender = accountOf(account);
    const service = accountOf(app);
    // The network's root host as the node names it (no port): what a sign-in is checked against.
    const named = await fetch("/common/rootdomain", { cache: "no-store" }).then((r) => (r.ok ? r.json() : undefined));
    if (typeof named !== "string" || !named) throw new Error("the network did not say its name");
    const rootHost = named;
    // (The head, then which code checks the key: each once, after everything else that is asked.)
    const claimBudget = oneSignatureBudget(await head());
    const verifier = claimChecker(await checkers(), ACCOUNT_KEY);
    const now = Date.now();
    const packed = packTransaction({
        tapos: { expiration: BigInt(Math.floor(now / 1000) + LOGIN_SECONDS), flags: DO_NOT_BROADCAST_FLAG, refBlockIndex: 0, claimBudget },
        actions: [{ sender, service, method: LOGIN_SYS, rawData: packLoginData(rootHost, now % 0x1_0000_0000) }],
        claims: [{ verifier, rawData: hexToBytes(activePublicHex) }],
    });
    // (No head is handed to the signing: that is what makes it a sign-in's, signed for no block.)
    const { signedHash } = await whatAKeySigns(packed, null);
    return toB64Url(packSignedTransaction(packed, [hexToBytes(signDigest(signedHash, activeSecret))]));
};
