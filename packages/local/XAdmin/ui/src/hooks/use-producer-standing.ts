import { useQuery } from "@tanstack/react-query";

import { readProducerStanding } from "../lib/producer-account";
import { useConfig } from "./use-config";

export const producerStandingKey = ["producer", "standing"] as const;

/** How the producer's account stands on the chain, asked again every few seconds; nothing until it has answered. */
export const useProducerStanding = () => {
    const { data: nodeConfig } = useConfig();
    const producer = nodeConfig?.producer ?? "";
    const { data: standing } = useQuery({
        queryKey: [...producerStandingKey, producer],
        queryFn: () => readProducerStanding(producer),
        enabled: producer !== "",
        refetchInterval: 5000,
    });
    return { producer, standing };
};
