import { type UseMutationOptions, useMutation } from "@tanstack/react-query";

import { callLoginPrompt } from "../lib/login-prompt";

/** `accept-invite`: the active invite, if there is one, is accepted by the account that is logged in to the app. */
export const useAcceptInvite = (
    options: UseMutationOptions<void, Error, void> = {},
) => {
    return useMutation({
        mutationFn: () => callLoginPrompt<void>("api", "acceptInvite", []),
        ...options,
    });
};
