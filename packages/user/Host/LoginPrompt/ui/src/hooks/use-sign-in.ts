import { useRef } from "react";

import { prompt } from "@psibase/common-lib";

import { useConnectAccount } from "./use-connect-account";

/**
 * THE SIGN-IN OF THE PROMPT, IN ONE PLACE, for its three roads ("Choose an account", "Sign in" with a key, and the
 * last step of a new account): the account is connected and logged in (`connect-account`), and then the prompt is
 * finished. One call:
 *
 * - THE SIGN-IN FAILED (`notSignedIn`): nobody was signed in, and the prompt is not finished (lib/failure.ts). What
 *   was pressed is there to press again.
 *
 * THE PROMPT IS FINISHED ONCE, here and nowhere else.
 */
export const useSignIn = () => {
    const connect = useConnectAccount();
    const finished = useRef(false);

    return {
        /** The failure of the sign-in that was last tried, if it failed. */
        notSignedIn: connect.isError ? { failure: connect.error } : undefined,
        signIn: async (account: string) => {
            try {
                await connect.mutateAsync(account);
            } catch (e) {
                console.error("Login failed");
                console.error(e);
                return;
            }
            if (finished.current) return;
            finished.current = true;
            prompt.finished();
        },
    };
};

export type SignIn = ReturnType<typeof useSignIn>;
