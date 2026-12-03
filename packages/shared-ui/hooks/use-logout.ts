import { UseMutationOptions, useMutation } from "@tanstack/react-query";

import { hostOnlyPage } from "@shared/lib/host-only";
import QueryKey from "@shared/lib/query-keys";
import { supervisor } from "@shared/lib/supervisor";

/**
 * The page's own part of logging out of this app; the visit to the sign-in
 * page (common-lib's `account.signOut()`) follows it.
 *
 * A legacy page has its plugin forget the account first. A page that uses
 * only the host (@shared/lib/host-only) calls nothing: the sign-in page
 * forgets the account for this app itself when it is visited to log out,
 * and the host follows what that page writes.
 */
export const useLogout = (options: UseMutationOptions<void, Error> = {}) => {
    return useMutation({
        mutationFn: async () => {
            if (hostOnlyPage()) return;
            await supervisor.functionCall({
                service: "host",
                plugin: "accounts",
                intf: "activeApp",
                method: "logout",
                params: [],
            });
        },
        ...options,
        onSuccess: (data, variables, onMutateResult, context) => {
            context.client.setQueryData(QueryKey.currentUser(), null);
            options.onSuccess?.(data, variables, onMutateResult, context);
        },
    });
};
