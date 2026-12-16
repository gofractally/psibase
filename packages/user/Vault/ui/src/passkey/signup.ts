// A SIGN-UP FINISHED ON THE VAULT'S OWN PAGE (gofractally/psibase#2390), which
// is always a sign-up with an invite (gofractally/psibase#2532; invite.ts:
// the window that opened the page, the invite's own, creates the account).
//
// This module is what the page does that is not on the screen: how the
// answer about the account is read, and when it asks once more. (The
// sign-in it signs for the app is ../login-tx.ts.)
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
    | "refused";

/** `detail`: with `refused` only, the chain's own words as the invite's page kept them (invite.ts `readOutcome`): shown behind "Details". */
export type Outcome = { created: true } | { created: false; code: FinaliseCode; detail?: string };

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
