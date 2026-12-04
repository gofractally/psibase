import { useQuery } from "@tanstack/react-query";

import { NOT_SIGNED_IN_TO_NETWORK } from "@psibase/common-lib";

import { queryKeys } from "@/lib/query-keys";

import { type Producer, getProducers } from "@shared/lib/get-producers";

import { useConfig } from "./use-config";
import { useChainReady } from "./use-statuses";

const noChainAccount = (error: unknown) =>
    error instanceof Error && error.message === NOT_SIGNED_IN_TO_NETWORK;

export const useProducers = () => {
    const chainReady = useChainReady();
    return useQuery<Producer[]>({
        queryKey: queryKeys.producers,
        queryFn: async () => {
            try {
                return await getProducers();
            } catch (error) {
                const message = "Error getting producers";
                console.error(message, error);
                throw new Error(message, { cause: error });
            }
        },
        // The producers are asked of the chain as a chain account. The
        // node's admin need not have one, and asking again does not give
        // one: the pages then go without (nothing here says which producer
        // this node is). Any other failure is tried again as usual.
        retry: (failures, error) =>
            !noChainAccount(error.cause) && failures < 3,
        enabled: chainReady,
    });
};

/**
 * If the node is a producer, returns the producer object that represents itself. Otherwise, returns undefined.
 */
export const useMyProducer = () => {
    const { data } = useProducers();
    const { data: config } = useConfig();

    if (!config || !data) return undefined;

    return data.find((producer) => producer.name === config.producer);
};
