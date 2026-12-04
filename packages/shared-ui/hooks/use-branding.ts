import type { QueryOptions } from "./types";

import { queryOptions, useQuery } from "@tanstack/react-query";
import { z } from "zod";

import { account, clientPlugin } from "@psibase/common-lib";

import { hostOnlyPage } from "@shared/lib/host-only";
import { asksBranding, networkHostName } from "@shared/lib/no-chain-account";
import QueryKey from "@shared/lib/query-keys";
import { supervisor } from "@shared/lib/supervisor";

let fromHostName = false;
/** Whether the name `useBranding` gave is the network's host name, because branding was not asked (then nothing else of branding is asked either: no logo). */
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

/**
 * The network's name: from the host in a page that uses only the host
 * (@shared/lib/host-only), from the branding plugin in every other page.
 */
export const queryBranding = queryOptions({
    queryKey: QueryKey.branding(),
    queryFn: async () => {
        // No chain account is entered here: nothing is asked, and the network's host name is the answer.
        fromHostName = !(await asksHere());
        if (fromHostName) return networkHostName(window.location.hostname);
        try {
            if (hostOnlyPage())
                return z
                    .string()
                    .parse((await clientPlugin().networkName()).name);
            const res = await supervisor.functionCall({
                service: "branding",
                intf: "queries",
                method: "getNetworkName",
                params: [],
            });
            return z.string().parse(res);
        } catch (error) {
            console.error("Error getting network branding", error);
            throw error;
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
