import { useMutation } from "@tanstack/react-query";
import { z } from "zod";

import { PeerType, chain } from "@/lib/chain-endpoints";
import { queryKeys } from "@/lib/query-keys";

export const connectParam = z.object({
    url: z.string(),
});

export const useConnect = () =>
    useMutation<PeerType, Error, z.infer<typeof connectParam>>({
        mutationKey: queryKeys.connect,
        mutationFn: async (param) => {
            try {
                const connectedPeer = await chain.connect(param);
                await chain.addPeer(param.url);
                return connectedPeer;
            } catch {
                throw new Error("Failed connecting to node");
            }
        },
        // The node's configuration is read again BEFORE the join is said
        // to be done: what the pages hold of it is from before the peer
        // was written, and the banner goes by it for a node that has no
        // block yet (src/lib/node-status.ts).
        onSuccess: async (_data, _variables, _onMutateResult, context) => {
            await context.client.invalidateQueries({
                queryKey: queryKeys.config,
                refetchType: "all",
            });
            context.client.invalidateQueries({ queryKey: queryKeys.statuses });
            context.client.invalidateQueries({ queryKey: queryKeys.peers });
        },
    });
