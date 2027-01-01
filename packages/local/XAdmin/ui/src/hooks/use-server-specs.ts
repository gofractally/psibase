import { useQuery } from "@tanstack/react-query";

import { queryKeys } from "@/lib/query-keys";

import { adminGraphql } from "@/lib/admin-graphql";
import { type NodeSpecs, type WhoBillsQuery, nodeSpecs, whoBills } from "@/lib/billing";

import { useChainReady } from "./use-statuses";

/**
 * THE PAGE'S ONE QUERY OF WHO BILLS: the key its answer is held under, and
 * how it is asked (of Transact: src/lib/billing.ts). The hook below reads
 * through it, and so does the click that opens sign-up, which asks afresh
 * (`whoBillsNow`, src/configuration/signup-settings.tsx): the two hold their
 * answer under the one key.
 */
export const billingServiceQuery: WhoBillsQuery = {
    queryKey: [...queryKeys.billingService],
    queryFn: () => whoBills((query, options) => adminGraphql<unknown>(query, options)),
};

/** Which account bills, as Transact names it; `null` where the network has no billing service (src/lib/billing.ts). */
export const useBillingService = () => {
    const chainReady = useChainReady();
    return useQuery<string | null>({ ...billingServiceQuery, enabled: chainReady });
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
