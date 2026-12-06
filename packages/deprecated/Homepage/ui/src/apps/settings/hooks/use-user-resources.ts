import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";

import { graphqlAuth } from "@shared/lib/graphql/graphql-auth";
import { homepage } from "@shared/lib/plugins";

interface UserResourcesResponse {
    userResources: {
        balance: string | number;
        credit: string | number;
        escrow: string | number;
        bufferCapacity: string | number;
        autoFillThresholdPercent: string | number;
    };
}

export interface UserResources {
    /** All the account has to spend: `credit` and `waiting` together. */
    balance: number;
    /**
     * Its credit with the billing service, which its actions are charged
     * to (gofractally/psibase#2408).
     */
    credit: number;
    /**
     * What was bought since and waits in its fuel escrow for the billing
     * service to take into the credit.
     */
    waiting: number;
    bufferCapacity: number;
    autoFillThresholdPercent: number;
}

export const useUserResources = (
    user: string | null | undefined,
    options?: { enabled?: boolean },
) => {
    const { enabled = true } = options ?? {};
    return useQuery<UserResources | null>({
        queryKey: [...QueryKey.userResources(), user],
        enabled: !!user && enabled,
        queryFn: async () => {
            if (!user) return null;

            const query = `
                query {
                    userResources(account: "${user}") {
                        balance
                        credit
                        escrow
                        bufferCapacity
                        autoFillThresholdPercent
                    }
                }
            `;

            const data = await graphqlAuth<UserResourcesResponse>(
                homepage.virtualServer.graphql,
                query,
            );

            if (!data.userResources) {
                return null;
            }

            return {
                balance: Number(data.userResources.balance),
                credit: Number(data.userResources.credit),
                waiting: Number(data.userResources.escrow),
                bufferCapacity: Number(data.userResources.bufferCapacity),
                autoFillThresholdPercent: Number(
                    data.userResources.autoFillThresholdPercent,
                ),
            };
        },
    });
};
