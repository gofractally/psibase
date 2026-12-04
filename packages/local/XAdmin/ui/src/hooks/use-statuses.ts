import { useQuery } from "@tanstack/react-query";

import { chain } from "@/lib/chain-endpoints";
import { NotUnderstood } from "@/lib/node-answers";
import { queryKeys } from "@/lib/query-keys";

export const useStatuses = () =>
    useQuery<string[], string>({
        queryKey: queryKeys.statuses,
        queryFn: async () => {
            try {
                return await chain.getStatus();
            } catch (e) {
                console.error("Failed to fetch status", e);
                // (An answer that came and was not understood is said to be that, not a failed request.)
                throw e instanceof NotUnderstood ? e.message : "Failed to fetch status";
            }
        },
        refetchInterval: 10000,
    });

export const useChainReady = () => {
    const { data: status, isSuccess } = useStatuses();
    return isSuccess && !!status && !status.includes("needgenesis");
};

