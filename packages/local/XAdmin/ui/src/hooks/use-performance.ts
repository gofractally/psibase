import { useQuery } from "@tanstack/react-query";

import { chain } from "@/lib/chain-endpoints";

/**
 * The node's memory figures, read each time the dashboard is opened
 * (`staleTime: 0`, said here because the shared query client's default is
 * to read once: gofractally/psibase#2583). Nothing tells the page when
 * they change; it needs the node's admin notice, or the health record.
 */
export const usePerformance = () =>
    useQuery({
        queryKey: ["performance"],
        queryFn: () => chain.performance(),
        staleTime: 0,
    });
