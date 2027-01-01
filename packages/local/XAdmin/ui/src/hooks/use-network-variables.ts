import { useQuery } from "@tanstack/react-query";
import { z } from "zod";

import { queryKeys } from "@/lib/query-keys";

import { adminGraphql } from "@/lib/admin-graphql";
import { whoBills } from "@/lib/billing";
import { u64Digits, understood } from "@/lib/node-answers";

import { useChainReady } from "./use-statuses";

interface NetworkVariables {
    blockReplayFactor: number;
    perBlockSysCpuNs: number;
    objStorageBytes: number;
    subjStorageBytes: number;
}

const zNetworkVariablesResponse = z.object({
    getNetworkVariables: z.object({
        blockReplayFactor: z.number(),
        perBlockSysCpuNs: u64Digits,
        objStorageBytes: u64Digits,
        subjStorageBytes: u64Digits,
    }),
});

/** The network's variables, asked of the account that bills; `null` where the network has no billing service. */
export const useNetworkVariables = () => {
    const chainReady = useChainReady();
    return useQuery<NetworkVariables | null>({
        queryKey: [...queryKeys.configNetworkVariables],
        queryFn: async () => {
            const billing = await whoBills((query, options) => adminGraphql<unknown>(query, options));
            if (billing === null) return null;
            const query = `{
                getNetworkVariables {
                    blockReplayFactor
                    perBlockSysCpuNs
                    objStorageBytes
                    subjStorageBytes
                }
            }`;
            const res = await adminGraphql(query, { service: billing });

            const response = understood(`${billing}, getNetworkVariables`, zNetworkVariablesResponse, res);

            return {
                blockReplayFactor:
                    response.getNetworkVariables.blockReplayFactor,
                perBlockSysCpuNs: Number(
                    response.getNetworkVariables.perBlockSysCpuNs,
                ),
                objStorageBytes: Number(
                    response.getNetworkVariables.objStorageBytes,
                ),
                subjStorageBytes: Number(
                    response.getNetworkVariables.subjStorageBytes,
                ),
            };
        },
        enabled: chainReady,
    });
};
