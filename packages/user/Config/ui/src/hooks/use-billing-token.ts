import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { callPluginFunction, config } from "@shared/lib/plugins";

export interface BillingToken {
    id: number;
    /** The token's symbol; empty if it has none. */
    symbol: string;
}

/** The tokens2 token resources are billed in; `null` before billing is initialized. */
export const useBillingToken = () =>
    useQuery({
        queryKey: QueryKey.billingToken(),
        queryFn: async (): Promise<BillingToken | null> => {
            const data = await graphqlAuth<{
                getBillingConfig: { token: number } | null;
            }>(config.virtualServer.graphql, `{ getBillingConfig { token } }`);
            const id = data.getBillingConfig?.token;
            if (id === undefined) return null;
            const token = await callPluginFunction(config.tokens.getToken, [
                id,
            ]);
            return { id, symbol: token?.symbol ?? "" };
        },
    });
