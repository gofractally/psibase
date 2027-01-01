// WHO A PAGE'S OWN APP IS ENTERED AS AND THEIR TOKEN FOR IT, AS THE SUPERVISOR'S TWO FRAMES ANSWER THE HOST OF
// CLIENT PLUGINS (frame.ts `Legacy.identity`). The frame with the plugins' host (../main.ts) and the host-only frame
// (../host-entry.ts) differ in three things only: the chain's id as each asked it (`chain`), how each reaches the
// legacy key store (`legacy`: `Supervisor.hostIdentity`), and that the first takes a sign-in up here before anything
// is read (`takeUp`), which the host asks of the second by a door of its own (frame.ts `seeded`).
//
// THE RULE IS THE SAME FOR BOTH AND IS HERE, ONCE, where a test runs it through each frame's own file
// (../frames-identity.test.ts):
// - FIRST the key store's own records, read directly (token-reader.ts), BY THE PAGE'S OWN APP (the service of the
//   origin of the window that posted) and for the account the asking host was started for (`expected`): that
//   account's token for that app, or no answer;
// - ONLY WHERE THAT READER HAS NO ANSWER the legacy key store is asked, and what it says is handed on AS IT CAME.
//   (frame.ts `tokenFor` then hands a token on only if it is of the account the host was started for.)
//
// WHY THE PAGE'S OWN APP, IN BOTH FRAMES (gofractally/psibase#3738). The legacy key store answers for the app its
// plugins take the caller to be, and in a frame under the supervisor's own page (a prompt) that is the app the
// prompt is FOR, not the app whose page asks. The frame with the plugins' host asked nothing else: a page of an app
// that is entered as an account was given no token wherever the prompt's app was entered as nobody or as another
// account. The records say who the page's own app is entered as, whatever stands above the frame; so the page is
// served as that account, also under a prompt for an app that is entered as another one.
//
// WHERE A TAKE-UP IS GIVEN, THE SIGN-IN IS TAKEN UP BEFORE THE RECORDS ARE READ (`takeUp`: `Supervisor.seedFor`,
// the step the legacy key store's own answer begins with). Where the app was entered as another account since, the
// records then say that account, and the host that was started for the earlier one is given no token.
//
// Nothing is kept here between two calls: each reads the records as they are then.
import { serviceFromOrigin } from "./origin";
import { browserEnv, readIdentity } from "./token-reader";

/** What a key store says of a page: who its app is entered as, and their token for it. */
type Said = { user: string | undefined; token: string | undefined };

/** Who the app of the page at `origin` is entered as and their token for it, for a host that was started for `expected`. */
export const frameIdentity = async (
    origin: string,
    expected: string,
    chain: Promise<string>,
    legacy: (origin: string) => Promise<Said>,
    // Only the frame with the plugins' host gives it: the host of client plugins asks the host-only frame's `seed` itself (frame.ts `seeded`).
    takeUp?: (origin: string) => Promise<void>,
): Promise<Said> => {
    await takeUp?.(origin);
    const app = serviceFromOrigin(origin);
    // `expected`: who frame.ts started the asking host for. The reader answers that user's token or nothing.
    if (app && expected) {
        const read = await readIdentity(app, expected, await chain, browserEnv());
        if (read.ok) return read.identity;
        // No secret is in a reason (token-reader.ts).
        console.debug(`client host: the token is read the legacy way (${read.why})`);
    }
    return legacy(origin);
};
