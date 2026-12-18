import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { callPluginFunction, config } from "@shared/lib/plugins";

export interface BillingToken {
    id: number;
    /** What the token is called; empty if the tokens service has no such token. */
    label: string;
}

/** The tokens token resources are billed in; `null` before billing is initialized. */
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
            return { id, label: token?.label ?? "" };
        },
    });
