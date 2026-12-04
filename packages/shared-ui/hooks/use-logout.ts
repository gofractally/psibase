import { UseMutationOptions, useMutation } from "@tanstack/react-query";

import { hostOnlyPage } from "@shared/lib/host-only";
import QueryKey from "@shared/lib/query-keys";
import { supervisor } from "@shared/lib/supervisor";

/**
 * The page's own part of logging out of this app; common-lib's
 * `account.signOut()` follows it (the supervisor's frame under this page
 * ends the app's session; no address is visited for it).
 *
 * A legacy page has its plugin forget the account first. A page that uses
 * only the host (@shared/lib/host-only) calls nothing here: the frame does
 * all of it when `account.signOut()` asks.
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
