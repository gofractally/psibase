import type { QueryOptions } from "./types";

import { queryOptions, useQuery } from "@tanstack/react-query";
import { z } from "zod";

import { account, clientPlugin } from "@psibase/common-lib";

import { asksBranding, networkHostName } from "@shared/lib/no-chain-account";
import QueryKey from "@shared/lib/query-keys";

let fromHostName = false;
/** Whether the name `useBranding` gave is the network's host name because branding was not asked (then nothing else of branding is asked either: no logo). Not so where the host was asked and gave no name. */
export const brandingNotAsked = (): boolean => fromHostName;

/**
 * Whether this page asks branding (lib/no-chain-account.ts): not on a host
 * of the node's own, and not for a visitor who is signed out. Who is
 * entered is asked of the page's own host, never of branding.
 */
const asksHere = async (): Promise<boolean> => {
    const hostname = window.location.hostname;
    if (!asksBranding(hostname, undefined)) return false;
    return asksBranding(hostname, await account.ready.catch(() => undefined));
};

/** The network's name, from the host (`clientPlugin().networkName()`); its host name where the host gives none. */
export const queryBranding = queryOptions({
    queryKey: QueryKey.branding(),
    queryFn: async () => {
        // No chain account is entered here: nothing is asked, and the network's host name is the answer.
        fromHostName = !(await asksHere());
        if (fromHostName) return networkHostName(window.location.hostname);
        try {
            return z.string().parse((await clientPlugin().networkName()).name);
        } catch (error) {
            // The host gave no name: the network's host name, as where nobody is asked.
            console.debug("the network's name was not given; its host name is shown:", error);
            return networkHostName(window.location.hostname);
        }
    },
});

export const useBranding = (
    options?: QueryOptions<
        string,
        Error,
        string,
        ReturnType<typeof QueryKey.branding>
    >,
) => {
    const queryOptions = options ?? {};
    return useQuery({ ...queryBranding, ...queryOptions });
};
