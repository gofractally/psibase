import { useQuery } from "@tanstack/react-query";

import { fetchProducersInfo } from "@/lib/queries";

import { useCurrentUser } from "@shared/hooks/use-current-user";

/**
 * Who produces, and the set that waits. The Producers app answers this to an
 * account that is signed in and refuses anybody else, so it is asked only
 * when somebody is signed in.
 *
 * `nobody`: it is known that nobody is signed in (not merely not known yet).
 * A page then says so where the list would be
 * (components/producers-sign-in.tsx), and shows nothing as loading.
 */
export const useProducersInfo = (
    kept: { refetchInterval?: number; staleTime?: number } = {},
) => {
    const { data: user, isPending } = useCurrentUser();
    const signedIn = Boolean(user);
    const query = useQuery({
        queryKey: ["producers", "info"],
        queryFn: fetchProducersInfo,
        enabled: signedIn,
        ...kept,
    });
    return { query, signedIn, nobody: !isPending && !signedIn };
};
