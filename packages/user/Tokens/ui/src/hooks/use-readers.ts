import { thisApp } from "@/lib/host";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { readersOf } from "@/lib/readers";

import { account } from "@psibase/common-lib";

/**
 * THE READ GRANT (`../../../APP-READ-GRANT.md`): kept by the wallet's
 * client plugin on this device, for this account. Nothing on the chain
 * says when it changes, so it is read when the page that shows it opens
 * and after this page changes it.
 */
/** The wallet's own app: this page's host names it. */
const wallet = () => thisApp();

const FIRST = { first: 100, after: null, last: null, before: null };

const key = (user: string) => ["readers", user] as const;

export const useReaders = (user: string) =>
    useQuery({
        queryKey: key(user),
        staleTime: 0,
        queryFn: async () =>
            readersOf(
                await account.callAs(user, wallet(), "readers", { page: FIRST }),
            ),
    });

/**
 * Takes an app's grant back (or forgets a refusal): the app reads nothing
 * more, and if it asks again the user is asked again.
 */
export const useForgetReader = (user: string) => {
    const client = useQueryClient();
    return useMutation({
        mutationFn: (app: string) =>
            account.callAs(user, wallet(), "forget_reader", { app }),
        onSettled: () => void client.invalidateQueries({ queryKey: key(user) }),
    });
};
