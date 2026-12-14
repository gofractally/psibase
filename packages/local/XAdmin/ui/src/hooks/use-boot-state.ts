import { useQuery } from "@tanstack/react-query";

import { chain } from "@/lib/chain-endpoints";
import { type BootState } from "@/lib/boot-run";

/** Where the node says the chain's boot stands (src/lib/boot-state.ts); asked again while a boot is unfinished. */
export const useBootState = () =>
    useQuery<BootState>({
        queryKey: ["boot-state"],
        queryFn: () => chain.bootState(),
        refetchInterval: (query) =>
            query.state.data?.chain && !query.state.data.finished
                ? 5000
                : false,
    });
