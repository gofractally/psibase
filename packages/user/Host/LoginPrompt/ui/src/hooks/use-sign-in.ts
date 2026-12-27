import { useRef, useState } from "react";

import { prompt } from "@psibase/common-lib";

import { useAcceptInvite } from "./use-accept-invite";
import { useConnectAccount } from "./use-connect-account";

/**
 * THE SIGN-IN OF THE PROMPT, IN ONE PLACE, for its three roads ("Choose an account", "Sign in" with a key, and the
 * last step of a new account): the account is connected and logged in (`connect-account`), THEN the invite, if there
 * is one, is accepted (`accept-invite`), and then the prompt is finished. Two calls, so that each failure says one
 * thing that is true (lib/failure.ts):
 *
 * - THE SIGN-IN FAILED (`notSignedIn`): nobody was signed in. The acceptance is not asked for, and the prompt is not
 *   finished.
 * - THE ACCEPTANCE FAILED (`notAccepted`), in the plugin or when its transaction was sent: the person IS signed in.
 *   The prompt is not finished by itself: "Try again" (`acceptAgain`) asks for the acceptance once more, and
 *   "Continue" (`goOn`) finishes without it. The note stays while it is tried again.
 *
 * THE PROMPT IS FINISHED ONCE, here and nowhere else.
 */
export const useSignIn = () => {
    const connect = useConnectAccount();
    const acceptance = useAcceptInvite();
    const [notAccepted, setNotAccepted] = useState<{ failure: unknown }>();
    const finished = useRef(false);

    const finish = () => {
        if (finished.current) return;
        finished.current = true;
        prompt.finished();
    };

    const accept = async () => {
        try {
            await acceptance.mutateAsync();
        } catch (e) {
            console.error("The invite was not accepted");
            console.error(e);
            setNotAccepted({ failure: e });
            return;
        }
        setNotAccepted(undefined);
        finish();
    };

    return {
        /** The failure of the sign-in that was last tried, if it failed. */
        notSignedIn: connect.isError ? { failure: connect.error } : undefined,
        /** The failure of the acceptance that was last tried, after a sign-in that went through. */
        notAccepted,
        /** The acceptance is being asked for. */
        accepting: acceptance.isPending,
        signIn: async (account: string) => {
            // (A new try: what the last one's acceptance said is over.)
            setNotAccepted(undefined);
            try {
                await connect.mutateAsync(account);
            } catch (e) {
                console.error("Login failed");
                console.error(e);
                return;
            }
            await accept();
        },
        acceptAgain: accept,
        goOn: finish,
    };
};

export type SignIn = ReturnType<typeof useSignIn>;
