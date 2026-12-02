import type { QueryOptions } from "./types";

import { queryOptions, useQuery } from "@tanstack/react-query";
import { z } from "zod";

import { clientPlugin } from "@psibase/common-lib";

import { hostOnlyPage } from "@shared/lib/host-only";
import QueryKey from "@shared/lib/query-keys";
import { supervisor } from "@shared/lib/supervisor";

/**
 * The network's name: from the host in a page that uses only the host
 * (@shared/lib/host-only), from the branding plugin in every other page.
 */
export const queryBranding = queryOptions({
    queryKey: QueryKey.branding(),
    queryFn: async () => {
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
