import { useQuery } from "@tanstack/react-query";

import { queryKeys } from "@/lib/query-keys";

import { adminGraphql } from "@/lib/admin-graphql";
import { type NodeSpecs, nodeSpecs, whoBills } from "@/lib/billing";

import { useChainReady } from "./use-statuses";

/** Which account bills, as Transact names it; `null` where the network has no billing service (src/lib/billing.ts). */
export const useBillingService = () => {
    const chainReady = useChainReady();
    return useQuery<string | null>({
        queryKey: [...queryKeys.billingService],
        queryFn: () => whoBills((query, options) => adminGraphql<unknown>(query, options)),
        enabled: chainReady,
    });
};

/** What a node of the network needs, asked of the account that bills (src/lib/billing.ts). */
export const useServerSpecs = () => {
    const chainReady = useChainReady();
    return useQuery<NodeSpecs>({
        queryKey: [...queryKeys.configServerSpecs],
        queryFn: () => nodeSpecs((query, options) => adminGraphql<unknown>(query, options)),
        enabled: chainReady,
    });
};
